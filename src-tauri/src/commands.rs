//! IPC commands: thin adapters from the UI to the crates. No logic beyond wiring.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use base64::Engine as _;
use bedrock_core::config::{Config, Directory, Settings, Sort};
use bedrock_core::extract::{Heading, Prop};
use bedrock_core::props::{TextEdit, set_prop_edit, utf16_offset};
use bedrock_core::search::{Query, Results};
use bedrock_core::switcher::{self, Match};
use bedrock_core::vault::{Backlink, Changes, FileInfo, TagCount, Vault};
use bedrock_core::{excalidraw, template};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager, State};
use tauri_specta::Event;

use crate::error::{Error, Result};
use crate::events::{DocMoved, DocReload, IndexChanged, Notice};
use crate::state::{App, Open};

type AppState<'a> = State<'a, Arc<App>>;

const SAVE_IDLE: Duration = Duration::from_millis(1500);

#[derive(Serialize, specta::Type)]
pub struct Init {
    pub config: Config,
    pub platform: String,
    pub mobile: bool,
    pub device: String,
    pub version: String,
}

#[derive(Serialize, specta::Type)]
pub struct Listing {
    pub directory: Directory,
    pub files: Vec<FileInfo>,
    pub folders: Vec<String>,
}

#[derive(Serialize, Deserialize, specta::Type, Clone)]
pub struct NoteMeta {
    pub headings: Vec<Heading>,
    pub props: Vec<Prop>,
    pub tags: Vec<String>,
    /// Frontmatter block in UTF-16 units, hidden in live preview.
    pub frontmatter: Option<(u32, u32)>,
}

#[derive(Serialize, specta::Type)]
pub struct DocData {
    pub text: String,
    pub meta: NoteMeta,
}

fn meta_of(text: &str) -> NoteMeta {
    let m = Vault::meta_of(text);
    NoteMeta {
        headings: m.headings,
        props: m.props,
        tags: m.tags,
        frontmatter: m.frontmatter.map(|r| (utf16_offset(text, r.start), utf16_offset(text, r.end))),
    }
}

#[tauri::command]
pub fn app_init(app: AppState) -> Init {
    Init {
        config: app.config().clone(),
        platform: std::env::consts::OS.to_owned(),
        mobile: cfg!(mobile),
        device: app.device.clone(),
        version: env!("CARGO_PKG_VERSION").to_owned(),
    }
}

#[tauri::command]
pub fn settings_save(app: AppState, settings: Settings) -> Result<()> {
    app.config().settings = settings;
    app.save_config()
}

/// Asks for a folder with the native dialog. Mobile has no folder picker; directories live in app storage.
#[tauri::command]
pub async fn dir_pick(handle: AppHandle) -> Result<Option<String>> {
    #[cfg(desktop)]
    {
        use tauri_plugin_dialog::DialogExt;
        let (tx, rx) = tokio::sync::oneshot::channel();
        handle.dialog().file().pick_folder(move |p| {
            let _ = tx.send(p.and_then(|p| p.into_path().ok()));
        });
        Ok(rx.await.ok().flatten().map(|p| p.to_string_lossy().into_owned()))
    }
    #[cfg(mobile)]
    {
        let _ = handle;
        Ok(None)
    }
}

/// Adds a directory. On mobile a bare name creates a folder in the app's documents.
#[tauri::command]
pub fn dir_add(handle: AppHandle, app: AppState, path: String) -> Result<Directory> {
    let mut p = std::path::PathBuf::from(&path);
    if !p.is_absolute() {
        let docs = handle.path().document_dir()?;
        p = docs.join(bedrock_core::vault::sanitize(&path));
    }
    std::fs::create_dir_all(&p).map_err(|e| Error::Other(e.to_string()))?;
    let dir = app.config().add_directory(&p)?;
    app.save_config()?;
    Ok(dir)
}

