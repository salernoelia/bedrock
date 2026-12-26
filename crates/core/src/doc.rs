//! Open documents: the buffer the editor edits, saved atomically, merged with external changes.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use crate::error::{Error, IoContext, Result};
use crate::fsutil;
use crate::merge::merge3;

/// How the file spelled what the editor normalizes away, restored on save.
#[derive(Debug, Clone, Copy, Default)]
struct Form {
    bom: bool,
    crlf: bool,
}

impl Form {
    fn detect(raw: &str) -> Self {
        Self { bom: raw.starts_with('\u{feff}'), crlf: raw.contains("\r\n") }
    }

    fn normalize(raw: &str) -> String {
        raw.trim_start_matches('\u{feff}').replace("\r\n", "\n")
    }

    fn encode(&self, text: &str) -> String {
        let body = if self.crlf { text.replace('\n', "\r\n") } else { text.to_owned() };
        if self.bom { format!("\u{feff}{body}") } else { body }
    }
}

struct Doc {
    text: String,
    saved: String,
    saved_hash: String,
    form: Form,
    version: u64,
    refs: u32,
}

/// The outcome of an external change to an open document.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum External {
    /// Our own write or identical content.
    None,
    /// The buffer now holds this text; the editor applies it as a diff.
    Reload(String),
    /// The buffer could not be merged; it was saved as `conflict` and replaced by the disk text.
    Conflict { text: String, conflict: PathBuf },
}

#[derive(Default)]
pub struct Docs {
    open: Mutex<HashMap<PathBuf, Doc>>,
}

fn read(path: &Path) -> Result<(String, String)> {
    let bytes = std::fs::read(path).at(path)?;
    let hash = fsutil::hash(&bytes);
    let raw = String::from_utf8(bytes).map_err(|_| Error::Invalid(format!("not UTF-8: {}", path.display())))?;
    Ok((raw, hash))
}

impl Docs {
    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<PathBuf, Doc>> {
        self.open.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Opens (or re-references) a document and returns its text. A missing file opens empty.
    pub fn open(&self, path: &Path) -> Result<String> {
        let mut open = self.lock();
        if let Some(d) = open.get_mut(path) {
            d.refs += 1;
            return Ok(d.text.clone());
        }
        let (raw, hash) = match read(path) {
            Ok(r) => r,
            Err(Error::Io { source, .. }) if source.kind() == std::io::ErrorKind::NotFound => {
                (String::new(), String::new())
            }
            Err(e) => return Err(e),
        };
        let text = Form::normalize(&raw);
        open.insert(
            path.to_owned(),
            Doc {
                text: text.clone(),
                saved: text.clone(),
                saved_hash: hash,
                form: Form::detect(&raw),
                version: 0,
                refs: 1,
            },
        );
        Ok(text)
    }

    /// Replaces the buffer. Returns the new version, used to debounce saves.
    pub fn update(&self, path: &Path, text: String) -> Result<u64> {
        let mut open = self.lock();
        let d = open.get_mut(path).ok_or_else(|| Error::NotFound(path.display().to_string()))?;
        if d.text != text {
            d.text = text;
            d.version += 1;
        }
        Ok(d.version)
    }

    pub fn version(&self, path: &Path) -> Option<u64> {
        self.lock().get(path).map(|d| d.version)
    }

    pub fn text(&self, path: &Path) -> Option<String> {
        self.lock().get(path).map(|d| d.text.clone())
    }

    pub fn is_open(&self, path: &Path) -> bool {
        self.lock().contains_key(path)
    }

    pub fn is_dirty(&self, path: &Path) -> bool {
        self.lock().get(path).is_some_and(|d| d.text != d.saved)
    }

    pub fn paths(&self) -> Vec<PathBuf> {
        self.lock().keys().cloned().collect()
    }

    /// Writes the buffer if it differs from disk. Returns true when it wrote.
    pub fn save(&self, path: &Path) -> Result<bool> {
        let (bytes, text) = {
            let open = self.lock();
            let Some(d) = open.get(path) else { return Ok(false) };
            if d.text == d.saved {
                return Ok(false);
            }
            (d.form.encode(&d.text).into_bytes(), d.text.clone())
        };
        fsutil::write_atomic(path, &bytes)?;
        let mut open = self.lock();
        if let Some(d) = open.get_mut(path) {
            d.saved = text;
            d.saved_hash = fsutil::hash(&bytes);
        }
        Ok(true)
    }

    pub fn save_all(&self) -> Vec<(PathBuf, Error)> {
        self.paths().into_iter().filter_map(|p| self.save(&p).err().map(|e| (p, e))).collect()
    }

    /// Saves and drops one reference.
    pub fn close(&self, path: &Path) -> Result<()> {
        self.save(path)?;
        let mut open = self.lock();
        if let Some(d) = open.get_mut(path) {
            d.refs = d.refs.saturating_sub(1);
            if d.refs == 0 {
                open.remove(path);
            }
        }
        Ok(())
    }

    /// Forgets a deleted file, or every document in a deleted folder, without writing it back.
    pub fn discard(&self, path: &Path) {
        self.lock().retain(|p, _| !p.starts_with(path));
    }

    /// Sets the buffer from Rust (link rewrites) and saves it.
    pub fn set_text(&self, path: &Path, text: String) -> Result<()> {
        self.update(path, text)?;
        self.save(path).map(|_| ())
    }

    /// Moves an open document to a new path after a rename.
    pub fn rename(&self, from: &Path, to: &Path) {
        let mut open = self.lock();
        if let Some(d) = open.remove(from) {
            open.insert(to.to_owned(), d);
        }
    }

    /// Handles a change on disk to an open document.
    pub fn external_change(&self, path: &Path, device: &str) -> Result<External> {
        let (raw, hash) = match read(path) {
            Ok(r) => r,
            // Deleted or unreadable: keep the buffer; the user still has it.
            Err(_) => return Ok(External::None),
        };
        let mut open = self.lock();
        let Some(d) = open.get_mut(path) else { return Ok(External::None) };
        if hash == d.saved_hash {
            return Ok(External::None);
        }
        let disk = Form::normalize(&raw);
        d.form = Form::detect(&raw);
        d.saved_hash = hash;
        let base = std::mem::replace(&mut d.saved, disk.clone());
        if d.text == base || d.text == disk {
            d.text = disk.clone();
            d.version += 1;
            return Ok(External::Reload(disk));
        }
        match merge3(&base, &d.text, &disk) {
            Some(merged) => {
                d.text = merged.clone();
                d.version += 1;
                Ok(External::Reload(merged))
            }
            None => {
                let ours = std::mem::replace(&mut d.text, disk.clone());
                d.version += 1;
                let conflict = conflict_path(path, device, chrono::Local::now().naive_local());
                fsutil::write_atomic(&conflict, d.form.encode(&ours).as_bytes())?;
                Ok(External::Conflict { text: disk, conflict })
            }
        }
    }
}

/// `<name> (conflict <device> <YYYY-MM-DD HHmm>).<ext>`, shared with sync.
pub fn conflict_name(name: &str, device: &str, at: chrono::NaiveDateTime) -> String {
    let (stem, ext) = match name.rfind('.') {
        Some(i) if i > 0 => (&name[..i], &name[i..]),
        _ => (name, ""),
    };
    format!("{stem} (conflict {device} {}){ext}", at.format("%Y-%m-%d %H%M"))
}

fn conflict_path(path: &Path, device: &str, at: chrono::NaiveDateTime) -> PathBuf {
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    path.with_file_name(conflict_name(&name, device, at))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn preserves_bom_and_crlf() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("n.md");
        fs::write(&p, "\u{feff}a\r\nb\r\n").unwrap();
        let docs = Docs::default();
        assert_eq!(docs.open(&p).unwrap(), "a\nb\n");
        docs.update(&p, "a\nb\nc\n".into()).unwrap();
        assert!(docs.save(&p).unwrap());
        assert_eq!(fs::read_to_string(&p).unwrap(), "\u{feff}a\r\nb\r\nc\r\n");
        assert!(!docs.save(&p).unwrap());
    }

