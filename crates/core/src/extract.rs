//! Markdown semantics: the single definition of headings, links, tags and properties.

use std::ops::Range;

use pulldown_cmark::{Event, LinkType, Options, Parser, Tag, TagEnd};
use serde::{Deserialize, Serialize};
use specta::Type;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
pub struct Heading {
    pub level: u8,
    pub text: String,
    /// 1-based line.
    pub line: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
pub struct Prop {
    pub key: String,
    pub value: serde_json::Value,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Link {
    /// Target as written, without fragment and alias (`folder/note`, `image.png`).
    pub target: String,
    pub fragment: Option<String>,
    pub embed: bool,
    pub wiki: bool,
    /// Byte range of `target` in the source, for rewriting on rename.
    pub span: Range<usize>,
    pub line: u32,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Meta {
    /// Byte range of the frontmatter block including delimiters and trailing newline.
    pub frontmatter: Option<Range<usize>>,
    /// Byte range of the YAML between the delimiters.
    pub yaml: Option<Range<usize>>,
    pub props: Vec<Prop>,
    pub headings: Vec<Heading>,
    pub links: Vec<Link>,
    /// Unique tags without `#`, first spelling wins.
    pub tags: Vec<String>,
    pub aliases: Vec<String>,
}

pub fn options() -> Options {
    Options::ENABLE_TABLES
        | Options::ENABLE_FOOTNOTES
        | Options::ENABLE_STRIKETHROUGH
        | Options::ENABLE_TASKLISTS
        | Options::ENABLE_WIKILINKS
        | Options::ENABLE_MATH
        | Options::ENABLE_YAML_STYLE_METADATA_BLOCKS
}

/// Finds the frontmatter block: `---` on the first line (after an optional BOM), closed by `---` or `...`.
pub fn frontmatter(text: &str) -> Option<(Range<usize>, Range<usize>)> {
    let start = if text.starts_with('\u{feff}') { 3 } else { 0 };
    let rest = &text[start..];
    let first_len = if rest.starts_with("---\n") {
        4
    } else if rest.starts_with("---\r\n") {
        5
    } else {
        return None;
    };
    let yaml_start = start + first_len;
    let mut pos = yaml_start;
    for line in text[yaml_start..].split_inclusive('\n') {
        let trimmed = line.trim_end_matches(['\n', '\r']);
        if trimmed == "---" || trimmed == "..." {
            return Some((start..pos + line.len(), yaml_start..pos));
        }
        pos += line.len();
    }
    None
}

pub fn extract(text: &str) -> Meta {
    let mut meta = Meta::default();
    let lines = LineIndex::new(text);
    let mut excluded: Vec<Range<usize>> = Vec::new();

    if let Some((block, yaml)) = frontmatter(text) {
        meta.props = parse_props(&text[yaml.clone()]);
        meta.frontmatter = Some(block.clone());
        meta.yaml = Some(yaml);
        excluded.push(block);
    }

    let mut heading: Option<(u8, String, usize)> = None;
    let mut code_depth = 0usize;
    for (event, range) in Parser::new_ext(text, options()).into_offset_iter() {
        match event {
            Event::Start(Tag::Heading { level, .. }) => heading = Some((level as u8, String::new(), range.start)),
            Event::End(TagEnd::Heading(_)) => {
                if let Some((level, t, start)) = heading.take() {
                    meta.headings.push(Heading { level, text: t.trim().to_owned(), line: lines.line(start) });
                }
            }
            Event::Text(t) | Event::Code(t) if heading.is_some() && code_depth == 0 => {
                if let Some((_, h, _)) = heading.as_mut() {
                    h.push_str(&t);
                }
            }
            Event::Start(Tag::CodeBlock(_)) => {
                code_depth += 1;
                excluded.push(range);
            }
            Event::End(TagEnd::CodeBlock) => code_depth = code_depth.saturating_sub(1),
            Event::Code(_) | Event::InlineMath(_) | Event::DisplayMath(_) | Event::Html(_) | Event::InlineHtml(_) => {
                excluded.push(range)
            }
            Event::Start(Tag::MetadataBlock(_)) => excluded.push(range),
            Event::Start(Tag::Link { link_type, dest_url, .. })
            | Event::Start(Tag::Image { link_type, dest_url, .. }) => {
                let embed = text[range.clone()].starts_with('!');
                if let Some(link) = link_at(text, &range, link_type, &dest_url, embed, &lines) {
                    meta.links.push(link);
                }
                if matches!(link_type, LinkType::WikiLink { .. }) || is_local(&dest_url) {
                    excluded.push(range);
                } else if let Some(dest) = text[range.clone()].rfind("](") {
                    // The URL part of an external link never holds tags; its text may.
                    excluded.push(range.start + dest..range.end);
                }
            }
            _ => {}
        }
    }
    excluded.extend(comments(text));
    excluded.sort_by_key(|r| r.start);

    let mut tags = Vec::new();
    for v in prop_list(&meta.props, &["tags", "tag"]) {
        tags.push(v.trim_start_matches('#').to_owned());
    }
    tags.extend(inline_tags(text, &excluded));
    meta.tags = dedup_ci(tags.into_iter().filter(|t| valid_tag(t)));
    meta.aliases = dedup_ci(prop_list(&meta.props, &["aliases", "alias"]).into_iter());
    meta
}

fn link_at(
    text: &str,
    range: &Range<usize>,
    link_type: LinkType,
    dest: &str,
    embed: bool,
    lines: &LineIndex,
) -> Option<Link> {
    let raw = &text[range.clone()];
    let line = lines.line(range.start);
    if matches!(link_type, LinkType::WikiLink { .. }) {
        let open = raw.find("[[")? + 2;
        let inner = &raw[open..];
        let end = inner.find(['|', '#', ']']).unwrap_or(inner.len());
        let target = inner[..end].trim();
        let fragment = dest.split_once('#').map(|(_, f)| f.to_owned()).filter(|f| !f.is_empty());
        if target.is_empty() && fragment.is_none() {
            return None;
        }
        let start = range.start + open;
        return Some(Link { target: target.to_owned(), fragment, embed, wiki: true, span: start..start + end, line });
    }
    if !is_local(dest) {
        return None;
    }
    let dest_start = raw.rfind("](")? + 2;
    let inner = &raw[dest_start..];
    let angle = inner.starts_with('<');
    let body = if angle { &inner[1..] } else { inner };
    let stops: &[char] = if angle { &['>', '#'] } else { &[' ', ')', '#'] };
    let end = body.find(stops).unwrap_or(body.len());
    let decoded = percent_decode(&body[..end]);
    if decoded.is_empty() {
        return None;
    }
    let fragment = dest.split_once('#').map(|(_, f)| percent_decode(f)).filter(|f| !f.is_empty());
    let start = range.start + dest_start + usize::from(angle);
    Some(Link { target: decoded, fragment, embed, wiki: false, span: start..start + end, line })
}

fn is_local(dest: &str) -> bool {
    !dest.is_empty() && !dest.starts_with('#') && !dest.contains("://") && !dest.starts_with("mailto:")
}

pub fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let Some(b) = s.get(i + 1..i + 3).and_then(|h| u8::from_str_radix(h, 16).ok())
        {
            out.push(b);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// `%%comment%%` ranges.
fn comments(text: &str) -> Vec<Range<usize>> {
    let mut out = Vec::new();
    let mut from = 0;
    while let Some(s) = text[from..].find("%%") {
        let start = from + s;
        match text[start + 2..].find("%%") {
            Some(e) => {
                let end = start + 2 + e + 2;
                out.push(start..end);
                from = end;
            }
            None => {
                out.push(start..text.len());
                break;
            }
        }
    }
    out
}

fn is_tag_char(c: char) -> bool {
    c.is_alphanumeric()
        || matches!(c, '_' | '-' | '/')
        || (!c.is_ascii() && !c.is_whitespace() && !c.is_ascii_punctuation() && c != '\u{3000}')
}

/// Obsidian's rule: letters, digits, `_`, `-`, `/`, and at least one non-digit.
pub fn valid_tag(t: &str) -> bool {
    !t.is_empty()
        && t.chars().all(is_tag_char)
        && t.chars().any(|c| !c.is_ascii_digit())
        && !t.starts_with('/')
        && !t.ends_with('/')
}

fn inline_tags(text: &str, excluded: &[Range<usize>]) -> Vec<String> {
    let mut out = Vec::new();
    let mut ex = excluded.iter().peekable();
    for (i, _) in text.match_indices('#') {
        while ex.peek().is_some_and(|r| r.end <= i) {
            ex.next();
        }
        if ex.peek().is_some_and(|r| r.start <= i) {
            continue;
        }
        let before = text[..i].chars().next_back();
        if before.is_some_and(|c| !c.is_whitespace() && !matches!(c, '(' | '[' | ',' | ';' | '\u{feff}')) {
            continue;
        }
        let tail = &text[i + 1..];
        let len: usize = tail.chars().take_while(|&c| is_tag_char(c)).map(char::len_utf8).sum();
        let tag = tail[..len].trim_end_matches('/');
        if valid_tag(tag) {
            out.push(tag.to_owned());
        }
    }
    out
}

fn dedup_ci(items: impl Iterator<Item = String>) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    items.filter(|t| seen.insert(t.to_lowercase())).collect()
}

/// Top-level key order as written; values parsed by a YAML reader.
pub fn parse_props(yaml: &str) -> Vec<Prop> {
    let map: serde_json::Map<String, serde_json::Value> =
        serde_saphyr::from_str::<serde_json::Map<String, serde_json::Value>>(yaml).unwrap_or_default();
    top_level_keys(yaml)
        .into_iter()
        .filter_map(|(k, _)| map.get(&k).map(|v| Prop { key: k.clone(), value: v.clone() }))
        .collect()
}

/// Top-level keys with the byte range of their lines (key line plus continuation lines).
pub fn top_level_keys(yaml: &str) -> Vec<(String, Range<usize>)> {
    let mut out: Vec<(String, Range<usize>)> = Vec::new();
    let mut pos = 0;
    for line in yaml.split_inclusive('\n') {
        let start = pos;
        pos += line.len();
        let body = line.trim_end_matches(['\n', '\r']);
        let first = body.chars().next();
        let continuation = match first {
            None => true,
            Some(c) => c == ' ' || c == '\t' || body.starts_with("- ") || body == "-",
        };
        if continuation {
            if let Some(last) = out.last_mut()
                && first.is_some()
            {
                last.1.end = pos;
            }
            continue;
        }
        if first == Some('#') {
            continue;
        }
        if let Some(colon) = key_colon(body) {
            let key = body[..colon].trim().trim_matches(['"', '\'']).to_owned();
            out.push((key, start..pos));
        }
    }
    out
}

fn key_colon(line: &str) -> Option<usize> {
    let bytes = line.as_bytes();
    let mut quote: Option<u8> = None;
    for (i, &b) in bytes.iter().enumerate() {
        match (quote, b) {
            (Some(q), _) if b == q => quote = None,
            (Some(_), _) => {}
            (None, b'"' | b'\'') if i == 0 => quote = Some(b),
            (None, b':') if bytes.get(i + 1).is_none_or(|n| *n == b' ' || *n == b'\t') => {
                return Some(i);
            }
            _ => {}
        }
    }
    None
}

/// Values of list-like properties: a YAML list, or a string split on commas.
pub fn prop_list(props: &[Prop], keys: &[&str]) -> Vec<String> {
    let mut out = Vec::new();
    for p in props.iter().filter(|p| keys.iter().any(|k| p.key.eq_ignore_ascii_case(k))) {
        match &p.value {
            serde_json::Value::Array(items) => out.extend(items.iter().filter_map(scalar_string)),
            serde_json::Value::String(s) => {
                out.extend(s.split([',', ' ']).map(str::trim).filter(|s| !s.is_empty()).map(str::to_owned))
            }
            v => out.extend(scalar_string(v)),
        }
    }
    out
}

fn scalar_string(v: &serde_json::Value) -> Option<String> {
    match v {
        serde_json::Value::String(s) => Some(s.clone()),
        serde_json::Value::Number(n) => Some(n.to_string()),
        serde_json::Value::Bool(b) => Some(b.to_string()),
        _ => None,
    }
}

pub struct LineIndex {
    starts: Vec<usize>,
}

impl LineIndex {
    pub fn new(text: &str) -> Self {
        let mut starts = vec![0];
        starts.extend(text.match_indices('\n').map(|(i, _)| i + 1));
        Self { starts }
    }

    pub fn line(&self, offset: usize) -> u32 {
        (self.starts.partition_point(|&s| s <= offset)) as u32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frontmatter_and_props() {
        let t = "---\ntags:\n  - a\n  - b/c\naliases: [Foo]\ntitle: \"x: y\"\n---\nbody #inline\n";
        let m = extract(t);
        assert_eq!(m.frontmatter, Some(0..t.find("body").unwrap()));
        let keys: Vec<_> = m.props.iter().map(|p| p.key.as_str()).collect();
        assert_eq!(keys, ["tags", "aliases", "title"]);
        assert_eq!(m.tags, ["a", "b/c", "inline"]);
        assert_eq!(m.aliases, ["Foo"]);
    }

    #[test]
    fn no_frontmatter_without_closing() {
        assert!(frontmatter("---\nfoo: 1\n").is_none());
        assert!(frontmatter("text\n---\n").is_none());
        assert!(frontmatter("\u{feff}---\na: 1\n---\n").is_some());
    }

    #[test]
    fn headings_with_lines() {
        let m = extract("# One\n\ntext\n\n## Two `code`\n");
        assert_eq!(
            m.headings,
            vec![
                Heading { level: 1, text: "One".into(), line: 1 },
                Heading { level: 2, text: "Two code".into(), line: 5 }
            ]
        );
    }

    #[test]
    fn wikilinks() {
        let t = "See [[Note]], [[folder/Other#Head|alias]], ![[img.png|200]] and [[#Local]].";
        let m = extract(t);
        let got: Vec<_> = m.links.iter().map(|l| (l.target.as_str(), l.fragment.as_deref(), l.embed)).collect();
        assert_eq!(
            got,
            [
                ("Note", None, false),
                ("folder/Other", Some("Head"), false),
                ("img.png", None, true),
                ("", Some("Local"), false)
            ]
        );
        for l in &m.links {
            assert_eq!(&t[l.span.clone()], l.target);
        }
    }

    #[test]
    fn markdown_links() {
        let t = "[a](My%20Note.md#x) [b](https://x.org/#nottag) ![i](<pics/a b.png>)";
        let m = extract(t);
        let got: Vec<_> = m.links.iter().map(|l| (l.target.as_str(), l.fragment.as_deref(), l.embed)).collect();
        assert_eq!(got, [("My Note.md", Some("x"), false), ("pics/a b.png", None, true)]);
        assert_eq!(&t[m.links[1].span.clone()], "pics/a b.png");
        assert!(m.tags.is_empty());
    }

    #[test]
    fn tag_rules() {
        let t = "#ok #1984 #y1984 a#no `#code` %%#hidden%% #nested/tag/ #ünï #Ok\n```\n#block\n```\n# Heading";
        assert_eq!(extract(t).tags, ["ok", "y1984", "nested/tag", "ünï"]);
    }

    #[test]
    fn key_ranges_cover_lists() {
        let y = "a: 1\ntags:\n  - x\n- y\n# c\nb: 2\n";
        let keys = top_level_keys(y);
        assert_eq!(keys[1].0, "tags");
        assert_eq!(&y[keys[1].1.clone()], "tags:\n  - x\n- y\n");
        assert_eq!(keys[2].0, "b");
    }
}

#[cfg(test)]
mod fixtures {
    use super::extract;

    /// `fixtures/md/*.json` is the expectation both this and the editor grammar (`src/editor/syntax.test.ts`) must meet.
    #[test]
    fn agree_with_fixtures() {
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures/md");
        let mut seen = 0;
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().is_none_or(|e| e != "md") {
                continue;
            }
            let text = std::fs::read_to_string(&path).unwrap();
            let expected: serde_json::Value =
                serde_json::from_str(&std::fs::read_to_string(path.with_extension("json")).unwrap()).unwrap();
            let meta = extract(&text);
            let links: Vec<String> = meta.links.iter().filter(|l| l.wiki).map(|l| l.target.clone()).collect();
            assert_eq!(serde_json::json!(meta.tags), expected["tags"], "{}", path.display());
            assert_eq!(serde_json::json!(links), expected["wikilinks"], "{}", path.display());
            seen += 1;
        }
        assert!(seen >= 2);
    }
}
