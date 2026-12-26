//! Settings schema: the single definition shared with the UI through generated bindings.

use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};
use specta::Type;

use crate::error::{IoContext, Result};
use crate::fsutil;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, Type)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    #[default]
    System,
    Light,
    Dark,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, Type)]
#[serde(rename_all = "lowercase")]
pub enum SortKey {
    #[default]
    Name,
    Modified,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(default, rename_all = "camelCase")]
pub struct Sort {
    pub key: SortKey,
    pub descending: bool,
}

impl Default for Sort {
    fn default() -> Self {
        Self { key: SortKey::Name, descending: false }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
    pub theme: Theme,
    pub accent: String,
    pub editor_font: String,
    pub editor_font_size: u32,
    pub permanent_props: Vec<String>,
    pub linked_mentions: bool,
    /// Shows the linked file's creation date before each wikilink.
    pub link_dates: bool,
    pub source_mode_default: bool,
    pub spellcheck: bool,
    /// Command id → chords, overriding the defaults in `src/commands.ts`.
    pub hotkeys: BTreeMap<String, Vec<String>>,
    pub switcher_tag_sort: Sort,
    pub files_sort: Sort,
    pub tags_sort_by_count: bool,
    /// Days from today a new task is due; `None` leaves new tasks without a date.
    pub task_due_days: Option<u32>,
    /// Local time (`HH:MM`) a new task is due; empty makes it an all-day date.
    pub task_due_time: String,
    /// Settings format version; lets new defaults reach settings saved before they existed.
    /// Missing means saved before versions existed, hence 0, not the current version.
    #[serde(default)]
    pub version: u32,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: Theme::System,
            accent: String::new(),
            editor_font: String::new(),
            editor_font_size: 16,
            permanent_props: vec!["tags".into(), "urls".into(), "aliases".into(), "responsible".into()],
            linked_mentions: true,
            link_dates: true,
            source_mode_default: false,
            spellcheck: true,
            hotkeys: BTreeMap::new(),
            switcher_tag_sort: Sort { key: SortKey::Modified, descending: true },
            files_sort: Sort::default(),
            tags_sort_by_count: false,
            task_due_days: Some(1),
            task_due_time: "09:00".into(),
            version: SETTINGS_VERSION,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(default, rename_all = "camelCase")]
pub struct DirSettings {
    pub new_note_folder: String,
    pub attachment_folder: String,
    pub daily_folder: String,
    pub daily_format: String,
    pub daily_template: String,
    pub templates_folder: String,
    pub ignore: Vec<String>,
}

impl Default for DirSettings {
    fn default() -> Self {
        Self {
            new_note_folder: String::new(),
            attachment_folder: "attachments".into(),
            daily_folder: "Daily".into(),
            daily_format: "YYYY-MM-DD".into(),
            daily_template: String::new(),
            templates_folder: "Templates".into(),
            ignore: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct SyncConfig {
    pub account: String,
    pub remote_path: String,
    #[serde(default)]
    pub skip_above_mb: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct Directory {
    pub id: String,
    pub name: String,
    pub path: String,
    #[serde(default)]
    pub settings: DirSettings,
    #[serde(default)]
    pub sync: Option<SyncConfig>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "lowercase")]
pub enum AccountKind {
    Nextcloud,
    /// OpenCloud (the oCIS fork): personal space over Nextcloud-style WebDAV, signed in with an app token.
    Opencloud,
    Dav,
}

impl AccountKind {
    /// Servers whose folder ETags change with their subtree and whose files carry stable ids, so sync
    /// can skip unchanged folders and follow remote moves.
    pub fn tracks_tree(self) -> bool {
        matches!(self, AccountKind::Nextcloud | AccountKind::Opencloud)
    }
}

/// Secrets live in the OS keychain under the account id.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct Account {
    pub id: String,
    pub kind: AccountKind,
    pub server: String,
    pub user: String,
    #[serde(default)]
    pub calendars: bool,
    #[serde(default)]
    pub default_task_list: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, Type)]
#[serde(default, rename_all = "camelCase")]
pub struct Config {
    pub settings: Settings,
    pub directories: Vec<Directory>,
    pub active: Option<String>,
    pub accounts: Vec<Account>,
}

const SETTINGS_VERSION: u32 = 1;

impl Settings {
    /// Applies defaults introduced after these settings were saved, once each.
    fn upgrade(&mut self) {
        if self.version < 1 && !self.permanent_props.iter().any(|p| p == "responsible") {
            self.permanent_props.push("responsible".into());
        }
        self.version = SETTINGS_VERSION;
    }
}

impl Config {
    /// A missing or unreadable file yields defaults; settings are never a reason not to start.
    pub fn load(path: &Path) -> Self {
        let mut c: Self = std::fs::read(path).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        c.settings.upgrade();
        c
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        let bytes = serde_json::to_vec_pretty(self)?;
        fsutil::write_atomic(path, &bytes)
    }