#[tauri::command]
pub fn dir_remove(app: AppState, id: String) -> Result<()> {
    if app.open_id().as_deref() == Some(id.as_str()) {
        close_dir(&app);
    }
    let mut c = app.config();
    c.directories.retain(|d| d.id != id);
    if c.active.as_deref() == Some(id.as_str()) {
        c.active = None;
    }
    drop(c);
    let _ = std::fs::remove_dir_all(app.paths.dir_data(&id));
    app.save_config()
}

#[tauri::command]
pub fn dir_update(app: AppState, directory: Directory) -> Result<()> {
    let mut c = app.config();
    if let Some(d) = c.directories.iter_mut().find(|d| d.id == directory.id) {
        *d = directory;
    }
    drop(c);
    app.save_config()
}

fn close_dir(app: &App) {
    for (p, e) in app.docs.save_all() {
        eprintln!("save failed for {}: {e}", p.display());
    }
    #[cfg(desktop)]
    {
        *app.watcher.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }
    *app.open.write().unwrap_or_else(|e| e.into_inner()) = None;
    *app.sync.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

/// Opens a directory: the tree comes from the cache at once, the reconcile follows in the background.
#[tauri::command]
pub async fn dir_open(handle: AppHandle, app: AppState<'_>, id: String) -> Result<Listing> {
    let directory = app.config().directory(&id).cloned().ok_or_else(|| Error::NotFound(id.clone()))?;
    if app.open_id().as_deref() != Some(id.as_str()) {
        close_dir(&app);
        let root = std::path::PathBuf::from(&directory.path);
        let db = app.paths.dir_data(&id).join("index.db");
        let settings = directory.settings.clone();
        let vault = tauri::async_runtime::spawn_blocking(move || Vault::open(&root, settings, &db))
            .await
            .map_err(|e| Error::Other(e.to_string()))??;
        let vault = Arc::new(vault);
        let _ = handle.asset_protocol_scope().allow_directory(vault.root(), true);
        *app.open.write().unwrap_or_else(|e| e.into_inner()) = Some(Open { id: id.clone(), vault: vault.clone() });
        app.config().active = Some(id.clone());
        app.save_config()?;
        #[cfg(desktop)]
        match crate::watcher::start(&handle, vault.root().to_owned()) {
            Ok(w) => *app.watcher.lock().unwrap_or_else(|e| e.into_inner()) = Some(w),
            Err(e) => eprintln!("watcher: {e}"),
        }
        spawn_reconcile(handle.clone(), vault.clone());
        crate::sync::start(&handle, app.inner(), &directory);
    } else {
        spawn_reconcile(handle.clone(), app.vault()?);
    }
    let vault = app.vault()?;
    Ok(Listing { directory, files: vault.files(), folders: vault.folders() })
}

fn spawn_reconcile(handle: AppHandle, vault: Arc<Vault>) {
    tauri::async_runtime::spawn_blocking(move || match vault.reconcile() {
        Ok(paths) => {
            let _ = IndexChanged { paths, ready: true }.emit(&handle);
        }
        Err(e) => {
            let _ = Notice { message: format!("Indexing failed: {e}"), error: true }.emit(&handle);
        }
    });
}

#[tauri::command]
pub fn files_list(app: AppState) -> Result<Listing> {
    let vault = app.vault()?;
    let id = app.open_id().unwrap_or_default();
    let directory = app.config().directory(&id).cloned().ok_or(Error::NotFound(id))?;
    Ok(Listing { directory, files: vault.files(), folders: vault.folders() })
}

#[tauri::command]
pub fn workspace_load(app: AppState, id: String) -> Option<String> {
    std::fs::read_to_string(app.paths.dir_data(&id).join("workspace.json")).ok()
}

#[tauri::command]
pub fn workspace_save(app: AppState, id: String, json: String) -> Result<()> {
    bedrock_core::fsutil::write_atomic(&app.paths.dir_data(&id).join("workspace.json"), json.as_bytes())?;
    Ok(())
}

#[tauri::command]
pub fn doc_open(handle: AppHandle, app: AppState, path: String) -> Result<DocData> {
    let abs = app.abs(&path)?;
    lift_tags_on_first_open(&handle, &app, &path, &abs);
    let text = app.docs.open(&abs)?;
    let meta = meta_of(&text);
    Ok(DocData { text, meta })
}

/// A tag line at the top of a note becomes its `tags` property the first time the note opens.
fn lift_tags_on_first_open(handle: &AppHandle, app: &App, path: &str, abs: &std::path::Path) {
    if !path.ends_with(".md") || app.docs.is_open(abs) {
        return;
    }
    let Ok(text) = std::fs::read_to_string(abs) else { return };
    if excalidraw::is_plugin_file(path, &text) {
        return;
    }
    let Some(lifted) = bedrock_core::props::lift_leading_tags(&text) else { return };
    if bedrock_core::fsutil::write_atomic(abs, lifted.as_bytes()).is_err() {
        return;
    }
    if let Ok(v) = app.vault()
        && let Some(rel) = bedrock_core::fsutil::relative(v.root(), abs)
        && let Ok(changed) = v.refresh(&[rel])
    {
        let _ = IndexChanged { paths: changed, ready: true }.emit(handle);
    }
    crate::sync::after_save(handle, path);
}

/// Receives the editor's full text, returns fresh metadata and schedules the save.
#[tauri::command]
pub fn doc_update(handle: AppHandle, app: AppState, path: String, text: String, origin: String) -> Result<NoteMeta> {
    let abs = app.abs(&path)?;
    let meta = meta_of(&text);
    let before = app.docs.text(&abs);
    let version = app.docs.update(&abs, text.clone())?;
    if before.as_deref() != Some(text.as_str()) {
        let _ = DocReload { path: path.clone(), text, origin: Some(origin) }.emit(&handle);
    }
    let app = app.inner().clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(SAVE_IDLE).await;
        if app.docs.version(&abs) == Some(version) {
            save_and_index(&handle, &app, &path);
        }
    });
    Ok(meta)
}

