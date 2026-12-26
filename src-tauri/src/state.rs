//! Application state shared by commands: configuration, the open directory and documents.

use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex, RwLock};

use bedrock_core::config::Config;
use bedrock_core::doc::Docs;
use bedrock_core::vault::Vault;

use crate::error::{Error, Result};

pub struct Paths {
    pub data: PathBuf,
}

impl Paths {
    pub fn config(&self) -> PathBuf {
        self.data.join("config.json")
    }

    pub fn dir_data(&self, id: &str) -> PathBuf {
        self.data.join("dirs").join(id)
    }

    pub fn cal_db(&self) -> PathBuf {
        self.data.join("cal.db")
    }
}

pub struct Open {
    pub id: String,
    pub vault: Arc<Vault>,
}

pub struct App {
    pub paths: Paths,
    pub device: String,
    pub config: Mutex<Config>,
    pub open: RwLock<Option<Open>>,
    pub docs: Arc<Docs>,
    pub search_cancel: Mutex<Arc<AtomicBool>>,
    pub cal: Mutex<Option<Arc<bedrock_cal::Store>>>,
    pub sync: Mutex<Option<Arc<crate::sync::Runner>>>,
    #[cfg(desktop)]
    pub watcher: Mutex<Option<crate::watcher::Watcher>>,
}

impl App {
    pub fn new(data: PathBuf) -> Self {
        let paths = Paths { data };
        let config = Config::load(&paths.config());
        let device = hostname::get()
            .ok()
            .map(|h| h.to_string_lossy().trim_end_matches(".local").to_owned())
            .filter(|h| !h.is_empty())
            .unwrap_or_else(|| "device".into());
        Self {
            paths,
            device,
            config: Mutex::new(config),
            open: RwLock::new(None),
            docs: Arc::new(Docs::default()),
            search_cancel: Mutex::new(Arc::new(AtomicBool::new(false))),
            cal: Mutex::new(None),
            sync: Mutex::new(None),
            #[cfg(desktop)]
            watcher: Mutex::new(None),
        }
    }

    pub fn config(&self) -> std::sync::MutexGuard<'_, Config> {
        self.config.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn save_config(&self) -> Result<()> {
        let c = self.config().clone();
        c.save(&self.paths.config())?;
        Ok(())
    }

    pub fn vault(&self) -> Result<Arc<Vault>> {
        self.open
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .as_ref()
            .map(|o| o.vault.clone())
            .ok_or_else(|| Error::NoDirectory("no directory open".into()))
    }

    pub fn open_id(&self) -> Option<String> {
        self.open.read().unwrap_or_else(|e| e.into_inner()).as_ref().map(|o| o.id.clone())
    }

    /// A note path from the UI: directory-relative, or absolute for loose files.
    pub fn abs(&self, path: &str) -> Result<PathBuf> {
        let p = Path::new(path);
        if p.is_absolute() {
            return Ok(p.to_owned());
        }
        Ok(self.vault()?.abs(path)?)
    }

    /// The UI path for an absolute path: relative inside the open directory, else absolute.
    pub fn ui_path(&self, abs: &Path) -> String {
        if let Ok(v) = self.vault()
            && let Some(rel) = bedrock_core::fsutil::relative(v.root(), abs)
        {
            return rel;
        }
        abs.to_string_lossy().into_owned()
    }
}
