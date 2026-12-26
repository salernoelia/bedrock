//! One open directory: file tree, index, link graph and file operations.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, RwLock};

use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use specta::Type;

use crate::config::{DirSettings, Sort, SortKey};
use crate::doc::Docs;
use crate::error::{Error, IoContext, Result};
use crate::extract::{self, Meta};
use crate::index::{Index, Indexed, Row};
use crate::links::{self, Resolver};
use crate::search::{self, Query, Results, Texts};
use crate::walk::{self, Ignore};
use crate::{excalidraw, fsutil};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Note,
    Drawing,
    Image,
    Other,
}

impl Kind {
    fn code(self) -> u8 {
        self as u8
    }

    fn from_code(c: u8) -> Self {
        match c {
            0 => Kind::Note,
            1 => Kind::Drawing,
            2 => Kind::Image,
            _ => Kind::Other,
        }
    }

    /// From the name alone; plugin drawings without `.excalidraw.` in the name are found when parsed.
    pub fn of(path: &str) -> Self {
        let lower = path.to_lowercase();
        let ext = lower.rsplit_once('.').map_or("", |(_, e)| e);
        match ext {
            "md" if lower.contains(".excalidraw.") => Kind::Drawing,
            "md" => Kind::Note,
            "excalidraw" => Kind::Drawing,
            "png" | "jpg" | "jpeg" | "gif" | "webp" | "svg" | "bmp" | "avif" => Kind::Image,
            _ => Kind::Other,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
pub struct FileInfo {
    pub path: String,
    pub kind: Kind,
    pub size: i64,
    /// Milliseconds since the Unix epoch.
    pub mtime: i64,
    /// Creation time in milliseconds; the modification time where the filesystem has none.
    pub created: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
pub struct Backlink {
    pub source: String,
    pub line: u32,
    pub context: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
pub struct TagCount {
    pub name: String,
    pub count: u32,
}

/// Open documents whose text changed in Rust, so their editors reload.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, Type)]
pub struct Changes {
    /// Directory paths whose content or existence changed.
    pub paths: Vec<String>,
    /// `(old, new)` directory paths of moved files.
    pub moved: Vec<(String, String)>,
    /// Absolute paths of open documents with their new text.
    pub reloads: Vec<(String, String)>,
}

#[derive(Default)]
struct State {
    files: BTreeMap<String, FileInfo>,
    folders: BTreeSet<String>,
    resolver: Resolver,
    aliases: HashMap<String, Vec<String>>,
    hashes: HashMap<String, String>,
}

pub struct Vault {
    root: PathBuf,
    settings: DirSettings,
    ignore: Ignore,
    index: Mutex<Index>,
    state: RwLock<State>,
    texts: Texts,
}

fn info(path: &str, kind: Kind, size: i64, mtime: i64, created: i64) -> FileInfo {
    FileInfo { path: path.to_owned(), kind, size, mtime, created }
}

impl Vault {
    /// Loads the cached index and walks the directory. Call [`Vault::reconcile`] afterwards.
    pub fn open(root: &Path, settings: DirSettings, db: &Path) -> Result<Self> {
        let index = if let Some(dir) = db.parent() {
            std::fs::create_dir_all(dir).at(dir)?;
            Index::open(db)?
        } else {
            Index::open_in_memory()?
        };
        let ignore = Ignore::new(&settings.ignore)?;
        let vault = Self {
            root: root.to_owned(),
            settings,
            ignore,
            index: Mutex::new(index),
            state: RwLock::new(State::default()),
            texts: Texts::default(),
        };
        vault.load_cache()?;
        Ok(vault)
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn settings(&self) -> &DirSettings {
        &self.settings
    }

    /// The day a note stands for when it is a daily note: in the daily folder, named in the daily format.
    pub fn daily_date(&self, rel: &str) -> Option<chrono::NaiveDate> {
        let folder = self.settings.daily_folder.trim_matches('/');
        let name = match rel.rsplit_once('/') {
            Some((dir, name)) if dir == folder => name,
            None if folder.is_empty() => rel,
            _ => return None,
        };
        crate::template::parse_date(name.strip_suffix(".md")?, &self.settings.daily_format)
    }

    fn index(&self) -> std::sync::MutexGuard<'_, Index> {
        self.index.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn read_state(&self) -> std::sync::RwLockReadGuard<'_, State> {
        self.state.read().unwrap_or_else(|e| e.into_inner())
    }

    fn write_state(&self) -> std::sync::RwLockWriteGuard<'_, State> {
        self.state.write().unwrap_or_else(|e| e.into_inner())
    }

    fn load_cache(&self) -> Result<()> {
        let rows = self.index().files()?;
        let aliases = self.index().aliases()?;
        let mut st = self.write_state();
        for Row { path, kind, size, mtime, created, hash } in rows {
            st.resolver.add(&path);
            st.hashes.insert(path.clone(), hash);
            st.files.insert(path.clone(), info(&path, Kind::from_code(kind), size, mtime, created));
        }
        for (file, name) in aliases {
            st.aliases.entry(file).or_default().push(name);
        }
        Ok(())
    }

    /// Brings the index in line with the directory: parses new and changed files in parallel.
    /// Returns the paths that changed.
    pub fn reconcile(&self) -> Result<Vec<String>> {
        let entries = walk::walk(&self.root, &self.ignore)?;
        let folders = walk::folders(&self.root, &self.ignore)?;
        let (stale, removed) = {
            let st = self.read_state();
            let present: BTreeSet<&str> = entries.iter().map(|e| e.path.as_str()).collect();
            let stale: Vec<_> = entries
                .iter()
                .filter(|e| st.files.get(&e.path).is_none_or(|f| f.size as u64 != e.size || f.mtime != e.mtime))
                .cloned()
                .collect();
            let removed: Vec<String> = st.files.keys().filter(|p| !present.contains(p.as_str())).cloned().collect();
            (stale, removed)
        };
        let parsed: Vec<Indexed> = stale.par_iter().filter_map(|e| self.parse(&e.path).ok()).collect();
        self.index().remove(&removed)?;
        self.index().put(&parsed)?;
        let mut st = self.write_state();
        st.folders = folders.into_iter().collect();
        for p in &removed {
            Self::forget_in(&mut st, p);
        }
        let mut changed = removed;
        for item in &parsed {
            Self::remember_in(&mut st, item);
            changed.push(item.row.path.clone());
        }
        Ok(changed)
    }

    fn parse(&self, rel: &str) -> Result<Indexed> {
        let abs = fsutil::resolve(&self.root, rel)?;
        let meta_fs = std::fs::metadata(&abs).at(&abs)?;
        let mut kind = Kind::of(rel);
        let size = meta_fs.len();
        let mtime = walk::mtime_ms(&meta_fs);
        let mut hash = String::new();
        let mut meta = None;
        // Large non-notes are not hashed here; sync hashes what it needs.
        if matches!(kind, Kind::Note | Kind::Drawing) {
            let bytes = std::fs::read(&abs).at(&abs)?;
            hash = fsutil::hash(&bytes);
            let text = String::from_utf8_lossy(&bytes);
            if rel.ends_with(".md") {
                if excalidraw::is_plugin_file(rel, &text) {
                    kind = Kind::Drawing;
                    meta = Some(extract::extract(&excalidraw::index_text(&text)));
                } else {
                    kind = Kind::Note;
                    meta = Some(extract::extract(&text));
                }
            }
        }
        let created = walk::created_ms(&meta_fs).unwrap_or(mtime);
        Ok(Indexed {
            row: Row { path: rel.to_owned(), kind: kind.code(), size: size as i64, mtime, created, hash },
            meta,
        })
    }

    fn remember_in(st: &mut State, item: &Indexed) {
        let r = &item.row;
        st.resolver.add(&r.path);
        st.hashes.insert(r.path.clone(), r.hash.clone());
        st.files.insert(r.path.clone(), info(&r.path, Kind::from_code(r.kind), r.size, r.mtime, r.created));
        match item.meta.as_ref().map(|m| m.aliases.clone()).filter(|a| !a.is_empty()) {
            Some(a) => st.aliases.insert(r.path.clone(), a),
            None => st.aliases.remove(&r.path),
        };
        let mut parent = r.path.as_str();
        while let Some(i) = parent.rfind('/') {
            parent = &parent[..i];
            st.folders.insert(parent.to_owned());
        }
    }

    fn forget_in(st: &mut State, path: &str) {
        st.files.remove(path);
        st.resolver.remove(path);
        st.aliases.remove(path);
        st.hashes.remove(path);
    }

    /// Reindexes single paths after a watcher event or a sync write. Returns those that changed.
    pub fn refresh(&self, paths: &[String]) -> Result<Vec<String>> {
        let mut gone = Vec::new();
        let mut parsed = Vec::new();
        for p in paths {
            if self.ignore.is_ignored(p) {
                continue;
            }
            let abs = fsutil::resolve(&self.root, p)?;
            if abs.is_dir() {
                self.write_state().folders.insert(p.clone());
                continue;
            }
            if !abs.exists() {
                let folder_prefix = format!("{p}/");
                let st = self.read_state();
                if st.files.contains_key(p) {
                    gone.push(p.clone());
                }
                gone.extend(st.files.keys().filter(|k| k.starts_with(&folder_prefix)).cloned());
                continue;
            }
            // A file can vanish between the existence check and the read; the next event covers it.
            let Ok(item) = self.parse(p) else { continue };
            let same = self.read_state().hashes.get(p).is_some_and(|h| !h.is_empty() && *h == item.row.hash);
            if !same {
                parsed.push(item);
            }
        }
        if gone.is_empty() && parsed.is_empty() {
            return Ok(Vec::new());
        }
        self.index().remove(&gone)?;
        self.index().put(&parsed)?;
        let mut st = self.write_state();
        for p in paths {
            if !self.root.join(p).exists() {
                st.folders.remove(p);
                let prefix = format!("{p}/");
                st.folders.retain(|f| !f.starts_with(&prefix));
            }
        }
        for p in &gone {
            Self::forget_in(&mut st, p);
        }
        let mut changed = gone;
        for item in &parsed {
            Self::remember_in(&mut st, item);
            changed.push(item.row.path.clone());
        }
        Ok(changed)
    }

    pub fn files(&self) -> Vec<FileInfo> {
        self.read_state().files.values().cloned().collect()
    }

    pub fn folders(&self) -> Vec<String> {
        self.read_state().folders.iter().cloned().collect()
    }

    pub fn file(&self, path: &str) -> Option<FileInfo> {
        self.read_state().files.get(path).cloned()
    }

    pub fn resolve(&self, target: &str, from: &str) -> Option<String> {
        self.read_state().resolver.resolve(target, from)
    }

    pub fn link_text(&self, path: &str) -> String {
        self.read_state().resolver.link_text(path)
    }

    /// Candidates for the quick switcher: path and aliases.
    pub fn switch_candidates(&self) -> Vec<(FileInfo, Vec<String>)> {
        let st = self.read_state();
        st.files.values().map(|f| (f.clone(), st.aliases.get(&f.path).cloned().unwrap_or_default())).collect()
    }

    /// Notes that link to `path`, with the linking line.
    pub fn backlinks(&self, path: &str) -> Result<Vec<Backlink>> {
        let key = links::target_key(path);
        let rows = self.index().links_by_key(&[key])?;
        let st = self.read_state();
        let mut out: Vec<Backlink> = Vec::new();
        let mut texts: HashMap<String, Vec<String>> = HashMap::new();
        for (source, target, line) in rows {
            if source == path || st.resolver.resolve(&target, &source).as_deref() != Some(path) {
                continue;
            }
            if out.iter().any(|b| b.source == source && b.line == line) {
                continue;
            }
            let lines = texts.entry(source.clone()).or_insert_with(|| {
                std::fs::read_to_string(self.root.join(&source))
                    .unwrap_or_default()
                    .lines()
                    .map(str::to_owned)
                    .collect()
            });
            let context = lines.get(line.saturating_sub(1) as usize).cloned().unwrap_or_default();
            out.push(Backlink { source, line, context: context.trim().to_owned() });
        }
        out.sort_by(|a, b| a.source.cmp(&b.source).then(a.line.cmp(&b.line)));
        Ok(out)
    }

    pub fn tags(&self) -> Result<Vec<TagCount>> {
        Ok(self.index().tags()?.into_iter().map(|(name, count)| TagCount { name, count }).collect())
    }

    pub fn files_with_tag(&self, tag: &str, sort: &Sort) -> Result<Vec<FileInfo>> {
        let paths = self.index().files_with_tag(tag)?;
        let st = self.read_state();
        let mut files: Vec<FileInfo> = paths.iter().filter_map(|p| st.files.get(p).cloned()).collect();
        sort_files(&mut files, sort);
        Ok(files)
    }

    /// Full-text search, narrowed to the files carrying every `tag:` of the query.
    pub fn search(&self, query: &Query, cancel: &std::sync::atomic::AtomicBool) -> Result<Results> {
        let mut files = self.files();
        self.texts.keep(|path| self.read_state().files.contains_key(path));
        for tag in search::parse(&query.text).tags {
            let tagged: BTreeSet<String> =
                self.files_with_tag(&tag, &Sort::default())?.into_iter().map(|f| f.path).collect();
            files.retain(|f| tagged.contains(&f.path));
        }
        search::search(&self.root, &files, query, &self.texts, cancel)
    }

    pub fn prop_keys(&self) -> Result<Vec<String>> {
        self.index().prop_keys()
    }

    pub fn abs(&self, rel: &str) -> Result<PathBuf> {
        fsutil::resolve(&self.root, rel)
    }

    /// Creates an empty (or templated) note with a free name and returns its path.
    pub fn create_note(&self, folder: &str, title: &str, content: &str) -> Result<String> {
        let title = sanitize(title);
        let stem = if title.is_empty() { "Untitled".to_owned() } else { title };
        let rel = fsutil::free_name(&self.root, folder.trim_matches('/'), &stem, "md");
        self.write_new(&rel, content.as_bytes())?;
        Ok(rel)
    }

    /// Writes a new file at a free name derived from `rel` (attachments, drawings).
    pub fn create_file(&self, rel: &str, bytes: &[u8]) -> Result<String> {
        let (folder, name) = rel.rsplit_once('/').unwrap_or(("", rel));
        let (stem, ext) = name.rsplit_once('.').unwrap_or((name, ""));
        let free = fsutil::free_name(&self.root, folder, stem, ext);
        self.write_new(&free, bytes)?;
        Ok(free)
    }

    fn write_new(&self, rel: &str, bytes: &[u8]) -> Result<()> {
        let abs = self.abs(rel)?;
        if abs.exists() {
            return Err(Error::Exists(rel.to_owned()));
        }
        fsutil::write_atomic(&abs, bytes)?;
        self.refresh(&[rel.to_owned()])?;
        Ok(())
    }

    pub fn create_folder(&self, rel: &str) -> Result<()> {
        let abs = self.abs(rel)?;
        std::fs::create_dir_all(&abs).at(&abs)?;
        self.write_state().folders.insert(rel.trim_matches('/').to_owned());
        Ok(())
    }

    /// Renames or moves a file or folder and rewrites every inbound link.
    pub fn rename(&self, old: &str, new: &str, docs: &Docs) -> Result<Changes> {
        let old = old.trim_matches('/');
        let new = new.trim_matches('/');
        if old == new {
            return Ok(Changes::default());
        }
        let old_abs = self.abs(old)?;
        let new_abs = self.abs(new)?;
        // Case-only renames on case-insensitive filesystems point at the same file.
        if new_abs.exists() && !old.eq_ignore_ascii_case(new) {
            return Err(Error::Exists(new.to_owned()));
        }
        let is_dir = old_abs.is_dir();
        let moved: HashMap<String, String> = {
            let st = self.read_state();
            if is_dir {
                let prefix = format!("{old}/");
                st.files
                    .keys()
                    .filter_map(|p| p.strip_prefix(&prefix).map(|rest| (p.clone(), format!("{new}/{rest}"))))
                    .collect()
            } else {
                HashMap::from([(old.to_owned(), new.to_owned())])
            }
        };
        let (before, after, sources) = {
            let st = self.read_state();
            let before = st.resolver.clone();
            let mut after = before.clone();
            for (o, n) in &moved {
                after.remove(o);
                after.add(n);
            }
            let keys: Vec<String> = moved.keys().map(|p| links::target_key(p)).collect();
            let mut sources: BTreeSet<String> =
                self.index().links_by_key(&keys)?.into_iter().map(|(src, _, _)| src).collect();
            sources.extend(moved.keys().filter(|p| p.ends_with(".md")).cloned());
            (before, after, sources)
        };

        if let Some(parent) = new_abs.parent() {
            std::fs::create_dir_all(parent).at(parent)?;
        }
        std::fs::rename(&old_abs, &new_abs).at(&old_abs)?;
        for (o, n) in &moved {
            docs.rename(&self.root.join(o), &self.root.join(n));
        }

        let mut changes =
            Changes { moved: moved.iter().map(|(o, n)| (o.clone(), n.clone())).collect(), ..Default::default() };
        for src_old in sources {
            let src_new = moved.get(&src_old).cloned().unwrap_or_else(|| src_old.clone());
            let abs = self.root.join(&src_new);
            let text = match docs.text(&abs) {
                Some(t) => t,
                None => match std::fs::read_to_string(&abs) {
                    Ok(t) => t,
                    Err(_) => continue,
                },
            };
            let Some(rewritten) = links::rewrite(&text, &src_old, &src_new, &moved, &before, &after) else { continue };
            if docs.is_open(&abs) {
                docs.set_text(&abs, rewritten.clone())?;
                changes.reloads.push((abs.to_string_lossy().into_owned(), rewritten));
            } else {
                fsutil::write_atomic(&abs, rewritten.as_bytes())?;
            }
            changes.paths.push(src_new);
        }
        let mut refresh: Vec<String> = moved.keys().cloned().collect();
        refresh.extend(moved.values().cloned());
        refresh.extend(changes.paths.iter().cloned());
        if is_dir {
            refresh.push(old.to_owned());
            refresh.push(new.to_owned());
        }
        self.refresh(&refresh)?;
        changes.paths.extend(refresh);
        changes.paths.sort();
        changes.paths.dedup();
        Ok(changes)
    }

    /// Drops a deleted path (file or folder) from the tree and index.
    pub fn forget(&self, rel: &str) -> Result<Vec<String>> {
        self.refresh(&[rel.to_owned()])
    }

    /// Reads a note's text for features that need it outside the editor.
    pub fn read_text(&self, rel: &str) -> Result<String> {
        let abs = self.abs(rel)?;
        std::fs::read_to_string(&abs).at(&abs)
    }

    /// Metadata of a note's current text, for the outline and properties of open notes.
    pub fn meta_of(text: &str) -> Meta {
        extract::extract(text)
    }
}

/// Characters no platform accepts in file names become spaces.
pub fn sanitize(title: &str) -> String {
    title.chars().map(|c| if "\\/:*?\"<>|#^[]".contains(c) { ' ' } else { c }).collect::<String>().trim().to_owned()
}

pub fn sort_files(files: &mut [FileInfo], sort: &Sort) {
    match sort.key {
        SortKey::Name => files.sort_by_key(|f| f.path.to_lowercase()),
        SortKey::Modified => files.sort_by_key(|f| f.mtime),
    }
    if sort.descending {
        files.reverse();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn setup(files: &[(&str, &str)]) -> (tempfile::TempDir, Vault) {
        let d = tempfile::tempdir().unwrap();
        for (p, c) in files {
            let full = d.path().join(p);
            fs::create_dir_all(full.parent().unwrap()).unwrap();
            fs::write(full, c).unwrap();
        }
        let v = Vault::open(d.path(), DirSettings::default(), &d.path().join(".bedrock-test/index.db")).unwrap();
        v.reconcile().unwrap();
        (d, v)
    }

    #[test]
    fn indexes_and_queries() {
        let (_d, v) = setup(&[
            ("a.md", "---\ntags: [project]\naliases: [Alpha]\n---\n# A\nsee [[b]] #inbox"),
            ("f/b.md", "[[a]] and [[a#A]]\n#project/sub"),
            ("img.png", "x"),
        ]);
        assert_eq!(v.files().len(), 3);
        assert_eq!(v.folders(), ["f"]);
        assert_eq!(v.file("img.png").unwrap().kind, Kind::Image);
        let bl = v.backlinks("a.md").unwrap();
        assert_eq!(bl.len(), 1);
        assert_eq!(bl[0].source, "f/b.md");
        let tags: Vec<_> = v.tags().unwrap().into_iter().map(|t| (t.name, t.count)).collect();
        assert_eq!(tags, [("inbox".to_owned(), 1), ("project".to_owned(), 1), ("project/sub".to_owned(), 1)]);
        let tagged: Vec<_> =
            v.files_with_tag("project", &Sort::default()).unwrap().into_iter().map(|f| f.path).collect();
        assert_eq!(tagged, ["a.md", "f/b.md"]);
        let cands = v.switch_candidates();
        assert_eq!(cands.iter().find(|(f, _)| f.path == "a.md").unwrap().1, ["Alpha"]);
    }

    #[test]
    fn reconcile_uses_cache() {
        let (d, v) = setup(&[("a.md", "x")]);
        drop(v);
        let v2 = Vault::open(d.path(), DirSettings::default(), &d.path().join(".bedrock-test/index.db")).unwrap();
        assert_eq!(v2.files().len(), 1);
        assert!(v2.reconcile().unwrap().is_empty());
        fs::write(d.path().join("a.md"), "changed!").unwrap();
        fs::write(d.path().join("n.md"), "new").unwrap();
        let mut changed = v2.reconcile().unwrap();
        changed.sort();
        assert_eq!(changed, ["a.md", "n.md"]);
    }

    #[test]
    fn rename_rewrites_links_and_open_docs() {
        let (d, v) = setup(&[("old.md", "x"), ("src.md", "[[old]] [[old#h|t]]"), ("open.md", "![[old]]")]);
        let docs = Docs::default();
        let open_abs = d.path().join("open.md");
        docs.open(&open_abs).unwrap();
        let ch = v.rename("old.md", "dir/new.md", &docs).unwrap();
        assert_eq!(fs::read_to_string(d.path().join("src.md")).unwrap(), "[[new]] [[new#h|t]]");
        assert_eq!(docs.text(&open_abs).unwrap(), "![[new]]");
        assert_eq!(ch.reloads.len(), 1);
        assert!(v.file("dir/new.md").is_some() && v.file("old.md").is_none());
        assert_eq!(v.backlinks("dir/new.md").unwrap().len(), 2);
    }

    #[test]
    fn folder_rename_moves_children() {
        let (d, v) = setup(&[("f/a.md", "[[b]]"), ("f/b.md", ""), ("root.md", "[[f/a]]")]);
        v.rename("f", "g", &Docs::default()).unwrap();
        assert!(v.file("g/a.md").is_some());
        assert_eq!(v.folders(), ["g"]);
        assert_eq!(fs::read_to_string(d.path().join("root.md")).unwrap(), "[[a]]");
    }

    #[test]
    fn create_and_forget() {
        let (d, v) = setup(&[]);
        let p = v.create_note("notes", "My: note", "").unwrap();
        assert_eq!(p, "notes/My  note.md");
        assert_eq!(v.create_note("notes", "My: note", "").unwrap(), "notes/My  note 1.md");
        fs::remove_file(d.path().join(&p)).unwrap();
        v.forget(&p).unwrap();
        assert!(v.file(&p).is_none());
    }
}