fn save_and_index(handle: &AppHandle, app: &App, path: &str) {
    let Ok(abs) = app.abs(path) else { return };
    match app.docs.save(&abs) {
        Ok(true) => {
            if let Ok(v) = app.vault()
                && let Some(rel) = bedrock_core::fsutil::relative(v.root(), &abs)
                && let Ok(changed) = v.refresh(&[rel])
                && !changed.is_empty()
            {
                let _ = IndexChanged { paths: changed, ready: true }.emit(handle);
            }
            crate::sync::after_save(handle, path);
        }
        Ok(false) => {}
        Err(e) => {
            let _ = Notice { message: format!("Saving failed: {e}"), error: true }.emit(handle);
        }
    }
}

#[tauri::command]
pub fn doc_save(handle: AppHandle, app: AppState, path: String) {
    save_and_index(&handle, &app, &path);
}

#[tauri::command]
pub fn doc_close(app: AppState, path: String) -> Result<()> {
    app.docs.close(&app.abs(&path)?)?;
    Ok(())
}

#[tauri::command]
pub fn docs_flush(app: AppState) -> Result<()> {
    match app.docs.save_all().into_iter().next() {
        Some((_, e)) => Err(e.into()),
        None => Ok(()),
    }
}

/// The text edit that sets a property; the editor applies it so undo works.
#[tauri::command]
pub fn prop_set(app: AppState, path: String, key: String, value: serde_json::Value) -> Result<Option<TextEdit>> {
    let abs = app.abs(&path)?;
    let text = app.docs.text(&abs).ok_or_else(|| Error::NotFound(path.clone()))?;
    Ok(set_prop_edit(&text, &key, &value))
}

#[tauri::command]
pub fn prop_keys(app: AppState) -> Result<Vec<String>> {
    Ok(app.vault()?.prop_keys()?)
}