    #[test]
    fn own_write_is_ignored_clean_buffer_reloads() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("n.md");
        fs::write(&p, "one\n").unwrap();
        let docs = Docs::default();
        docs.open(&p).unwrap();
        docs.update(&p, "two\n".into()).unwrap();
        docs.save(&p).unwrap();
        assert_eq!(docs.external_change(&p, "dev").unwrap(), External::None);
        fs::write(&p, "three\n").unwrap();
        assert_eq!(docs.external_change(&p, "dev").unwrap(), External::Reload("three\n".into()));
    }

    #[test]
    fn dirty_buffer_merges_or_conflicts() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("n.md");
        fs::write(&p, "a\nb\nc\nd\ne\n").unwrap();
        let docs = Docs::default();
        docs.open(&p).unwrap();
        docs.update(&p, "A\nb\nc\nd\ne\n".into()).unwrap();
        fs::write(&p, "a\nb\nc\nd\nE\n").unwrap();
        assert_eq!(docs.external_change(&p, "dev").unwrap(), External::Reload("A\nb\nc\nd\nE\n".into()));

        docs.update(&p, "X\nb\nc\nd\nE\n".into()).unwrap();
        fs::write(&p, "Y\nb\nc\nd\nE\n").unwrap();
        match docs.external_change(&p, "dev").unwrap() {
            External::Conflict { text, conflict } => {
                assert_eq!(text, "Y\nb\nc\nd\nE\n");
                assert_eq!(fs::read_to_string(conflict).unwrap(), "X\nb\nc\nd\nE\n");
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn discarded_documents_are_never_written_back() {
        let d = tempfile::tempdir().unwrap();
        let docs = Docs::default();
        let paths = ["gone/a.md", "gone/sub/b.md", "gone too.md"].map(|p| d.path().join(p));
        fs::create_dir_all(d.path().join("gone/sub")).unwrap();
        for p in &paths {
            fs::write(p, "old\n").unwrap();
            docs.open(p).unwrap();
            docs.update(p, "typed\n".into()).unwrap();
        }
        fs::remove_dir_all(d.path().join("gone")).unwrap();
        docs.discard(&d.path().join("gone"));
        for p in &paths {
            docs.close(p).unwrap();
        }
        assert!(!paths[0].exists() && !paths[1].exists());
        assert_eq!(fs::read_to_string(&paths[2]).unwrap(), "typed\n");
    }

    #[test]
    fn conflict_names() {
        let at = chrono::NaiveDate::from_ymd_opt(2026, 1, 2).unwrap().and_hms_opt(3, 4, 0).unwrap();
        assert_eq!(conflict_name("a.b.md", "mac", at), "a.b (conflict mac 2026-01-02 0304).md");
        assert_eq!(conflict_name("README", "mac", at), "README (conflict mac 2026-01-02 0304)");
    }
}
