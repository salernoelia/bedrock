use serde::{Deserialize, Serialize};

/// Files whose content or existence changed; the UI refreshes tree and views.
#[derive(Debug, Clone, Serialize, Deserialize, specta::Type, tauri_specta::Event)]
pub struct IndexChanged {
    pub paths: Vec<String>,
    /// True once the startup reconcile finished.
    pub ready: bool,
}

/// An open document's text changed outside its editor.
#[derive(Debug, Clone, Serialize, Deserialize, specta::Type, tauri_specta::Event)]
pub struct DocReload {
    pub path: String,
    pub text: String,
    /// The editor that caused the change, which must not apply it again.
    pub origin: Option<String>,
}

/// A document moved (rename), so tabs follow it.
#[derive(Debug, Clone, Serialize, Deserialize, specta::Type, tauri_specta::Event)]
pub struct DocMoved {
    pub moved: Vec<(String, String)>,
}

/// A message for the user: conflicts, failures in background work.
#[derive(Debug, Clone, Serialize, Deserialize, specta::Type, tauri_specta::Event)]
pub struct Notice {
    pub message: String,
    pub error: bool,
}

/// Files opened from the OS (file association, drag onto the dock, share sheet).
#[derive(Debug, Clone, Serialize, Deserialize, specta::Type, tauri_specta::Event)]
pub struct OpenPaths {
    pub paths: Vec<String>,
}

/// Calendar data changed (sync or local edit); calendar views reload.
#[derive(Debug, Clone, Serialize, Deserialize, specta::Type, tauri_specta::Event)]
pub struct CalChanged {}