#[tauri::command]
pub fn note_create(app: AppState, folder: Option<String>, title: String, template: Option<String>) -> Result<String> {
    let vault = app.vault()?;
    let folder = folder.unwrap_or_else(|| vault.settings().new_note_folder.clone());
    let content = match template {
        Some(t) => render_template(&vault, &t, &title)?,
        None => String::new(),
    };
    Ok(vault.create_note(&folder, &title, &content)?)
}

fn render_template(vault: &Vault, path: &str, title: &str) -> Result<String> {
    let text = vault.read_text(path)?;
    Ok(template::render(&text, title, &chrono::Local::now().naive_local()))
}

#[tauri::command]
pub fn folder_create(app: AppState, path: String) -> Result<()> {
    Ok(app.vault()?.create_folder(&path)?)
}

#[tauri::command]
pub fn file_rename(handle: AppHandle, app: AppState, old: String, new: String) -> Result<Changes> {
    let changes = app.vault()?.rename(&old, &new, &app.docs)?;
    let _ = DocMoved { moved: changes.moved.clone() }.emit(&handle);
    for (abs, text) in &changes.reloads {
        let path = app.ui_path(std::path::Path::new(abs));
        let _ = DocReload { path, text: text.clone(), origin: None }.emit(&handle);
    }
    let _ = IndexChanged { paths: changes.paths.clone(), ready: true }.emit(&handle);
    Ok(changes)
}

/// Desktop: to the OS trash. Mobile: deleted (the UI confirms first).
#[tauri::command]
pub fn file_delete(handle: AppHandle, app: AppState, path: String) -> Result<()> {
    let vault = app.vault()?;
    let abs = vault.abs(&path)?;
    #[cfg(desktop)]
    trash::delete(&abs).map_err(|e| Error::Other(e.to_string()))?;
    #[cfg(mobile)]
    {
        let r = if abs.is_dir() { std::fs::remove_dir_all(&abs) } else { std::fs::remove_file(&abs) };
        r.map_err(|e| Error::Other(e.to_string()))?;
    }
    // Its editor closes after this and must not save it back into being.
    app.docs.discard(&abs);
    let changed = vault.forget(&path)?;
    let _ = IndexChanged { paths: changed, ready: true }.emit(&handle);
    Ok(())
}

#[tauri::command]
pub fn file_open_external(handle: AppHandle, app: AppState, path: String) -> Result<()> {
    use tauri_plugin_opener::OpenerExt;
    let abs = app.abs(&path)?;
    handle.opener().open_path(abs.to_string_lossy(), None::<&str>).map_err(|e| Error::Other(e.to_string()))
}

#[tauri::command]
pub fn file_reveal(handle: AppHandle, app: AppState, path: String) -> Result<()> {
    use tauri_plugin_opener::OpenerExt;
    let abs = app.abs(&path)?;
    handle.opener().reveal_item_in_dir(abs).map_err(|e| Error::Other(e.to_string()))
}

/// Saves pasted or dropped bytes to the attachment folder; returns the new path.
#[tauri::command]
pub fn attachment_save(app: AppState, name: String, data: String) -> Result<String> {
    let vault = app.vault()?;
    let bytes = base64::engine::general_purpose::STANDARD.decode(data).map_err(|e| Error::Other(e.to_string()))?;
    let folder = vault.settings().attachment_folder.trim_matches('/').to_owned();
    let name = bedrock_core::vault::sanitize(&name);
    let rel = if folder.is_empty() { name } else { format!("{folder}/{name}") };
    Ok(vault.create_file(&rel, &bytes)?)
}

#[tauri::command]
pub fn text_read(app: AppState, path: String) -> Result<String> {
    let abs = app.abs(&path)?;
    std::fs::read_to_string(&abs).map_err(|e| Error::Other(e.to_string()))
}