    /// iOS moves the app's data container on every install and update, so directories kept in the
    /// app's documents are re-rooted under the current documents folder. Returns whether any moved.
    pub fn relocate(&mut self, docs: &Path) -> bool {
        let docs = docs.canonicalize().unwrap_or_else(|_| docs.to_path_buf());
        let mut moved = false;
        for d in &mut self.directories {
            let Some((_, rest)) = d.path.split_once("/Documents/") else { continue };
            let here = docs.join(rest);
            if Path::new(&d.path).starts_with(&docs) || !here.is_dir() {
                continue;
            }
            d.path = here.to_string_lossy().into_owned();
            moved = true;
        }
        moved
    }

    pub fn directory(&self, id: &str) -> Option<&Directory> {
        self.directories.iter().find(|d| d.id == id)
    }

    pub fn add_directory(&mut self, path: &Path) -> Result<Directory> {
        let canonical = path.canonicalize().at(path)?;
        let path_str = canonical.to_string_lossy().into_owned();
        if let Some(d) = self.directories.iter().find(|d| d.path == path_str) {
            return Ok(d.clone());
        }
        let name = canonical.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| path_str.clone());
        let dir = Directory {
            id: uuid::Uuid::new_v4().simple().to_string(),
            name,
            path: path_str,
            settings: DirSettings::default(),
            sync: None,
        };
        self.directories.push(dir.clone());
        Ok(dir)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn partial_json_fills_defaults() {
        let c: Config = serde_json::from_str(r#"{"settings":{"theme":"dark"}}"#).unwrap();
        assert_eq!(c.settings.theme, Theme::Dark);
        assert_eq!(c.settings.permanent_props, ["tags", "urls", "aliases", "responsible"]);
    }

    #[test]
    fn old_settings_gain_new_defaults_once() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("config.json");
        std::fs::write(&p, r#"{"settings":{"permanentProps":["tags"]}}"#).unwrap();
        let c = Config::load(&p);
        assert_eq!(c.settings.permanent_props, ["tags", "responsible"]);
        c.save(&p).unwrap();
        let mut again = Config::load(&p);
        again.settings.permanent_props.retain(|k| k != "responsible");
        again.save(&p).unwrap();
        assert_eq!(Config::load(&p).settings.permanent_props, ["tags"], "a removed default stays removed");
    }

    #[test]
    fn relocate_follows_a_moved_container() {
        let d = tempfile::tempdir().unwrap();
        let docs = d.path().join("NEW/Documents");
        std::fs::create_dir_all(docs.join("Notes")).unwrap();
        let mut c = Config::default();
        let dir = |path: &str| Directory {
            id: path.into(),
            name: "x".into(),
            path: path.into(),
            settings: DirSettings::default(),
            sync: None,
        };
        c.directories.push(dir("/private/var/mobile/Containers/Data/Application/OLD/Documents/Notes"));
        c.directories.push(dir("/private/var/mobile/Containers/Data/Application/OLD/Documents/Gone"));
        c.directories.push(dir("/Users/someone/Notes"));
        assert!(c.relocate(&docs));
        let docs = docs.canonicalize().unwrap();
        assert_eq!(Path::new(&c.directories[0].path), docs.join("Notes"));
        assert!(c.directories[1].path.contains("/OLD/"), "a folder that is not there is left alone");
        assert_eq!(c.directories[2].path, "/Users/someone/Notes");
        assert!(!c.relocate(&docs), "already current");
    }

    #[test]
    fn add_directory_is_idempotent() {
        let d = tempfile::tempdir().unwrap();
        let mut c = Config::default();
        let a = c.add_directory(d.path()).unwrap();
        let b = c.add_directory(d.path()).unwrap();
        assert_eq!(a.id, b.id);
        assert_eq!(c.directories.len(), 1);
    }
}
