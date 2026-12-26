//! Sync glue: one engine per open directory, triggered on open, after saves, by `notify_push`
//! or a root ETag poll, and on demand. Runs never overlap.

use std::sync::Arc;
use std::time::Duration;

use bedrock_core::config::{AccountKind, Directory};
use bedrock_core::doc::External;
use bedrock_sync::{Config, Engine, Report};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager, State};
use tauri_specta::Event;

use crate::accounts;
use crate::error::{Error, Result};
use crate::events::{DocReload, IndexChanged, Notice};
use crate::state::App;

type AppState<'a> = State<'a, Arc<App>>;

const PUSH_DELAY: Duration = Duration::from_secs(2);
const POLL: Duration = Duration::from_secs(30);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "lowercase")]
pub enum SyncState {
    Idle,
    Running,
    Error,
    Confirm,
    Offline,
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type, tauri_specta::Event)]
pub struct SyncStatus {
    pub state: SyncState,
    pub message: String,
    /// Lines for the sync log: conflicts, errors, held deletions.
    pub log: Vec<String>,
    pub error: bool,
}

pub struct Runner {
    dir_id: String,
    engine: Engine,
    lock: tokio::sync::Mutex<()>,
    pending_push: std::sync::Mutex<Option<tauri::async_runtime::JoinHandle<()>>>,
    tasks: Vec<tauri::async_runtime::JoinHandle<()>>,
}

impl Drop for Runner {
    fn drop(&mut self) {
        for t in &self.tasks {
            t.abort();
        }
    }
}

fn status(handle: &AppHandle, state: SyncState, message: impl Into<String>, log: Vec<String>, error: bool) {
    let _ = SyncStatus { state, message: message.into(), log, error }.emit(handle);
}