#[tauri::command]
pub fn resolve_link(app: AppState, target: String, from: String) -> Result<Option<String>> {
    Ok(app.vault()?.resolve(&target, &from))
}

#[tauri::command]
pub fn link_text(app: AppState, path: String) -> Result<String> {
    Ok(app.vault()?.link_text(&path))
}

#[tauri::command]
pub fn switcher_files(app: AppState, query: String) -> Result<Vec<Match>> {
    Ok(switcher::files(&query, &app.vault()?.switch_candidates(), 50))
}

#[tauri::command]
pub fn switcher_tags(app: AppState, query: String) -> Result<Vec<TagCount>> {
    Ok(switcher::tags(&query, &app.vault()?.tags()?, 50))
}

#[tauri::command]
pub fn tag_files(app: AppState, tag: String, sort: Sort) -> Result<Vec<FileInfo>> {
    Ok(app.vault()?.files_with_tag(&tag, &sort)?)
}

#[tauri::command]
pub fn tags(app: AppState) -> Result<Vec<TagCount>> {
    Ok(app.vault()?.tags()?)
}

#[tauri::command]
pub fn backlinks(app: AppState, path: String) -> Result<Vec<Backlink>> {
    Ok(app.vault()?.backlinks(&path)?)
}

/// Searches all files. `None` when a newer search took over: a new one cancels the one still running.
#[tauri::command]
pub async fn search(app: AppState<'_>, query: Query) -> Result<Option<Results>> {
    let vault = app.vault()?;
    let cancel = Arc::new(AtomicBool::new(false));
    std::mem::replace(&mut *app.search_cancel.lock().unwrap_or_else(|e| e.into_inner()), cancel.clone())
        .store(true, Ordering::Relaxed);
    let found = tauri::async_runtime::spawn_blocking(move || vault.search(&query, &cancel))
        .await
        .map_err(|e| Error::Other(e.to_string()))?;
    match found {
        Ok(results) => Ok(Some(results)),
        Err(bedrock_core::Error::Cancelled) => Ok(None),
        Err(e) => Err(e.into()),
    }
}

/// Opens (creating if needed) the daily note `offset` days from today.
#[tauri::command]
pub fn daily_note(app: AppState, offset: i32) -> Result<String> {
    let vault = app.vault()?;
    let s = vault.settings().clone();
    let day = chrono::Local::now().naive_local() + chrono::Duration::days(i64::from(offset));
    let name = template::format_date(&day, &s.daily_format);
    let folder = s.daily_folder.trim_matches('/');
    let rel = if folder.is_empty() { format!("{name}.md") } else { format!("{folder}/{name}.md") };
    if vault.file(&rel).is_some() || vault.abs(&rel)?.exists() {
        return Ok(rel);
    }
    let content = if s.daily_template.is_empty() {
        String::new()
    } else {
        let t = vault.read_text(&s.daily_template).unwrap_or_default();
        template::render(&t, &name, &day)
    };
    Ok(vault.create_file(&rel, content.as_bytes())?)
}

#[tauri::command]
pub fn templates(app: AppState) -> Result<Vec<String>> {
    let vault = app.vault()?;
    let folder = format!("{}/", vault.settings().templates_folder.trim_matches('/'));
    Ok(vault.files().into_iter().map(|f| f.path).filter(|p| p.starts_with(&folder) && p.ends_with(".md")).collect())
}

#[tauri::command]
pub fn template_render(app: AppState, path: String, title: String) -> Result<String> {
    let vault = app.vault()?;
    render_template(&vault, &path, &title)
}

#[derive(Serialize, specta::Type)]
pub struct DrawingData {
    pub scene: String,
    pub embeds: Vec<excalidraw::Embed>,
    /// Obsidian plugin file (markdown wrapper) or plain `.excalidraw` JSON.
    pub plugin: bool,
}

