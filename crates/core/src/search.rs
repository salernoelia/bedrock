//! Full-text search over the directory's files with ripgrep's engine. No index to maintain: the
//! texts themselves stay in memory after the first search, so the next keystroke never waits for the disk.

use std::cmp::Reverse;
use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, RwLock};

use grep_matcher::Matcher;
use grep_regex::{RegexMatcher, RegexMatcherBuilder};
use grep_searcher::{Searcher, Sink, SinkMatch};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use specta::Type;

use crate::error::{Error, Result};
use crate::excalidraw;
use crate::vault::{FileInfo, Kind};

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct Query {
    pub text: String,
    pub case_sensitive: bool,
    pub regex: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
pub struct Hit {
    pub line: u32,
    pub text: String,
    /// Match ranges in UTF-16 units within `text`.
    pub ranges: Vec<(u32, u32)>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
pub struct FileHits {
    pub path: String,
    /// Empty when only the name matches.
    pub hits: Vec<Hit>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, Type)]
pub struct Results {
    /// Files whose name matches first, then the most recently changed.
    pub files: Vec<FileHits>,
    /// The list was full before every file had been searched.
    pub more: bool,
}

/// The searchable text of files read before, as long as the file has not changed since.
#[derive(Default)]
pub struct Texts {
    cached: RwLock<HashMap<String, Cached>>,
    bytes: AtomicUsize,
}

struct Cached {
    mtime: i64,
    size: i64,
    text: Arc<str>,
}

/// Bytes of text kept: tens of thousands of notes. Files beyond it are read each time.
const MAX_CACHED: usize = if cfg!(any(target_os = "ios", target_os = "android")) { 32 << 20 } else { 128 << 20 };

impl Texts {
    fn get(&self, root: &Path, f: &FileInfo) -> Option<Arc<str>> {
        let fresh = |c: &&Cached| c.mtime == f.mtime && c.size == f.size;
        if let Some(c) = self.cached.read().unwrap_or_else(|e| e.into_inner()).get(&f.path).filter(fresh) {
            return Some(c.text.clone());
        }
        let bytes = std::fs::read(root.join(&f.path)).ok()?;
        let raw = String::from_utf8_lossy(&bytes);
        let text: Arc<str> = if f.kind == Kind::Drawing { excalidraw::index_text(&raw).into() } else { raw.into() };
        if self.bytes.load(Ordering::Relaxed) + text.len() <= MAX_CACHED {
            let entry = Cached { mtime: f.mtime, size: f.size, text: text.clone() };
            self.bytes.fetch_add(text.len(), Ordering::Relaxed);
            if let Some(old) = self.cached.write().unwrap_or_else(|e| e.into_inner()).insert(f.path.clone(), entry) {
                self.bytes.fetch_sub(old.text.len(), Ordering::Relaxed);
            }
        }
        Some(text)
    }

    /// Drops the texts of files that are gone.
    pub fn keep(&self, exists: impl Fn(&str) -> bool) {
        self.cached.write().unwrap_or_else(|e| e.into_inner()).retain(|path, c| {
            let keep = exists(path);
            if !keep {
                self.bytes.fetch_sub(c.text.len(), Ordering::Relaxed);
            }
            keep
        });
    }
}

/// The query split into its free text and `path:` / `tag:` filters.
#[derive(Debug, Default, PartialEq)]
pub struct Parsed {
    pub text: String,
    pub paths: Vec<String>,
    pub tags: Vec<String>,
}

pub fn parse(q: &str) -> Parsed {
    let mut p = Parsed::default();
    let mut words = Vec::new();
    for w in split_words(q) {
        if let Some(v) = w.strip_prefix("path:") {
            p.paths.push(v.trim_matches('"').to_lowercase());
        } else if let Some(v) = w.strip_prefix("tag:") {
            p.tags.push(v.trim_start_matches('#').to_owned());
        } else {
            words.push(w);
        }
    }
    p.text = words.join(" ");
    p
}

/// Splits on spaces, keeping `"quoted phrases"` together.
fn split_words(q: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quoted = false;
    for c in q.chars() {
        match c {
            '"' => {
                quoted = !quoted;
                cur.push(c);
            }
            ' ' if !quoted => {
                if !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                }
            }
            _ => cur.push(c),
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

const MAX_HITS_PER_FILE: usize = 50;
const MAX_LINE: usize = 300;
/// Lines listed in all. Nobody reads further; a longer query narrows them.
const MAX_HITS: usize = 1000;
/// Files searched between two looks at whether the list is full.
const BATCH: usize = 512;

/// Searches `files` (already filtered by tag) under `root`. Fails with [`Error::Cancelled`] once `cancel` is set.
pub fn search(root: &Path, files: &[FileInfo], query: &Query, texts: &Texts, cancel: &AtomicBool) -> Result<Results> {
    let parsed = parse(&query.text);
    let mut text = parsed.text.as_str();
    if !query.regex && text.len() >= 2 && text.starts_with('"') && text.ends_with('"') {
        text = &text[1..text.len() - 1];
    }
    let mut candidates: Vec<&FileInfo> = files
        .iter()
        // A plain `.excalidraw` is a JSON blob; the plugin's `.md` drawings carry their text.
        .filter(|f| {
            f.kind == Kind::Note || f.path.ends_with(".txt") || (f.kind == Kind::Drawing && f.path.ends_with(".md"))
        })
        .filter(|f| parsed.paths.is_empty() || parsed.paths.iter().all(|p| f.path.to_lowercase().contains(p)))
        .collect();

    if text.is_empty() {
        // Filters alone list the matching files.
        candidates.sort_by_key(|f| Reverse(f.mtime));
        let more = candidates.len() > MAX_HITS;
        let listed = candidates.into_iter().take(MAX_HITS);
        let files = listed.map(|f| FileHits { path: f.path.clone(), hits: Vec::new() }).collect();
        return Ok(Results { files, more });
    }

    let matcher = RegexMatcherBuilder::new()
        .case_insensitive(!query.case_sensitive)
        .fixed_strings(!query.regex)
        .line_terminator(Some(b'\n'))
        .build(text)
        .map_err(|e| Error::Invalid(e.to_string()))?;
    let named = |f: &FileInfo| matcher.is_match(stem(&f.path).as_bytes()).unwrap_or(false);
    candidates.sort_by_cached_key(|f| (Reverse(named(f)), Reverse(f.mtime)));

    let mut results = Results::default();
    let mut listed = 0;
    for batch in candidates.chunks(BATCH) {
        if listed >= MAX_HITS {
            results.more = true;
            break;
        }
        let found = batch
            .par_iter()
            .map_init(Searcher::new, |searcher, f| {
                if cancel.load(Ordering::Relaxed) {
                    return Err(Error::Cancelled);
                }
                let mut hits = Vec::new();
                if let Some(text) = texts.get(root, f) {
                    let sink = Collect { matcher: &matcher, hits: &mut hits };
                    // Collecting into a vector never fails.
                    let _ = searcher.search_slice(&matcher, text.as_bytes(), sink);
                }
                Ok((!hits.is_empty() || named(f)).then(|| FileHits { path: f.path.clone(), hits }))
            })
            .collect::<Result<Vec<_>>>()?;
        for f in found.into_iter().flatten() {
            if listed >= MAX_HITS {
                results.more = true;
                break;
            }
            listed += f.hits.len().max(1);
            results.files.push(f);
        }
    }
    Ok(results)
}

fn stem(path: &str) -> &str {
    let name = path.rsplit_once('/').map_or(path, |(_, name)| name);
    name.strip_suffix(".md").unwrap_or(name)
}

struct Collect<'a> {
    matcher: &'a RegexMatcher,
    hits: &'a mut Vec<Hit>,
}

impl Sink for Collect<'_> {
    type Error = std::io::Error;

    fn matched(&mut self, _: &Searcher, m: &SinkMatch<'_>) -> std::result::Result<bool, std::io::Error> {
        let line = String::from_utf8_lossy(m.bytes()).trim_end_matches(['\n', '\r']).to_owned();
        let mut byte_ranges = Vec::new();
        let _ = self.matcher.find_iter(line.as_bytes(), |r| {
            byte_ranges.push((r.start(), r.end()));
            true
        });
        let (text, offset) = snippet(&line, byte_ranges.first().map_or(0, |r| r.0));
        let ranges = byte_ranges
            .iter()
            .filter(|(s, e)| *s >= offset && *e <= offset + text.len())
            .map(|(s, e)| (utf16(&text, s - offset), utf16(&text, e - offset)))
            .collect();
        self.hits.push(Hit { line: m.line_number().unwrap_or(0) as u32, text, ranges });
        Ok(self.hits.len() < MAX_HITS_PER_FILE)
    }
}

fn utf16(s: &str, byte: usize) -> u32 {
    s.get(..byte).map_or(0, |p| p.encode_utf16().count() as u32)
}

/// A window of at most `MAX_LINE` bytes around the first match, on char boundaries.
fn snippet(line: &str, first: usize) -> (String, usize) {
    if line.len() <= MAX_LINE {
        return (line.to_owned(), 0);
    }
    let mut start = first.saturating_sub(MAX_LINE / 3);
    while !line.is_char_boundary(start) {
        start -= 1;
    }
    let mut end = (start + MAX_LINE).min(line.len());
    while !line.is_char_boundary(end) {
        end -= 1;
    }
    (line[start..end].to_owned(), start)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(root: &Path, path: &str, text: &str, mtime: i64) -> FileInfo {
        let full = root.join(path);
        std::fs::create_dir_all(full.parent().unwrap()).unwrap();
        std::fs::write(&full, text).unwrap();
        FileInfo { path: path.into(), kind: Kind::of(path), size: text.len() as i64, mtime, created: 0 }
    }

    /// Searches files given oldest first.
    fn run(files: &[(&str, &str)], q: Query) -> Results {
        let d = tempfile::tempdir().unwrap();
        let infos: Vec<_> = files.iter().zip(1..).map(|((p, c), at)| write(d.path(), p, c, at)).collect();
        search(d.path(), &infos, &q, &Texts::default(), &AtomicBool::new(false)).unwrap()
    }

    fn query(text: &str) -> Query {
        Query { text: text.into(), ..Default::default() }
    }

    fn paths(r: &Results) -> Vec<&str> {
        r.files.iter().map(|f| f.path.as_str()).collect()
    }

    #[test]
    fn substring_case_insensitive() {
        let r = run(&[("a.md", "Hello World\nnope\nhello again"), ("b.md", "nothing")], query("hello"));
        assert_eq!(paths(&r), ["a.md"]);
        assert_eq!(r.files[0].hits.iter().map(|h| h.line).collect::<Vec<_>>(), [1, 3]);
        assert_eq!(r.files[0].hits[0].ranges, [(0, 5)]);
        assert!(!r.more);
    }

    #[test]
    fn case_regex_and_path_filter() {
        let files = [("x/a.md", "Foo foo"), ("y/b.md", "foo")];
        let r = run(&files, Query { text: "Foo".into(), case_sensitive: true, regex: false });
        assert_eq!(paths(&r), ["x/a.md"]);
        assert_eq!(r.files[0].hits[0].ranges, [(0, 3)]);
        let r = run(&files, Query { text: "f.o path:y/".into(), case_sensitive: false, regex: true });
        assert_eq!(paths(&r), ["y/b.md"]);
    }

    #[test]
    fn names_come_first_then_recent_files() {
        let files = [("Plan.md", "x"), ("old.md", "a plan"), ("new.md", "the plan"), ("other.md", "none")];
        let r = run(&files, query("plan"));
        assert_eq!(paths(&r), ["Plan.md", "new.md", "old.md"]);
        assert!(r.files[0].hits.is_empty(), "only its name matches");
    }

    #[test]
    fn a_query_that_matches_everything_stops_at_a_full_list() {
        let text = "e\n".repeat(40);
        let names: Vec<String> = (0..600).map(|i| format!("n{i}.md")).collect();
        let files: Vec<_> = names.iter().map(|n| (n.as_str(), text.as_str())).collect();
        let r = run(&files, query("e"));
        assert!(r.more);
        assert_eq!(r.files.iter().map(|f| f.hits.len()).sum::<usize>(), MAX_HITS);
    }

    #[test]
    fn remembers_texts_until_the_file_changes() {
        let d = tempfile::tempdir().unwrap();
        let (texts, go) = (Texts::default(), AtomicBool::new(false));
        let find = |f: &FileInfo, q: &str| {
            search(d.path(), std::slice::from_ref(f), &query(q), &texts, &go).unwrap().files.len()
        };
        let old = write(d.path(), "n.md", "first", 1);
        assert_eq!(find(&old, "first"), 1);
        let new = write(d.path(), "n.md", "second", 2);
        assert_eq!((find(&new, "first"), find(&new, "second")), (0, 1));
        assert_eq!(texts.bytes.load(Ordering::Relaxed), "second".len());
        // Served from memory: the file is gone, its text is not, until the vault says so.
        std::fs::remove_file(d.path().join("n.md")).unwrap();
        assert_eq!(find(&new, "second"), 1);
        texts.keep(|_| false);
        assert_eq!((find(&new, "second"), texts.bytes.load(Ordering::Relaxed)), (0, 0));
    }

    #[test]
    fn cancels_and_rejects_bad_patterns() {
        let d = tempfile::tempdir().unwrap();
        let files = [write(d.path(), "n.md", "text", 1)];
        let run = |q: &Query, stop| search(d.path(), &files, q, &Texts::default(), &AtomicBool::new(stop));
        assert!(matches!(run(&query("text"), true), Err(Error::Cancelled)));
        let bad = Query { text: "(".into(), case_sensitive: false, regex: true };
        assert!(matches!(run(&bad, false), Err(Error::Invalid(_))));
    }

    #[test]
    fn parses_filters() {
        assert_eq!(
            parse("tag:#work path:\"a b\" \"exact phrase\" x"),
            Parsed { text: "\"exact phrase\" x".into(), paths: vec!["a b".into()], tags: vec!["work".into()] }
        );
    }

    #[test]
    fn unicode_ranges_in_utf16() {
        let r = run(&[("a.md", "😀 café")], query("café"));
        assert_eq!(r.files[0].hits[0].ranges, [(3, 7)]);
    }
}
