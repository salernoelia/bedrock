//! SQLite index of one directory. Rebuildable from the files at any time.

use std::path::Path;

use rusqlite::{Connection, params};

use crate::error::Result;
use crate::extract::Meta;
use crate::links::target_key;

/// Bumped when the tables change. The index is a cache, so an old one is dropped and rebuilt.
const VERSION: i64 = 2;
const DROP: &str = "DROP TABLE IF EXISTS heading; DROP TABLE IF EXISTS link; DROP TABLE IF EXISTS tag; DROP TABLE IF EXISTS prop; DROP TABLE IF EXISTS alias; DROP TABLE IF EXISTS file;";

const SCHEMA: &str = "
PRAGMA journal_mode = WAL;
PRAGMA synchronous = NORMAL;
PRAGMA foreign_keys = ON;
CREATE TABLE IF NOT EXISTS file (path TEXT PRIMARY KEY, kind INTEGER NOT NULL, size INTEGER NOT NULL, mtime INTEGER NOT NULL, created INTEGER NOT NULL, hash TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS heading (file TEXT NOT NULL REFERENCES file(path) ON DELETE CASCADE, level INTEGER, text TEXT, line INTEGER);
CREATE TABLE IF NOT EXISTS link (file TEXT NOT NULL REFERENCES file(path) ON DELETE CASCADE, target TEXT, key TEXT, fragment TEXT, embed INTEGER, line INTEGER);
CREATE TABLE IF NOT EXISTS tag (file TEXT NOT NULL REFERENCES file(path) ON DELETE CASCADE, name TEXT, lname TEXT);
CREATE TABLE IF NOT EXISTS prop (file TEXT NOT NULL REFERENCES file(path) ON DELETE CASCADE, key TEXT, value TEXT);
CREATE TABLE IF NOT EXISTS alias (file TEXT NOT NULL REFERENCES file(path) ON DELETE CASCADE, name TEXT);
CREATE INDEX IF NOT EXISTS link_key ON link(key);
CREATE INDEX IF NOT EXISTS link_file ON link(file);
CREATE INDEX IF NOT EXISTS tag_lname ON tag(lname);
CREATE INDEX IF NOT EXISTS tag_file ON tag(file);
CREATE INDEX IF NOT EXISTS heading_file ON heading(file);
CREATE INDEX IF NOT EXISTS prop_file ON prop(file);
CREATE INDEX IF NOT EXISTS alias_file ON alias(file);
";

pub struct Index {
    conn: Connection,
}

pub struct Row {
    pub path: String,
    pub kind: u8,
    pub size: i64,
    pub mtime: i64,
    pub created: i64,
    pub hash: String,
}

/// What the index stores per file. `meta` is absent for non-notes.
pub struct Indexed {
    pub row: Row,
    pub meta: Option<Meta>,
}

impl Index {
    pub fn open(path: &Path) -> Result<Self> {
        let conn = Connection::open(path)?;
        let version: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
        if version != VERSION {
            conn.execute_batch(DROP)?;
            conn.execute_batch(&format!("PRAGMA user_version = {VERSION};"))?;
        }
        conn.execute_batch(SCHEMA)?;
        Ok(Self { conn })
    }

    pub fn open_in_memory() -> Result<Self> {
        let conn = Connection::open_in_memory()?;
        conn.execute_batch(SCHEMA)?;
        Ok(Self { conn })
    }

    pub fn files(&self) -> Result<Vec<Row>> {
        let mut st = self.conn.prepare("SELECT path, kind, size, mtime, created, hash FROM file")?;
        let rows = st.query_map([], |r| {
            Ok(Row {
                path: r.get(0)?,
                kind: r.get(1)?,
                size: r.get(2)?,
                mtime: r.get(3)?,
                created: r.get(4)?,
                hash: r.get(5)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Writes many files in one transaction.
    pub fn put(&mut self, items: &[Indexed]) -> Result<()> {
        let tx = self.conn.transaction()?;
        for Indexed { row, meta } in items {
            tx.execute("DELETE FROM file WHERE path = ?1", [&row.path])?;
            tx.execute(
                "INSERT INTO file (path, kind, size, mtime, created, hash) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![row.path, row.kind, row.size, row.mtime, row.created, row.hash],
            )?;
            let Some(m) = meta else { continue };
            for h in &m.headings {
                tx.execute("INSERT INTO heading VALUES (?1, ?2, ?3, ?4)", params![row.path, h.level, h.text, h.line])?;
            }
            for l in &m.links {
                tx.execute(
                    "INSERT INTO link VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                    params![row.path, l.target, target_key(&l.target), l.fragment, l.embed, l.line],
                )?;
            }
            for t in &m.tags {
                tx.execute("INSERT INTO tag VALUES (?1, ?2, ?3)", params![row.path, t, t.to_lowercase()])?;
            }
            for p in &m.props {
                tx.execute("INSERT INTO prop VALUES (?1, ?2, ?3)", params![row.path, p.key, p.value.to_string()])?;
            }
            for a in &m.aliases {
                tx.execute("INSERT INTO alias VALUES (?1, ?2)", params![row.path, a])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    pub fn remove(&mut self, paths: &[String]) -> Result<()> {
        let tx = self.conn.transaction()?;
        for p in paths {
            tx.execute("DELETE FROM file WHERE path = ?1", [p])?;
        }
        tx.commit()?;
        Ok(())
    }

    /// `(source, written target, line)` for links whose target key is one of `keys`.
    pub fn links_by_key(&self, keys: &[String]) -> Result<Vec<(String, String, u32)>> {
        let mut st = self.conn.prepare_cached("SELECT file, target, line FROM link WHERE key = ?1")?;
        let mut out = Vec::new();
        for k in keys {
            let rows = st.query_map([k], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
            for row in rows {
                out.push(row?);
            }
        }
        Ok(out)
    }

    /// Tag spellings with note counts, grouped case-insensitively.
    pub fn tags(&self) -> Result<Vec<(String, u32)>> {
        let mut st =
            self.conn.prepare("SELECT MIN(name), COUNT(DISTINCT file) FROM tag GROUP BY lname ORDER BY lname")?;
        let rows = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Files tagged `tag` or a nested tag below it.
    pub fn files_with_tag(&self, tag: &str) -> Result<Vec<String>> {
        let l = tag.trim_start_matches('#').to_lowercase();
        let mut st =
            self.conn.prepare("SELECT DISTINCT file FROM tag WHERE lname = ?1 OR lname LIKE ?2 ESCAPE '\\'")?;
        let like = format!("{}/%", l.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_"));
        let rows = st.query_map(params![l, like], |r| r.get(0))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn aliases(&self) -> Result<Vec<(String, String)>> {
        let mut st = self.conn.prepare("SELECT file, name FROM alias")?;
        let rows = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Property keys in use with the type-inferring sample value, for property autocomplete.
    pub fn prop_keys(&self) -> Result<Vec<String>> {
        let mut st = self.conn.prepare("SELECT DISTINCT key FROM prop ORDER BY key")?;
        let rows = st.query_map([], |r| r.get(0))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }
}
