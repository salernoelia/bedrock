//! File sync between a local directory and a WebDAV folder.

mod engine;
pub mod reconcile;
mod state;

use std::path::{Path, PathBuf};

pub use engine::{Config, Engine, PendingDeletions, Report};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(transparent)]
    Dav(#[from] bedrock_dav::Error),
    #[error(transparent)]
    Core(#[from] bedrock_core::Error),
    #[error("sync state: {0}")]
    Db(#[from] rusqlite::Error),
    #[error("io error at {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("remote listing failed ({0}); nothing was changed")]
    Listing(String),
    #[error("{0} changed during sync; it will be synced on the next run")]
    LocalChanged(String),
}

// The UI only shows the message, so the error crosses IPC as its display string.
impl serde::Serialize for Error {
    fn serialize<S: serde::Serializer>(&self, s: S) -> std::result::Result<S::Ok, S::Error> {
        s.serialize_str(&self.to_string())
    }
}

pub type Result<T> = std::result::Result<T, Error>;

pub(crate) fn io_at(path: &Path) -> impl FnOnce(std::io::Error) -> Error + '_ {
    move |source| Error::Io { path: path.to_owned(), source }
}

/// True when `path` or an ancestor holds the Nextcloud desktop client's journal; Bedrock sync must then
/// stay off because the client already syncs the folder.
pub fn managed_by_nextcloud_client(path: &Path) -> bool {
    path.ancestors().any(|dir| {
        std::fs::read_dir(dir).is_ok_and(|entries| {
            entries.flatten().any(|e| {
                let name = e.file_name();
                let name = name.to_string_lossy();
                (name.starts_with(".sync_") || name.starts_with("._sync_")) && name.ends_with(".db")
            })
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_client_journal_in_ancestor() {
        let d = tempfile::tempdir().unwrap();
        let inner = d.path().join("Nextcloud/Notes/sub");
        std::fs::create_dir_all(&inner).unwrap();
        assert!(!managed_by_nextcloud_client(&inner));
        std::fs::write(d.path().join("Nextcloud/._sync_abc123.db"), "").unwrap();
        assert!(managed_by_nextcloud_client(&inner));
        assert!(!managed_by_nextcloud_client(d.path()));
    }
}