fn runner(app: &App) -> Option<Arc<Runner>> {
    app.sync.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

/// Starts or stops sync for the directory that was just opened.
pub fn start(handle: &AppHandle, app: &Arc<App>, dir: &Directory) {
    *app.sync.lock().unwrap_or_else(|e| e.into_inner()) = None;
    let Some(cfg) = dir.sync.clone() else { return };
    let built = (|| -> Result<Engine> {
        let account = accounts::account(app, &cfg.account)?;
        let ignore = dir.settings.ignore.clone();
        Engine::new(Config {
            local_root: dir.path.clone().into(),
            db_path: app.paths.dir_data(&dir.id).join("index.db"),
            client: accounts::client(&account)?,
            account: accounts::identity(&account),
            remote_root: accounts::remote_root(&account, &cfg.remote_path),
            device: app.device.clone(),
            ignore,
            max_file_size: cfg.skip_above_mb.map(|mb| u64::from(mb) * 1024 * 1024),
            nextcloud: account.kind.tracks_tree(),
        })
        .map_err(|e| Error::Sync(e.to_string()))
    })();
    let engine = match built {
        Ok(e) => e,
        Err(e) => {
            status(handle, SyncState::Error, e.to_string(), vec![e.to_string()], true);
            return;
        }
    };
    let mut tasks = Vec::new();
    let (h, a, id) = (handle.clone(), app.clone(), dir.id.clone());
    tasks.push(tauri::async_runtime::spawn(async move {
        loop {
            run(&h, &a, &id, false).await;
            tokio::time::sleep(POLL).await;
        }
    }));
    if let Ok(account) = accounts::account(app, &cfg.account)
        && account.kind.tracks_tree()
    {
        let (h, a, id) = (handle.clone(), app.clone(), dir.id.clone());
        tasks.push(tauri::async_runtime::spawn(listen_push(h, a, id, account)));
    }
    let r = Runner {
        dir_id: dir.id.clone(),
        engine,
        lock: tokio::sync::Mutex::new(()),
        pending_push: Default::default(),
        tasks,
    };
    *app.sync.lock().unwrap_or_else(|e| e.into_inner()) = Some(Arc::new(r));
}

/// Listens for remote changes when the server announces them: Nextcloud's `notify_push` websocket
/// or OpenCloud's event stream. Reconnects with backoff; polling covers servers without either.
async fn listen_push(handle: AppHandle, app: Arc<App>, dir_id: String, account: bedrock_core::config::Account) {
    let Ok(client) = accounts::client(&account) else { return };
    let Ok(caps) = bedrock_dav::nextcloud::capabilities(&client).await else { return };
    let Ok(secret) = accounts::secret(&account) else { return };
    let ws = caps.push_websocket.filter(|_| account.kind == AccountKind::Nextcloud);
    let sse = caps.sse && account.kind == AccountKind::Opencloud;
    if ws.is_none() && !sse {
        return;
    }
    let mut backoff = Duration::from_secs(5);
    loop {
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let opened = std::time::Instant::now();
        let listening = async {
            if let Some(ws) = &ws {
                bedrock_dav::push::listen(ws, &account.user, &secret, |ev| {
                    if matches!(ev, bedrock_dav::push::PushEvent::File) {
                        let _ = tx.send(());
                    }
                })
                .await
            } else {
                // Changes made while disconnected arrive with no event; one pass on connect catches them.
                let _ = tx.send(());
                bedrock_dav::opencloud::listen(&client, || {
                    let _ = tx.send(());
                })
                .await
            }
        };
        let (h, a, id) = (handle.clone(), app.clone(), dir_id.clone());
        let consumer = async move {
            while rx.recv().await.is_some() {
                // Bursts of changes arrive together; one run covers them.
                tokio::time::sleep(Duration::from_millis(500)).await;
                while rx.try_recv().is_ok() {}
                run(&h, &a, &id, false).await;
            }
        };
        tokio::select! {
            // Rejected credentials, or no such endpoint on this server: polling carries on alone.
            r = listening => if let Err(e) = r && matches!(e.status(), Some(401 | 404)) { return },
            () = consumer => {}
        }
        // A connection that held for a while was healthy: start the backoff over.
        if opened.elapsed() > Duration::from_secs(60) {
            backoff = Duration::from_secs(5);
        }
        tokio::time::sleep(backoff).await;
        backoff = (backoff * 2).min(Duration::from_secs(300));
    }
}

async fn run(handle: &AppHandle, app: &Arc<App>, dir_id: &str, confirm: bool) {
    let Some(r) = runner(app).filter(|r| r.dir_id == dir_id) else { return };
    let _guard = r.lock.lock().await;
    status(handle, SyncState::Running, "Syncing", Vec::new(), false);
    let result = r.engine.run(confirm).await;
    finish(handle, app, result);
}

async fn push(handle: AppHandle, app: Arc<App>, dir_id: String, rel: String) {
    tokio::time::sleep(PUSH_DELAY).await;
    let Some(r) = runner(&app).filter(|r| r.dir_id == dir_id) else { return };
    let _guard = r.lock.lock().await;
    let result = r.engine.push_one(&rel).await;
    finish(&handle, &app, result);
}

fn finish(handle: &AppHandle, app: &App, result: std::result::Result<Report, bedrock_sync::Error>) {
    match result {
        Ok(report) => {
            apply_local_changes(handle, app, &report.changed_local);
            let mut log: Vec<String> = report.conflicts.iter().map(|c| format!("Conflict saved as {c}")).collect();
            log.extend(report.errors.iter().cloned());
            if let Some(p) = &report.needs_confirmation {
                let n = p.deletes_local.len() + p.deletes_remote.len();
                log.push(format!("{n} deletions wait for confirmation"));
                status(handle, SyncState::Confirm, format!("{n} deletions wait for confirmation"), log, false);
                return;
            }
            for c in &report.conflicts {
                let _ = Notice { message: format!("Sync conflict saved as {c}"), error: false }.emit(handle);
            }
            let error = !report.errors.is_empty();
            status(handle, if error { SyncState::Error } else { SyncState::Idle }, summary(&report), log, error);
        }
        Err(e) => {
            let offline = matches!(&e, bedrock_sync::Error::Dav(bedrock_dav::Error::Http(_)));
            let msg = e.to_string();
            status(
                handle,
                if offline { SyncState::Offline } else { SyncState::Error },
                msg.clone(),
                vec![msg],
                !offline,
            );
        }
    }
}

fn summary(r: &Report) -> String {
    let parts = [
        (r.uploaded, "uploaded"),
        (r.downloaded, "downloaded"),
        (r.deleted_local + r.deleted_remote, "deleted"),
        (r.moved, "moved"),
        (r.merged, "merged"),
    ];
    let done: Vec<String> = parts.iter().filter(|(n, _)| *n > 0).map(|(n, w)| format!("{n} {w}")).collect();
    if done.is_empty() { String::new() } else { done.join(", ") }
}

/// Files sync wrote locally: reindex them and merge into open notes.
fn apply_local_changes(handle: &AppHandle, app: &App, paths: &[String]) {
    if paths.is_empty() {
        return;
    }
    let Ok(vault) = app.vault() else { return };
    for rel in paths {
        let Ok(abs) = vault.abs(rel) else { continue };
        if !app.docs.is_open(&abs) {
            continue;
        }
        match app.docs.external_change(&abs, &app.device) {
            Ok(External::Reload(text)) => {
                let _ = DocReload { path: rel.clone(), text, origin: None }.emit(handle);
            }
            Ok(External::Conflict { text, conflict }) => {
                let _ = DocReload { path: rel.clone(), text, origin: None }.emit(handle);
                let _ =
                    Notice { message: format!("Edits kept in {}", app.ui_path(&conflict)), error: false }.emit(handle);
            }
            _ => {}
        }
    }
    if let Ok(changed) = vault.refresh(paths)
        && !changed.is_empty()
    {
        let _ = IndexChanged { paths: changed, ready: true }.emit(handle);
    }
}

/// Pushes one saved file shortly after the save, without a scan.
pub fn after_save(handle: &AppHandle, path: &str) {
    let app = handle.state::<Arc<App>>().inner().clone();
    let Some(r) = runner(&app) else { return };
    if std::path::Path::new(path).is_absolute() {
        return;
    }
    let mut slot = r.pending_push.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(prev) = slot.take() {
        prev.abort();
    }
    *slot = Some(tauri::async_runtime::spawn(push(handle.clone(), app.clone(), r.dir_id.clone(), path.to_owned())));
}

/// Runs a sync now; `confirm` applies deletions held back by the guard.
#[tauri::command]
pub async fn sync_now(handle: AppHandle, app: AppState<'_>, confirm: bool) -> Result<()> {
    let id = app.open_id().ok_or_else(|| Error::NoDirectory("no directory open".into()))?;
    if runner(&app).is_none() {
        return Err(Error::Sync("sync is off for this directory".into()));
    }
    run(&handle, app.inner(), &id, confirm).await;
    Ok(())
}

fn update_dir(app: &App, id: &str, f: impl FnOnce(&mut Directory)) -> Result<Directory> {
    let mut c = app.config();
    let d = c.directories.iter_mut().find(|d| d.id == id).ok_or_else(|| Error::NotFound(id.to_owned()))?;
    f(d);
    let d = d.clone();
    drop(c);
    app.save_config()?;
    Ok(d)
}

/// Turns on sync with a remote folder. Refused inside a folder the Nextcloud client already syncs.
#[tauri::command]
pub fn sync_enable(
    handle: AppHandle,
    app: AppState,
    dir: String,
    account: String,
    remote_path: String,
) -> Result<Directory> {
    let path = app.config().directory(&dir).map(|d| d.path.clone()).ok_or_else(|| Error::NotFound(dir.clone()))?;
    if bedrock_sync::managed_by_nextcloud_client(std::path::Path::new(&path)) {
        return Err(Error::Sync("This folder is synced by the Nextcloud client already.".into()));
    }
    let d = update_dir(&app, &dir, |d| {
        d.sync = Some(bedrock_core::config::SyncConfig { account, remote_path, skip_above_mb: None });
    })?;
    if app.open_id().as_deref() == Some(dir.as_str()) {
        start(&handle, app.inner(), &d);
    }
    Ok(d)
}

/// Adds a directory that mirrors a remote folder. A bare name gets a fresh folder in the app's
/// documents (the mobile case); an absolute path is used as is. The first sync runs on open.
#[tauri::command]
pub fn dir_add_remote(
    handle: AppHandle,
    app: AppState,
    path: String,
    account: String,
    remote_path: String,
) -> Result<Directory> {
    let mut local = std::path::PathBuf::from(&path);
    if !local.is_absolute() {
        let docs = handle.path().document_dir()?;
        std::fs::create_dir_all(&docs).map_err(|e| Error::Other(e.to_string()))?;
        let stem = bedrock_core::vault::sanitize(&path);
        local = docs.join(bedrock_core::fsutil::free_name(&docs, "", &stem, ""));
    }
    std::fs::create_dir_all(&local).map_err(|e| Error::Other(e.to_string()))?;
    let known = app.config().directories.len();
    let dir = app.config().add_directory(&local)?;
    let fresh = app.config().directories.len() > known;
    app.save_config()?;
    sync_enable(handle, app.clone(), dir.id.clone(), account, remote_path).inspect_err(|_| {
        if fresh {
            app.config().directories.retain(|d| d.id != dir.id);
            let _ = app.save_config();
        }
    })
}

#[tauri::command]
pub fn sync_disable(handle: AppHandle, app: AppState, dir: String) -> Result<Directory> {
    let d = update_dir(&app, &dir, |d| d.sync = None)?;
    if app.open_id().as_deref() == Some(dir.as_str()) {
        *app.sync.lock().unwrap_or_else(|e| e.into_inner()) = None;
        status(&handle, SyncState::Idle, "", Vec::new(), false);
    }
    Ok(d)
}