#[tauri::command]
pub fn drawing_load(app: AppState, path: String) -> Result<DrawingData> {
    let abs = app.abs(&path)?;
    let text = std::fs::read_to_string(&abs).map_err(|e| Error::Other(e.to_string()))?;
    if path.ends_with(".excalidraw") {
        return Ok(DrawingData { scene: text, embeds: Vec::new(), plugin: false });
    }
    let loaded = excalidraw::load(&text)?;
    Ok(DrawingData { scene: loaded.scene, embeds: loaded.embedded, plugin: true })
}

/// Saves a drawing; unchanged scenes are never rewritten. `images` are new embedded images (name, base64).
#[tauri::command]
pub fn drawing_save(
    handle: AppHandle,
    app: AppState,
    path: String,
    scene: String,
    images: Vec<(String, String, String)>,
) -> Result<DrawingSaved> {
    let abs = app.abs(&path)?;
    let original = std::fs::read_to_string(&abs).unwrap_or_default();
    let mut new_scene = None;
    let new_text = if path.ends_with(".excalidraw") {
        excalidraw::save_plain(&original, &scene)?
    } else {
        let mut embeds = Vec::new();
        for (file_id, name, data) in images {
            let target = attachment_save(app.clone(), name, data)?;
            embeds.push(excalidraw::Embed { id: file_id, source: excalidraw::EmbedSource::Image { target } });
        }
        excalidraw::save(&original, &scene, &embeds)?.map(|s| {
            new_scene = s.scene;
            s.text
        })
    };
    let Some(text) = new_text else { return Ok(DrawingSaved { written: false, scene: None }) };
    bedrock_core::fsutil::write_atomic(&abs, text.as_bytes())?;
    if let Ok(v) = app.vault()
        && let Some(rel) = bedrock_core::fsutil::relative(v.root(), &abs)
        && let Ok(changed) = v.refresh(&[rel])
    {
        let _ = IndexChanged { paths: changed, ready: true }.emit(&handle);
    }
    crate::sync::after_save(&handle, &path);
    Ok(DrawingSaved { written: true, scene: new_scene })
}

#[derive(Serialize, specta::Type)]
pub struct DrawingSaved {
    pub written: bool,
    /// Set when new text ids were shortened; the editor must continue from this scene.
    pub scene: Option<String>,
}

#[tauri::command]
pub fn drawing_create(app: AppState, folder: String) -> Result<String> {
    let vault = app.vault()?;
    let stem = format!("Drawing {}", chrono::Local::now().format("%Y-%m-%d %H.%M.%S"));
    let rel = if folder.is_empty() { format!("{stem}.excalidraw") } else { format!("{folder}/{stem}.excalidraw") };
    let empty = r#"{"type":"excalidraw","version":2,"source":"bedrock","elements":[],"appState":{},"files":{}}"#;
    Ok(vault.create_file(&rel, empty.as_bytes())?)
}

/// Headings of any note, for `[[note#` completion.
#[tauri::command]
pub fn note_headings(app: AppState, path: String) -> Result<Vec<Heading>> {
    let abs = app.abs(&path)?;
    let text = app
        .docs
        .text(&abs)
        .map_or_else(|| std::fs::read_to_string(&abs).map_err(|e| Error::Other(e.to_string())), Ok)?;
    Ok(Vault::meta_of(&text).headings)
}

/// Opens a web or mail link in the system browser; the webview itself never navigates away.
#[tauri::command]
pub fn open_url(handle: AppHandle, url: String) -> Result<()> {
    use tauri_plugin_opener::OpenerExt;
    if !(url.starts_with("https://") || url.starts_with("http://") || url.starts_with("mailto:")) {
        return Err(Error::Other(format!("not a web link: {url}")));
    }
    handle.opener().open_url(url, None::<&str>).map_err(|e| Error::Other(e.to_string()))
}

/// UI errors land in the app log, where they can be diagnosed.
#[tauri::command]
pub fn log_error(message: String) {
    eprintln!("[ui] {message}");
}
