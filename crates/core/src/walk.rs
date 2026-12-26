//! Directory walk and ignore rules: the one definition of which files belong to a directory.

use std::fs;
use std::path::Path;
use std::time::UNIX_EPOCH;

use globset::{Glob, GlobSet, GlobSetBuilder};

use crate::error::{Error, IoContext, Result};
use crate::fsutil;

pub struct Ignore {
    globs: GlobSet,
}

impl Ignore {
    pub fn new(globs: &[String]) -> Result<Self> {
        let mut b = GlobSetBuilder::new();
        for g in globs {
            b.add(Glob::new(g).map_err(|e| Error::Invalid(format!("glob {g}: {e}")))?);
        }
        Ok(Self { globs: b.build().map_err(|e| Error::Invalid(e.to_string()))? })
    }

    /// Dot entries anywhere in the path, and anything matching a glob.
    pub fn is_ignored(&self, rel: &str) -> bool {
        rel.split('/').any(|seg| seg.starts_with('.')) || self.globs.is_match(rel)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub path: String,
    pub size: u64,
    /// Milliseconds since the Unix epoch.
    pub mtime: i64,
}

pub fn mtime_ms(meta: &fs::Metadata) -> i64 {
    meta.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map(|d| d.as_millis() as i64).unwrap_or(0)
}

pub fn created_ms(meta: &fs::Metadata) -> Option<i64> {
    meta.created().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map(|d| d.as_millis() as i64)
}

/// All files under `root` that are not ignored, sorted by path. Folders are implied by paths.
pub fn walk(root: &Path, ignore: &Ignore) -> Result<Vec<Entry>> {
    let mut out = Vec::new();
    let mut folders = Vec::new();
    walk_into(root, root, ignore, &mut out, &mut folders)?;
    out.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(out)
}

/// All non-ignored folders under `root`, sorted.
pub fn folders(root: &Path, ignore: &Ignore) -> Result<Vec<String>> {
    let mut out = Vec::new();
    let mut folders = Vec::new();
    walk_into(root, root, ignore, &mut out, &mut folders)?;
    folders.sort();
    Ok(folders)
}

fn walk_into(root: &Path, dir: &Path, ignore: &Ignore, out: &mut Vec<Entry>, folders: &mut Vec<String>) -> Result<()> {
    for item in fs::read_dir(dir).at(dir)? {
        let item = item.at(dir)?;
        let path = item.path();
        let Some(rel) = fsutil::relative(root, &path) else {
            continue;
        };
        if ignore.is_ignored(&rel) {
            continue;
        }
        let meta = item.metadata().at(&path)?;
        if meta.is_dir() {
            folders.push(rel);
            walk_into(root, &path, ignore, out, folders)?;
        } else if meta.is_file() {
            out.push(Entry { path: rel, size: meta.len(), mtime: mtime_ms(&meta) });
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn walks_and_ignores() {
        let d = tempfile::tempdir().unwrap();
        for p in ["a.md", "f/b.md", ".obsidian/x.json", "f/.hidden", "node/c.md"] {
            let full = d.path().join(p);
            fs::create_dir_all(full.parent().unwrap()).unwrap();
            fs::write(full, "x").unwrap();
        }
        let ig = Ignore::new(&["node/**".into()]).unwrap();
        let paths: Vec<_> = walk(d.path(), &ig).unwrap().into_iter().map(|e| e.path).collect();
        assert_eq!(paths, ["a.md", "f/b.md"]);
        assert_eq!(folders(d.path(), &ig).unwrap(), ["f", "node"]);
    }
}
