//! Filesystem primitives shared by documents, the index and sync.

use std::fs;
use std::io::Write;
use std::path::{Component, Path, PathBuf};

use crate::error::{Error, IoContext, Result};

pub fn hash(bytes: &[u8]) -> String {
    blake3::hash(bytes).to_hex().to_string()
}

/// Writes through a temp file in the same folder so readers never see a partial file.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> Result<()> {
    let dir = path.parent().ok_or_else(|| Error::Invalid(path.display().to_string()))?;
    fs::create_dir_all(dir).at(dir)?;
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let tmp = dir.join(format!(".{name}.{}.tmp", uuid::Uuid::new_v4().simple()));
    let result = (|| {
        let mut f = fs::File::create(&tmp).at(&tmp)?;
        f.write_all(bytes).at(&tmp)?;
        f.sync_all().at(&tmp)?;
        fs::rename(&tmp, path).at(path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result
}

/// Joins a directory-relative path, rejecting anything that escapes the root.
pub fn resolve(root: &Path, rel: &str) -> Result<PathBuf> {
    let rel_path = Path::new(rel);
    for c in rel_path.components() {
        match c {
            Component::Normal(_) | Component::CurDir => {}
            _ => return Err(Error::Invalid(format!("path escapes directory: {rel}"))),
        }
    }
    Ok(root.join(rel_path))
}

/// Directory-relative path with `/` separators.
pub fn relative(root: &Path, abs: &Path) -> Option<String> {
    let rel = abs.strip_prefix(root).ok()?;
    let parts: Vec<_> = rel.components().map(|c| c.as_os_str().to_string_lossy().into_owned()).collect();
    if parts.is_empty() { None } else { Some(parts.join("/")) }
}

/// A free name for `<stem><suffix>.<ext>` in `folder`, appending " 1", " 2", … when taken.
pub fn free_name(root: &Path, folder: &str, stem: &str, ext: &str) -> String {
    let join = |name: String| {
        if folder.is_empty() { name } else { format!("{folder}/{name}") }
    };
    let dot = if ext.is_empty() { String::new() } else { format!(".{ext}") };
    let mut candidate = join(format!("{stem}{dot}"));
    let mut n = 1;
    while root.join(&candidate).exists() {
        candidate = join(format!("{stem} {n}{dot}"));
        n += 1;
    }
    candidate
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn atomic_write_replaces() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("a/b.md");
        write_atomic(&p, b"one").unwrap();
        write_atomic(&p, b"two").unwrap();
        assert_eq!(fs::read(&p).unwrap(), b"two");
        assert_eq!(fs::read_dir(p.parent().unwrap()).unwrap().count(), 1);
    }

    #[test]
    fn resolve_rejects_escape() {
        let root = Path::new("/r");
        assert!(resolve(root, "../x").is_err());
        assert!(resolve(root, "/etc").is_err());
        assert_eq!(resolve(root, "a/b.md").unwrap(), PathBuf::from("/r/a/b.md"));
    }

    #[test]
    fn free_names() {
        let d = tempfile::tempdir().unwrap();
        assert_eq!(free_name(d.path(), "", "Untitled", "md"), "Untitled.md");
        fs::write(d.path().join("Untitled.md"), "").unwrap();
        assert_eq!(free_name(d.path(), "", "Untitled", "md"), "Untitled 1.md");
    }
}
