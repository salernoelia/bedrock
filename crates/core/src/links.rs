//! Link resolution as Obsidian does it, and link rewriting on rename.

use std::collections::{HashMap, HashSet};

use crate::extract::{Link, extract};

#[derive(Default, Clone)]
pub struct Resolver {
    by_name: HashMap<String, Vec<String>>,
    lower: HashMap<String, String>,
}

fn basename(p: &str) -> &str {
    p.rsplit('/').next().unwrap_or(p)
}

fn parent(p: &str) -> &str {
    p.rfind('/').map_or("", |i| &p[..i])
}

/// Joins `a/b` with `../c` style relative parts.
fn join_relative(dir: &str, rel: &str) -> Option<String> {
    let mut parts: Vec<&str> = if dir.is_empty() { vec![] } else { dir.split('/').collect() };
    for seg in rel.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            s => parts.push(s),
        }
    }
    Some(parts.join("/"))
}

impl Resolver {
    pub fn new<'a>(paths: impl IntoIterator<Item = &'a str>) -> Self {
        let mut r = Self::default();
        for p in paths {
            r.add(p);
        }
        r
    }

    pub fn add(&mut self, path: &str) {
        let lp = path.to_lowercase();
        if self.lower.insert(lp.clone(), path.to_owned()).is_none() {
            self.by_name.entry(basename(&lp).to_owned()).or_default().push(path.to_owned());
        }
    }

    pub fn remove(&mut self, path: &str) {
        let lp = path.to_lowercase();
        if self.lower.remove(&lp).is_some()
            && let Some(v) = self.by_name.get_mut(basename(&lp))
        {
            v.retain(|p| p != path);
        }
    }

    pub fn contains(&self, path: &str) -> bool {
        self.lower.contains_key(&path.to_lowercase())
    }

    /// Resolves a link target written in note `from` to a directory path.
    pub fn resolve(&self, target: &str, from: &str) -> Option<String> {
        let target = target.trim().trim_start_matches('/');
        if target.is_empty() {
            return Some(from.to_owned());
        }
        let with_md = format!("{target}.md");
        for t in [target, with_md.as_str()] {
            if (t.starts_with("./") || t.starts_with("../") || !parent(from).is_empty())
                && let Some(joined) = join_relative(parent(from), t)
                && let Some(p) = self.lower.get(&joined.to_lowercase())
            {
                return Some(p.clone());
            }
            if let Some(p) = self.lookup(t) {
                return Some(p);
            }
        }
        None
    }

    fn lookup(&self, t: &str) -> Option<String> {
        let lt = t.to_lowercase();
        if let Some(p) = self.lower.get(&lt) {
            return Some(p.clone());
        }
        let suffix = format!("/{lt}");
        self.by_name
            .get(basename(&lt))?
            .iter()
            .filter(|p| p.to_lowercase().ends_with(&suffix))
            .min_by(|a, b| a.len().cmp(&b.len()).then_with(|| a.cmp(b)))
            .cloned()
    }

    /// Shortest wikilink text that resolves to `path` from anywhere.
    pub fn link_text(&self, path: &str) -> String {
        let stem = path.strip_suffix(".md").unwrap_or(path);
        let name = basename(stem);
        let unique = self.by_name.get(&basename(path).to_lowercase()).is_none_or(|v| v.len() <= 1);
        if unique { name.to_owned() } else { stem.to_owned() }
    }
}

fn md_relative(from_dir: &str, to: &str) -> String {
    let from: Vec<&str> = if from_dir.is_empty() { vec![] } else { from_dir.split('/').collect() };
    let to_parts: Vec<&str> = to.split('/').collect();
    let common = from.iter().zip(&to_parts).take_while(|(a, b)| a == b).count();
    let mut out: Vec<&str> = vec![".."; from.len() - common];
    out.extend(&to_parts[common..]);
    out.join("/").replace(' ', "%20")
}

