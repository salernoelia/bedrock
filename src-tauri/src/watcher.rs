//! Desktop file watcher: reindexes changed files and merges external edits into open notes.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use notify::{RecommendedWatcher, RecursiveMode, Watcher as _};
use tauri::{AppHandle, Manager};
use tauri_specta::Event;

use crate::events::{DocReload, IndexChanged, Notice};
use crate::state::App;
use bedrock_core::doc::External;

pub struct Watcher {
    _inner: RecommendedWatcher,
}

pub fn start(app: &AppHandle, root: PathBuf) -> notify::Result<Watcher> {
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<PathBuf>();
    let mut inner = notify::recommended_watcher(move |res: notify::Result<notify::Event>| {
        if let Ok(ev) = res {
            for p in ev.paths {
                let _ = tx.send(p);
            }
        }
    })?;
    inner.watch(&root, RecursiveMode::Recursive)?;
    let handle = app.clone();
    tauri::async_runtime::spawn(async move {
        while let Some(first) = rx.recv().await {
            // Collect a burst of events (saves write temp file + rename) into one batch.
            let mut batch = vec![first];
            tokio::time::sleep(Duration::from_millis(100)).await;
            while let Ok(p) = rx.try_recv() {
                batch.push(p);
            }
            batch.sort();
            batch.dedup();
            handle_batch(&handle, &root, batch);
        }
    });
    Ok(Watcher { _inner: inner })
}

fn handle_batch(handle: &AppHandle, root: &std::path::Path, batch: Vec<PathBuf>) {
    let app = handle.state::<Arc<App>>();
    let Ok(vault) = app.vault() else { return };
    if vault.root() != root {
        return;
    }
    let rels: Vec<String> = batch.iter().filter_map(|p| bedrock_core::fsutil::relative(root, p)).collect();
    for abs in &batch {
        if !app.docs.is_open(abs) {
            continue;
        }
        match app.docs.external_change(abs, &app.device) {
            Ok(External::None) => {}
            Ok(External::Reload(text)) => {
                let _ = DocReload { path: app.ui_path(abs), text, origin: None }.emit(handle);
            }
            Ok(External::Conflict { text, conflict }) => {
                let _ = DocReload { path: app.ui_path(abs), text, origin: None }.emit(handle);
                let _ =
                    Notice { message: format!("Edits kept in {}", app.ui_path(&conflict)), error: false }.emit(handle);
            }
            Err(e) => {
                let _ = Notice { message: e.to_string(), error: true }.emit(handle);
            }
        }
    }
    match vault.refresh(&rels) {
        Ok(changed) if !changed.is_empty() => {
            let _ = IndexChanged { paths: changed, ready: true }.emit(handle);
        }
        Ok(_) => {}
        Err(e) => {
            let _ = Notice { message: e.to_string(), error: true }.emit(handle);
        }
    }
}
