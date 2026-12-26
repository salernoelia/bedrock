//! Fuzzy matching for the quick switcher and tag completion.

use nucleo_matcher::pattern::{CaseMatching, Normalization, Pattern};
use nucleo_matcher::{Config, Matcher, Utf32Str};
use serde::{Deserialize, Serialize};
use specta::Type;

use crate::vault::{FileInfo, TagCount};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
pub struct Match {
    pub file: FileInfo,
    /// The alias that matched, when it scored better than the path.
    pub alias: Option<String>,
    /// Matched character indices in the shown text (path or alias).
    pub indices: Vec<u32>,
}

fn display(path: &str) -> &str {
    path.strip_suffix(".md").unwrap_or(path)
}

pub fn files(query: &str, candidates: &[(FileInfo, Vec<String>)], limit: usize) -> Vec<Match> {
    let mut matcher = Matcher::new(Config::DEFAULT.match_paths());
    let pattern = Pattern::parse(query, CaseMatching::Smart, Normalization::Smart);
    let mut buf = Vec::new();
    let mut indices = Vec::new();
    let mut scored: Vec<(u32, Match)> = Vec::new();
    for (file, aliases) in candidates {
        let mut best: Option<(u32, Option<String>, Vec<u32>)> = None;
        for (text, alias) in
            std::iter::once((display(&file.path), None)).chain(aliases.iter().map(|a| (a.as_str(), Some(a))))
        {
            indices.clear();
            let hay = Utf32Str::new(text, &mut buf);
            if let Some(score) = pattern.indices(hay, &mut matcher, &mut indices)
                && best.as_ref().is_none_or(|b| score > b.0)
            {
                indices.sort_unstable();
                indices.dedup();
                best = Some((score, alias.cloned(), indices.clone()));
            }
        }
        if let Some((score, alias, idx)) = best {
            scored.push((score, Match { file: file.clone(), alias, indices: idx }));
        }
    }
    scored.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.file.path.len().cmp(&b.1.file.path.len())));
    scored.into_iter().take(limit).map(|(_, m)| m).collect()
}

pub fn tags(query: &str, tags: &[TagCount], limit: usize) -> Vec<TagCount> {
    if query.is_empty() {
        return tags.iter().take(limit).cloned().collect();
    }
    let mut matcher = Matcher::new(Config::DEFAULT);
    let pattern = Pattern::parse(query, CaseMatching::Ignore, Normalization::Smart);
    let mut buf = Vec::new();
    let mut scored: Vec<(u32, &TagCount)> = tags
        .iter()
        .filter_map(|t| pattern.score(Utf32Str::new(&t.name, &mut buf), &mut matcher).map(|s| (s, t)))
        .collect();
    scored.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.name.len().cmp(&b.1.name.len())));
    scored.into_iter().take(limit).map(|(_, t)| t.clone()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vault::Kind;

    fn f(p: &str) -> FileInfo {
        FileInfo { path: p.into(), kind: Kind::Note, size: 0, mtime: 0, created: 0 }
    }

    #[test]
    fn ranks_and_matches_aliases() {
        let c = vec![
            (f("projects/Alpha plan.md"), vec![]),
            (f("misc/beta.md"), vec!["Alpha release".into()]),
            (f("zzz.md"), vec![]),
        ];
        let r = files("alpha", &c, 10);
        assert_eq!(r.len(), 2);
        assert!(r.iter().any(|m| m.alias.as_deref() == Some("Alpha release")));
        let r = files("aplan", &c, 10);
        assert_eq!(r[0].file.path, "projects/Alpha plan.md");
        assert!(!r[0].indices.is_empty());
    }

    #[test]
    fn tag_completion() {
        let t = vec![TagCount { name: "project".into(), count: 3 }, TagCount { name: "personal".into(), count: 1 }];
        assert_eq!(tags("proj", &t, 5)[0].name, "project");
        assert_eq!(tags("", &t, 5).len(), 2);
    }
}