/// Rewrites links in `text` (note at `src_old`, now at `src_new`) after the moves in `moved`.
/// `before` and `after` resolve against the file set before and after the moves.
pub fn rewrite(
    text: &str,
    src_old: &str,
    src_new: &str,
    moved: &HashMap<String, String>,
    before: &Resolver,
    after: &Resolver,
) -> Option<String> {
    let mut edits: Vec<(std::ops::Range<usize>, String)> = Vec::new();
    for Link { target, wiki, span, .. } in extract(text).links {
        if target.is_empty() {
            continue;
        }
        let Some(resolved) = before.resolve(&target, src_old) else {
            continue;
        };
        let dest = moved.get(&resolved).cloned().unwrap_or_else(|| resolved.clone());
        let replacement = if wiki {
            if !moved.contains_key(&resolved) && after.resolve(&target, src_new).as_deref() == Some(dest.as_str()) {
                continue;
            }
            let full = after.link_text(&dest);
            // Keep the author's choice of writing the extension.
            if target.to_lowercase().ends_with(".md") && !full.ends_with(".md") { format!("{full}.md") } else { full }
        } else {
            if !moved.contains_key(&resolved) && src_old == src_new {
                continue;
            }
            md_relative(parent(src_new), &dest)
        };
        if text[span.clone()] != replacement {
            edits.push((span, replacement));
        }
    }
    if edits.is_empty() {
        return None;
    }
    let mut out = text.to_owned();
    for (span, rep) in edits.into_iter().rev() {
        out.replace_range(span, &rep);
    }
    Some(out)
}

/// Lowercased lookup keys a link to `path` may be written with, for backlink queries.
pub fn target_keys(path: &str) -> HashSet<String> {
    let lp = path.to_lowercase();
    let stem = lp.strip_suffix(".md").unwrap_or(&lp).to_owned();
    let mut keys = HashSet::new();
    for s in [lp.as_str(), stem.as_str()] {
        keys.insert(basename(s).to_owned());
    }
    keys
}

/// The key a written target is indexed under (its lowercased basename, `.md` stripped).
pub fn target_key(target: &str) -> String {
    let lt = target.trim().to_lowercase();
    let b = basename(&lt);
    b.strip_suffix(".md").unwrap_or(b).to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn r(paths: &[&str]) -> Resolver {
        Resolver::new(paths.iter().copied())
    }

    #[test]
    fn resolution_rules() {
        let res = r(&["Note.md", "a/Note.md", "a/b/Deep.md", "img.png", "x/Other.md", "y/Other.md"]);
        assert_eq!(res.resolve("Note", "z.md").as_deref(), Some("Note.md"));
        assert_eq!(res.resolve("note", "z.md").as_deref(), Some("Note.md"));
        assert_eq!(res.resolve("a/Note", "z.md").as_deref(), Some("a/Note.md"));
        assert_eq!(res.resolve("Deep", "z.md").as_deref(), Some("a/b/Deep.md"));
        assert_eq!(res.resolve("b/Deep", "z.md").as_deref(), Some("a/b/Deep.md"));
        assert_eq!(res.resolve("img.png", "z.md").as_deref(), Some("img.png"));
        assert_eq!(res.resolve("Other", "z.md").as_deref(), Some("x/Other.md"));
        assert_eq!(res.resolve("Missing", "z.md"), None);
        assert_eq!(res.resolve("../Note.md", "a/z.md").as_deref(), Some("Note.md"));
        assert_eq!(res.resolve("Note", "a/z.md").as_deref(), Some("a/Note.md"));
    }

    #[test]
    fn link_text_is_shortest_unambiguous() {
        let res = r(&["a/Note.md", "b/Note.md", "c/Solo.md", "p.png"]);
        assert_eq!(res.link_text("c/Solo.md"), "Solo");
        assert_eq!(res.link_text("a/Note.md"), "a/Note");
        assert_eq!(res.link_text("p.png"), "p.png");
    }

    #[test]
    fn rename_rewrites_inbound() {
        let before = r(&["Old.md", "src.md", "pic.png"]);
        let after = r(&["dir/New.md", "src.md", "pic.png"]);
        let moved = HashMap::from([("Old.md".to_owned(), "dir/New.md".to_owned())]);
        let text = "[[Old]] [[Old#H|alias]] ![[pic.png]] [m](Old.md) [[Other]]";
        let out = rewrite(text, "src.md", "src.md", &moved, &before, &after).unwrap();
        assert_eq!(out, "[[New]] [[New#H|alias]] ![[pic.png]] [m](dir/New.md) [[Other]]");
    }

    #[test]
    fn moved_source_fixes_relative_markdown_links() {
        let before = r(&["n.md", "pic.png"]);
        let after = r(&["sub/n.md", "pic.png"]);
        let moved = HashMap::from([("n.md".to_owned(), "sub/n.md".to_owned())]);
        let out = rewrite("![a](pic.png) [[pic.png]]", "n.md", "sub/n.md", &moved, &before, &after).unwrap();
        assert_eq!(out, "![a](../pic.png) [[pic.png]]");
    }
}
