//! Sync state in the directory's `index.db`, in tables of its own beside core's index.

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Mutex, MutexGuard};
use std::time::Duration;

use rusqlite::{Connection, OptionalExtension, params};

use crate::Result;

/// The last state of one file that both sides agreed on. `size` and `mtime` (ms) are local.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BaseRow {
    pub path: String,
    pub etag: String,
    pub fileid: Option<String>,
    pub hash: String,
    pub size: u64,
    pub mtime: i64,
}

pub struct State {
    // Calls are short and never held across an await, so a plain mutex suffices.
    conn: Mutex<Connection>,
}

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS sync_base(
  path TEXT PRIMARY KEY, etag TEXT NOT NULL, fileid TEXT, hash TEXT NOT NULL, size INTEGER NOT NULL, mtime INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS sync_dir_etag(path TEXT PRIMARY KEY, etag TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS sync_base_text(path TEXT PRIMARY KEY, text TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS sync_meta(key TEXT PRIMARY KEY, value TEXT NOT NULL);
";

fn row(r: &rusqlite::Row<'_>) -> rusqlite::Result<BaseRow> {
    Ok(BaseRow {
        path: r.get(0)?,
        etag: r.get(1)?,
        fileid: r.get(2)?,
        hash: r.get(3)?,
        size: r.get::<_, i64>(4)? as u64,
        mtime: r.get(5)?,
    })
}

impl State {
    pub fn open(path: &Path) -> Result<Self> {
        let conn = Connection::open(path)?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        // Core's index writes to the same file; wait for it instead of failing.
        conn.busy_timeout(Duration::from_secs(10))?;
        conn.execute_batch(SCHEMA)?;
        Ok(Self { conn: Mutex::new(conn) })
    }

    /// Ties the base rows to one remote folder of one account. When `owner` differs from the stored
    /// one, every base row is forgotten, so the next run treats both sides as new: it uploads,
    /// downloads or keeps conflict copies, and can never delete anything. Returns whether it reset.
    pub fn bind(&self, owner: &str) -> Result<bool> {
        if self.meta("owner")?.as_deref() == Some(owner) {
            return Ok(false);
        }
        let mut db = self.db();
        let tx = db.transaction()?;
        for table in ["sync_base", "sync_dir_etag", "sync_base_text", "sync_meta"] {
            tx.execute(&format!("DELETE FROM {table}"), [])?;
        }
        tx.execute("INSERT INTO sync_meta(key, value) VALUES ('owner', ?1)", [owner])?;
        tx.commit()?;
        Ok(true)
    }

    fn db(&self) -> MutexGuard<'_, Connection> {
        // A panic while holding the lock cannot leave SQLite inconsistent, so a poisoned lock is usable.
        self.conn.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn bases(&self) -> Result<HashMap<String, BaseRow>> {
        let db = self.db();
        let mut stmt = db.prepare("SELECT path, etag, fileid, hash, size, mtime FROM sync_base")?;
        let rows = stmt.query_map([], row)?.collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows.into_iter().map(|r| (r.path.clone(), r)).collect())
    }

    pub fn base(&self, path: &str) -> Result<Option<BaseRow>> {
        let db = self.db();
        let r = db
            .query_row("SELECT path, etag, fileid, hash, size, mtime FROM sync_base WHERE path = ?1", [path], row)
            .optional()?;
        Ok(r)
    }

    /// Records an agreed state and, for notes, the text later merges use as their base.
    pub fn put_base(&self, b: &BaseRow, text: Option<&str>) -> Result<()> {
        let mut db = self.db();
        let tx = db.transaction()?;
        tx.execute(
            "INSERT OR REPLACE INTO sync_base(path, etag, fileid, hash, size, mtime) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![b.path, b.etag, b.fileid, b.hash, b.size as i64, b.mtime],
        )?;
        match text {
            Some(t) => {
                tx.execute("INSERT OR REPLACE INTO sync_base_text(path, text) VALUES (?1, ?2)", params![b.path, t])?
            }
            None => tx.execute("DELETE FROM sync_base_text WHERE path = ?1", [&b.path])?,
        };
        tx.commit()?;
        Ok(())
    }

    pub fn remove_base(&self, path: &str) -> Result<()> {
        let mut db = self.db();
        let tx = db.transaction()?;
        tx.execute("DELETE FROM sync_base WHERE path = ?1", [path])?;
        tx.execute("DELETE FROM sync_base_text WHERE path = ?1", [path])?;
        tx.commit()?;
        Ok(())
    }

    /// Moves a base row (and its text) to a new path, replacing its ETag when the move changed it.
    pub fn rename_base(&self, from: &str, to: &str, etag: Option<&str>) -> Result<()> {
        let mut db = self.db();
        let tx = db.transaction()?;
        tx.execute("DELETE FROM sync_base WHERE path = ?1", [to])?;
        tx.execute("DELETE FROM sync_base_text WHERE path = ?1", [to])?;
        tx.execute(
            "UPDATE sync_base SET path = ?2, etag = coalesce(?3, etag) WHERE path = ?1",
            params![from, to, etag],
        )?;
        tx.execute("UPDATE sync_base_text SET path = ?2 WHERE path = ?1", params![from, to])?;
        tx.commit()?;
        Ok(())
    }

    pub fn base_text(&self, path: &str) -> Result<Option<String>> {
        let db = self.db();
        Ok(db.query_row("SELECT text FROM sync_base_text WHERE path = ?1", [path], |r| r.get(0)).optional()?)
    }

    pub fn dir_etags(&self) -> Result<HashMap<String, String>> {
        let db = self.db();
        let mut stmt = db.prepare("SELECT path, etag FROM sync_dir_etag")?;
        let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?;
        Ok(rows)
    }

    pub fn replace_dir_etags(&self, dirs: &HashMap<String, String>) -> Result<()> {
        let mut db = self.db();
        let tx = db.transaction()?;
        tx.execute("DELETE FROM sync_dir_etag", [])?;
        for (p, e) in dirs {
            tx.execute("INSERT INTO sync_dir_etag(path, etag) VALUES (?1, ?2)", params![p, e])?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn meta(&self, key: &str) -> Result<Option<String>> {
        let db = self.db();
        Ok(db.query_row("SELECT value FROM sync_meta WHERE key = ?1", [key], |r| r.get(0)).optional()?)
    }

    pub fn set_meta(&self, key: &str, value: &str) -> Result<()> {
        self.db().execute("INSERT OR REPLACE INTO sync_meta(key, value) VALUES (?1, ?2)", params![key, value])?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base_round_trip_and_rename() {
        let d = tempfile::tempdir().unwrap();
        let s = State::open(&d.path().join("index.db")).unwrap();
        let b = BaseRow {
            path: "a.md".into(),
            etag: "e".into(),
            fileid: Some("1".into()),
            hash: "h".into(),
            size: 3,
            mtime: 9,
        };
        s.put_base(&b, Some("abc")).unwrap();
        assert_eq!(s.base("a.md").unwrap(), Some(b.clone()));
        s.rename_base("a.md", "b.md", Some("e2")).unwrap();
        assert_eq!(s.base("a.md").unwrap(), None);
        assert_eq!(s.base("b.md").unwrap().unwrap().etag, "e2");
        assert_eq!(s.base_text("b.md").unwrap().as_deref(), Some("abc"));
        s.remove_base("b.md").unwrap();
        assert!(s.bases().unwrap().is_empty());
        assert_eq!(s.base_text("b.md").unwrap(), None);
    }

    #[test]
    fn bind_forgets_bases_of_another_remote() {
        let d = tempfile::tempdir().unwrap();
        let s = State::open(&d.path().join("index.db")).unwrap();
        assert!(s.bind("a|alice|/x").unwrap());
        let b = BaseRow { path: "a.md".into(), etag: "e".into(), fileid: None, hash: "h".into(), size: 1, mtime: 1 };
        s.put_base(&b, Some("t")).unwrap();
        assert!(!s.bind("a|alice|/x").unwrap());
        assert_eq!(s.bases().unwrap().len(), 1);
        // Another account or folder: no base survives, so nothing can be read as a deletion.
        assert!(s.bind("b|bob|/x").unwrap());
        assert!(s.bases().unwrap().is_empty());
        assert_eq!(s.base_text("a.md").unwrap(), None);
    }
}
