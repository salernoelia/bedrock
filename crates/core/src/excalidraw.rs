//! Excalidraw drawings: plain `.excalidraw` JSON and Obsidian plugin markdown files.
//!
//! Plugin files are edited, never created. Only the drawing fence and the data sections derived
//! from the scene are rewritten; every other byte stays as it was, and an unchanged scene is never
//! written back.

use std::collections::{HashMap, HashSet};
use std::ops::Range;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use specta::Type;

use crate::error::{Error, Result};
use crate::extract::{frontmatter, top_level_keys};

/// Text ids are block references (`^id`) in the markdown, which the plugin keeps at 8 characters.
const TEXT_ID_LEN: usize = 8;
/// The plugin wraps compressed data at this width; matching it keeps diffs small for sync.
const LINE_WIDTH: usize = 256;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct Embed {
    /// The `fileId` that image elements reference.
    pub id: String,
    pub source: EmbedSource,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum EmbedSource {
    /// Wikilink target, without the surrounding brackets.
    Image {
        target: String,
    },
    Pdf {
        target: String,
        page: u32,
    },
    Latex {
        tex: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct ElementLink {
    pub id: String,
    pub link: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
pub struct Loaded {
    /// Scene JSON exactly as stored in the file.
    pub scene: String,
    pub embedded: Vec<Embed>,
    pub links: Vec<ElementLink>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
pub struct Saved {
    pub text: String,
    /// Set when new text ids were shortened: the editor must adopt this scene, or its next save
    /// would carry ids the file no longer has.
    pub scene: Option<String>,
}

/// Whether `name` is opened in the drawing editor. Plugin files are recognised by name only here;
/// [`is_plugin_file`] also accepts a frontmatter marker on any `.md`.
pub fn is_drawing_path(name: &str) -> bool {
    name.ends_with(".excalidraw") || (name.contains(".excalidraw.") && name.ends_with(".md"))
}

pub fn is_plugin_file(name: &str, text: &str) -> bool {
    let marked = frontmatter(text)
        .is_some_and(|(_, yaml)| top_level_keys(&text[yaml]).iter().any(|(k, _)| k == "excalidraw-plugin"));
    marked || (name.contains(".excalidraw.") && Layout::parse(text).is_ok())
}

pub fn load(text: &str) -> Result<Loaded> {
    let layout = Layout::parse(text)?;
    let scene = layout.scene()?;
    // LZ-String decoding skips garbage instead of failing, so only a JSON parse catches corruption.
    serde_json::from_str::<Value>(&scene)?;
    let mut embedded = Vec::new();
    let mut links = Vec::new();
    for seg in &layout.segments {
        match seg.kind {
            Section::Embedded => embedded.extend(
                entries(&text[seg.body.clone()])
                    .filter_map(|(id, src)| parse_source(src).map(|source| Embed { id: id.to_owned(), source })),
            ),
            Section::Links => links.extend(
                entries(&text[seg.body.clone()])
                    .map(|(id, link)| ElementLink { id: id.to_owned(), link: link.to_owned() }),
            ),
            Section::Text => {}
        }
    }
    Ok(Loaded { scene, embedded, links })
}

/// Returns `None` when `scene_json` equals the stored scene and there is nothing new to embed.
pub fn save(original: &str, scene_json: &str, new_embeds: &[Embed]) -> Result<Option<Saved>> {
    let layout = Layout::parse(original)?;
    let stored = layout.scene()?;
    let incoming: Value = serde_json::from_str(scene_json)?;
    let known: HashSet<&str> = layout
        .segments
        .iter()
        .filter(|s| s.kind == Section::Embedded)
        .flat_map(|s| entries(&original[s.body.clone()]).map(|(id, _)| id))
        .collect();
    let fresh: Vec<&Embed> = new_embeds.iter().filter(|e| !known.contains(e.id.as_str())).collect();
    if fresh.is_empty() && same(&serde_json::from_str(&stored)?, &incoming) {
        return Ok(None);
    }
    render(&layout, &stored, scene_json, &incoming, &fresh).map(Some)
}

fn render(layout: &Layout, stored: &str, scene_json: &str, incoming: &Value, fresh: &[&Embed]) -> Result<Saved> {
    let original = layout.text;
    let renames = short_text_ids(incoming);
    let style = Style::of(stored);
    let json = reformat(scene_json, style.indent.as_deref(), &renames) + &style.trailer;
    let scene: Value = serde_json::from_str(&json)?;
    let body = if layout.compressed { compress(&json) } else { json.clone() };

    let mut out = String::with_capacity(original.len());
    out.push_str(&original[..layout.data.start]);
    out.push_str(&layout.data_sections(&scene, fresh));
    out.push_str(&original[layout.data.end..layout.body.start]);
    out.push_str(&body);
    out.push('\n');
    out.push_str(&original[layout.body.end..]);
    Ok(Saved { text: out, scene: (!renames.is_empty()).then_some(json) })
}

/// Saves a plain `.excalidraw` file in its existing JSON style; `None` when unchanged.
pub fn save_plain(original: &str, scene_json: &str) -> Result<Option<String>> {
    let incoming: Value = serde_json::from_str(scene_json)?;
    if serde_json::from_str::<Value>(original).is_ok_and(|v| same(&v, &incoming)) {
        return Ok(None);
    }
    let style = Style::of(original);
    Ok(Some(reformat(scene_json, style.indent.as_deref(), &HashMap::new()) + &style.trailer))
}

/// Frontmatter plus the drawing's text, for the index. The fence is never indexed.
pub fn index_text(text: &str) -> String {
    let mut out = frontmatter(text).map(|(all, _)| text[all].to_owned()).unwrap_or_default();
    let scene = Layout::parse(text).and_then(|l| l.scene()).ok();
    if let Some(scene) = scene.and_then(|s| serde_json::from_str::<Value>(&s).ok()) {
        for el in live_texts(&scene) {
            out.push('\n');
            out.push_str(text_of(el));
            out.push('\n');
        }
    }
    out
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Section {
    Text,
    Links,
    Embedded,
}

#[derive(Debug)]
struct Segment {
    kind: Section,
    /// The heading line without its newline, reused so `#` vs `##` survives.
    heading: Range<usize>,
    body: Range<usize>,
}

#[derive(Debug)]
struct Layout<'a> {
    text: &'a str,
    /// The data sections; empty at the insertion point when the file has none.
    data: Range<usize>,
    segments: Vec<Segment>,
    /// Whether a `%%` line already precedes the drawing heading.
    commented: bool,
    body: Range<usize>,
    compressed: bool,
}

struct Line<'a> {
    start: usize,
    end: usize,
    content: &'a str,
}

fn lines(text: &str) -> Vec<Line<'_>> {
    let mut pos = 0;
    text.split_inclusive('\n')
        .map(|l| {
            let start = pos;
            pos += l.len();
            Line { start, end: pos, content: l.trim_end_matches(['\n', '\r']) }
        })
        .collect()
}

fn heading(line: &str, name: &str) -> bool {
    let rest = line.trim_start_matches('#');
    let hashes = line.len() - rest.len();
    (1..=2).contains(&hashes) && rest.strip_prefix(' ').is_some_and(|r| r.trim_end() == name)
}

fn fence_kind(line: &str) -> Option<bool> {
    match line.strip_prefix("```")?.trim() {
        "compressed-json" => Some(true),
        "json" => Some(false),
        _ => None,
    }
}

impl<'a> Layout<'a> {
    fn parse(text: &'a str) -> Result<Self> {
        let ls = lines(text);
        let fm_end = frontmatter(text).map_or(0, |(all, _)| all.end);
        // The last heading-plus-fence pair wins, so a drawing quoted in the notes above it is ignored.
        let (h, compressed) = (0..ls.len().saturating_sub(1))
            .rev()
            .filter(|&i| ls[i].start >= fm_end && heading(ls[i].content, "Drawing"))
            .find_map(|i| fence_kind(ls[i + 1].content).map(|c| (i, c)))
            .ok_or_else(|| Error::Invalid("no Excalidraw drawing fence".into()))?;
        let open = h + 1;
        let close = (open + 1..ls.len())
            .find(|&i| ls[i].content == "```")
            .ok_or_else(|| Error::Invalid("unterminated Excalidraw drawing fence".into()))?;
        let commented = h > 0 && ls[h - 1].content == "%%" && ls[h - 1].start >= fm_end;
        let boundary = if commented { ls[h - 1].start } else { ls[h].start };

        let mut segments: Vec<Segment> = Vec::new();
        for l in ls.iter().filter(|l| l.start >= fm_end && l.end <= boundary) {
            let kind = [
                ("Text Elements", Section::Text),
                ("Element Links", Section::Links),
                ("Embedded Files", Section::Embedded),
            ]
            .into_iter()
            .find(|(name, _)| heading(l.content, name))
            .map(|(_, k)| k);
            if let Some(kind) = kind {
                if let Some(prev) = segments.last_mut() {
                    prev.body.end = l.start;
                }
                segments.push(Segment { kind, heading: l.start..l.start + l.content.len(), body: l.end..boundary });
            }
        }
        let data = segments.first().map_or(boundary..boundary, |s| s.heading.start..boundary);
        Ok(Layout { text, data, segments, commented, body: ls[open].end..ls[close].start, compressed })
    }

    fn scene(&self) -> Result<String> {
        let body = &self.text[self.body.clone()];
        if !self.compressed {
            return Ok(body.strip_suffix('\n').unwrap_or(body).to_owned());
        }
        let packed: String = body.chars().filter(|c| !c.is_whitespace()).collect();
        lz_str::decompress_from_base64(&packed)
            .and_then(|units| String::from_utf16(&units).ok())
            .ok_or_else(|| Error::Invalid("corrupt compressed Excalidraw data".into()))
    }

    /// Rebuilds the data sections in place: text and links come from the scene, embedded files
    /// keep their lines and gain `fresh`. Sections are added only when they have content.
    fn data_sections(&self, scene: &Value, fresh: &[&Embed]) -> String {
        let body = |k| self.segments.iter().find(|s| s.kind == k).map_or("", |s| &self.text[s.body.clone()]);
        let texts = text_section(scene, &block_ids(body(Section::Text)));
        let links = links_section(scene, &entries(body(Section::Links)).map(|(id, _)| id).collect::<Vec<_>>());
        let added: String = fresh.iter().map(|e| format!("{}: {}\n\n", e.id, source_line(&e.source))).collect();
        let find = |k| self.segments.iter().find(|s| s.kind == k).map(|s| &self.text[s.heading.clone()]);
        let has_text = find(Section::Text).is_some();
        let has_links = find(Section::Links).is_some();
        let has_embedded = find(Section::Embedded).is_some();

        let mut out = String::new();
        // Every written layout starts with a text section, even an empty one, as the plugin's does.
        if !has_text && (!texts.is_empty() || !links.is_empty() || !added.is_empty()) {
            out.push_str("## Text Elements\n");
            out.push_str(&texts);
            if !has_links && !links.is_empty() {
                out.push_str("## Element Links\n");
                out.push_str(&links);
            }
        }
        for seg in &self.segments {
            let head = &self.text[seg.heading.clone()];
            match seg.kind {
                Section::Text => {
                    out.push_str(head);
                    out.push('\n');
                    out.push_str(&texts);
                    if !has_links && !links.is_empty() {
                        out.push_str("## Element Links\n");
                        out.push_str(&links);
                    }
                }
                Section::Links if !links.is_empty() => {
                    out.push_str(head);
                    out.push('\n');
                    out.push_str(&links);
                }
                Section::Links => {}
                Section::Embedded => {
                    let body = &self.text[seg.body.clone()];
                    out.push_str(&self.text[seg.heading.start..seg.body.end]);
                    if !added.is_empty() && !body.is_empty() && !body.ends_with("\n\n") {
                        out.push('\n');
                    }
                    out.push_str(&added);
                }
            }
        }
        if !has_embedded && !added.is_empty() {
            out.push_str("## Embedded Files\n");
            out.push_str(&added);
        }
        if self.segments.is_empty() && !out.is_empty() {
            // A minimal file gains the standard preamble, and the drawing is hidden behind `%%`
            // as in the full layout.
            out.insert_str(0, "# Excalidraw Data\n\n");
            if !self.commented {
                out.push_str("%%\n");
            }
        }
        out
    }
}

/// `id: value` lines of a data section.
fn entries(body: &str) -> impl Iterator<Item = (&str, &str)> {
    body.lines().filter_map(|l| l.trim_end_matches('\r').split_once(": "))
}

fn parse_source(src: &str) -> Option<EmbedSource> {
    let src = src.trim();
    if let Some(tex) = src.strip_prefix("$$").and_then(|s| s.strip_suffix("$$")) {
        return Some(EmbedSource::Latex { tex: tex.to_owned() });
    }
    let inner = src.strip_prefix("[[")?.strip_suffix("]]")?;
    let target = inner.split('|').next().unwrap_or(inner);
    if let Some((file, frag)) = target.split_once('#') {
        let page = frag.strip_prefix("page=").map(|p| p.chars().take_while(char::is_ascii_digit).collect::<String>());
        if let Some(Ok(page)) = page.map(|p| p.parse()) {
            return Some(EmbedSource::Pdf { target: file.to_owned(), page });
        }
    }
    Some(EmbedSource::Image { target: target.to_owned() })
}

fn source_line(src: &EmbedSource) -> String {
    match src {
        EmbedSource::Image { target } => format!("[[{target}]]"),
        EmbedSource::Pdf { target, page } => format!("[[{target}#page={page}]]"),
        EmbedSource::Latex { tex } => format!("$${tex}$$"),
    }
}

fn elements(scene: &Value) -> impl Iterator<Item = &Value> {
    scene.get("elements").and_then(Value::as_array).into_iter().flatten()
}

fn live(scene: &Value) -> impl Iterator<Item = &Value> {
    elements(scene).filter(|e| !e.get("isDeleted").and_then(Value::as_bool).unwrap_or(false))
}

fn live_texts(scene: &Value) -> impl Iterator<Item = &Value> {
    live(scene).filter(|e| e.get("type").and_then(Value::as_str) == Some("text"))
}

fn str_field<'v>(el: &'v Value, key: &str) -> Option<&'v str> {
    el.get(key).and_then(Value::as_str)
}

/// `rawText` keeps markdown links that `text` renders away; elements made outside the plugin
/// only have the latter.
fn text_of(el: &Value) -> &str {
    ["rawText", "originalText", "text"].iter().find_map(|k| str_field(el, k)).unwrap_or("")
}

/// The plugin lists entries in its own order, not the scene's z-order. Keeping the stored order
/// (`prior` ids) and appending new entries in scene order keeps unchanged sections byte-identical.
fn in_prior_order<'v>(mut rows: Vec<(&'v str, &'v str)>, prior: &[&str]) -> Vec<(&'v str, &'v str)> {
    rows.sort_by_key(|(id, _)| prior.iter().position(|p| p == id).unwrap_or(usize::MAX));
    rows
}

/// Ids of a stored text section: each block's last line ends in ` ^id`.
fn block_ids(body: &str) -> Vec<&str> {
    body.lines().filter_map(|l| l.trim_end_matches('\r').rsplit_once(" ^").map(|(_, id)| id)).collect()
}

fn text_section(scene: &Value, prior: &[&str]) -> String {
    let rows = live_texts(scene).map(|el| (str_field(el, "id").unwrap_or(""), text_of(el))).collect();
    in_prior_order(rows, prior).into_iter().map(|(id, text)| format!("{text} ^{id}\n\n")).collect()
}

fn links_section(scene: &Value, prior: &[&str]) -> String {
    let rows = live(scene)
        .filter_map(|el| Some((str_field(el, "id")?, str_field(el, "link").filter(|l| !l.is_empty())?)))
        .collect();
    in_prior_order(rows, prior).into_iter().map(|(id, link)| format!("{id}: {link}\n\n")).collect()
}

/// Maps every live text id longer than the block-reference limit to a free 8-character id.
fn short_text_ids(scene: &Value) -> HashMap<String, String> {
    let mut used: HashSet<String> = elements(scene).filter_map(|e| str_field(e, "id")).map(str::to_owned).collect();
    let mut renames = HashMap::new();
    for id in live_texts(scene).filter_map(|e| str_field(e, "id")) {
        if id.chars().count() <= TEXT_ID_LEN || renames.contains_key(id) {
            continue;
        }
        let prefix: String = id.chars().take(TEXT_ID_LEN).collect();
        let short = std::iter::once(prefix)
            .chain((0u32..).map(|n| crate::fsutil::hash(format!("{id}{n}").as_bytes())[..TEXT_ID_LEN].to_owned()))
            .find(|c| !used.contains(c))
            .unwrap_or_default();
        used.insert(short.clone());
        renames.insert(id.to_owned(), short);
    }
    renames
}

/// Structural equality where `1` and `1.0` are the same number, since the editor may re-encode
/// numbers without changing them.
fn same(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => x.as_f64() == y.as_f64(),
        (Value::Array(x), Value::Array(y)) => x.len() == y.len() && x.iter().zip(y).all(|(a, b)| same(a, b)),
        (Value::Object(x), Value::Object(y)) => {
            x.len() == y.len() && x.iter().all(|(k, v)| y.get(k).is_some_and(|w| same(v, w)))
        }
        _ => a == b,
    }
}

/// How the stored JSON is laid out, so a rewrite only differs where the scene did.
struct Style {
    /// `None` for compact JSON.
    indent: Option<String>,
    trailer: String,
}

impl Style {
    fn of(json: &str) -> Self {
        let trimmed = json.trim_end();
        let indent = trimmed
            .split_once('\n')
            .map(|(_, rest)| rest.chars().take_while(|c| *c == ' ' || *c == '\t').collect::<String>());
        Style { indent: indent.filter(|i| !i.is_empty()), trailer: json[trimmed.len()..].to_owned() }
    }
}

/// Re-lays out valid JSON in `JSON.stringify` style, keeping key order and number spelling,
/// which a parse and re-serialize through `serde_json::Value` would not. String values equal to
/// a renamed id are replaced, which covers `id`, `containerId`, `boundElements` and bindings
/// alike; ids are random, so a non-id string matching one does not happen in practice.
fn reformat(src: &str, indent: Option<&str>, renames: &HashMap<String, String>) -> String {
    let b = src.as_bytes();
    let mut out = String::with_capacity(src.len());
    let mut depth = 0usize;
    let mut opened = false;
    let newline = |out: &mut String, depth: usize| {
        if let Some(unit) = indent {
            out.push('\n');
            for _ in 0..depth {
                out.push_str(unit);
            }
        }
    };
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        if c.is_ascii_whitespace() {
            i += 1;
            continue;
        }
        if opened && c != b'}' && c != b']' {
            newline(&mut out, depth);
        }
        opened = false;
        match c {
            b'{' | b'[' => {
                out.push(char::from(c));
                depth += 1;
                opened = true;
                i += 1;
            }
            b'}' | b']' => {
                depth = depth.saturating_sub(1);
                if !matches!(out.as_bytes().last(), Some(b'{' | b'[')) {
                    newline(&mut out, depth);
                }
                out.push(char::from(c));
                i += 1;
            }
            b',' => {
                out.push(',');
                newline(&mut out, depth);
                i += 1;
            }
            b':' => {
                out.push(':');
                if indent.is_some() {
                    out.push(' ');
                }
                i += 1;
            }
            b'"' => {
                let mut j = i + 1;
                while j < b.len() && b[j] != b'"' {
                    j += if b[j] == b'\\' { 2 } else { 1 };
                }
                let end = (j + 1).min(b.len());
                let is_key = b[end..].iter().find(|c| !c.is_ascii_whitespace()) == Some(&b':');
                match renames.get(&src[i + 1..end.saturating_sub(1).max(i + 1)]) {
                    Some(new) if !is_key => {
                        out.push('"');
                        out.push_str(new);
                        out.push('"');
                    }
                    _ => out.push_str(&src[i..end]),
                }
                i = end;
            }
            _ => {
                let end = b[i..]
                    .iter()
                    .position(|c| matches!(c, b',' | b']' | b'}' | b':') || c.is_ascii_whitespace())
                    .map_or(b.len(), |p| i + p);
                out.push_str(&src[i..end]);
                i = end;
            }
        }
    }
    out
}

fn compress(json: &str) -> String {
    // lz-str pads with one `=` more than JavaScript's lz-string; re-pad so unchanged content
    // compresses to the plugin's exact bytes.
    let packed = lz_str::compress_to_base64(json);
    let core = packed.trim_end_matches('=');
    let padded = format!("{core}{}", "=".repeat((4 - core.len() % 4) % 4));
    let chars: Vec<char> = padded.chars().collect();
    chars.chunks(LINE_WIDTH).map(|c| c.iter().collect::<String>()).collect::<Vec<_>>().join("\n\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(name: &str) -> String {
        let path = format!("{}/../../fixtures/excalidraw/{name}", env!("CARGO_MANIFEST_DIR"));
        std::fs::read_to_string(&path).unwrap()
    }

    /// Turns a readable `json` fixture into the plugin's compressed form.
    fn compressed(text: &str) -> String {
        let l = Layout::parse(text).unwrap();
        assert!(!l.compressed);
        let open = l.body.start - "```json\n".len();
        format!("{}```compressed-json\n{}\n{}", &text[..open], compress(&l.scene().unwrap()), &text[l.body.end..])
    }

    /// Every variant: (file name, text).
    fn variants() -> Vec<(&'static str, String)> {
        vec![
            ("full.excalidraw.md", compressed(&fixture("full.excalidraw.md"))),
            ("links-embeds.excalidraw.md", fixture("links-embeds.excalidraw.md")),
            ("minimal.excalidraw.md", compressed(&fixture("minimal.excalidraw.md"))),
            ("no-frontmatter.excalidraw.md.md", compressed(&fixture("no-frontmatter.excalidraw.md.md"))),
        ]
    }

    fn edit(scene: &str, f: impl FnOnce(&mut Value)) -> (Value, String) {
        let mut v: Value = serde_json::from_str(scene).unwrap();
        f(&mut v);
        let s = serde_json::to_string(&v).unwrap();
        (v, s)
    }

    fn element<'v>(scene: &'v mut Value, id: &str) -> &'v mut Value {
        scene["elements"].as_array_mut().unwrap().iter_mut().find(|e| e["id"] == id).unwrap()
    }

    /// The bytes save must never touch: before the data sections, between them and the fence
    /// body, and after it.
    fn untouched(text: &str) -> (String, String, String) {
        let l = Layout::parse(text).unwrap();
        (text[..l.data.start].to_owned(), text[l.data.end..l.body.start].to_owned(), text[l.body.end..].to_owned())
    }

    fn section(text: &str, kind: Section) -> Option<&str> {
        let l = Layout::parse(text).unwrap();
        l.segments.iter().find(|s| s.kind == kind).map(|s| &text[s.body.clone()])
    }

    fn link_ids(body: &str) -> Vec<&str> {
        entries(body).map(|(id, _)| id).collect()
    }

    fn save_ok(original: &str, scene: &str, embeds: &[Embed]) -> Saved {
        save(original, scene, embeds).unwrap().unwrap()
    }

    #[test]
    fn detects_plugin_files() {
        for (name, text) in variants() {
            assert!(is_plugin_file(name, &text), "{name}");
            assert!(is_drawing_path(name), "{name}");
        }
        let fm = fixture("minimal.excalidraw.md");
        assert!(is_plugin_file("renamed.md", &fm));
        let bare = fixture("no-frontmatter.excalidraw.md.md");
        assert!(!is_plugin_file("renamed.md", &bare));
        assert!(!is_plugin_file("note.excalidraw.md", "# Just a note\n"));
        assert!(is_drawing_path("a/b.excalidraw"));
        assert!(!is_drawing_path("note.md"));
    }

    #[test]
    fn loads_every_variant() {
        for (name, text) in variants() {
            let loaded = load(&text).unwrap();
            let scene: Value = serde_json::from_str(&loaded.scene).unwrap();
            assert_eq!(scene["type"], "excalidraw", "{name}");
        }
        let loaded = load(&fixture("links-embeds.excalidraw.md")).unwrap();
        assert_eq!(
            loaded.embedded.iter().map(|e| e.source.clone()).collect::<Vec<_>>(),
            vec![
                EmbedSource::Image { target: "Attachments/photo one.png".into() },
                EmbedSource::Pdf { target: "Papers/paper.pdf".into(), page: 3 },
                EmbedSource::Latex { tex: "e^{i\\pi} + 1 = 0".into() },
            ]
        );
        assert_eq!(loaded.embedded[0].id, "1".repeat(40));
        assert_eq!(
            loaded.links,
            vec![
                ElementLink { id: "Lk2mN3oP".into(), link: "https://example.com/docs".into() },
                ElementLink { id: "boxCCCCCCCCCCCCCCCCCC".into(), link: "[[Other note]]".into() },
            ]
        );
    }

    #[test]
    fn compressed_fence_uses_plugin_line_layout() {
        let text = variants()[0].1.clone();
        let l = Layout::parse(&text).unwrap();
        let body = &text[l.body.clone()];
        let rows: Vec<&str> = body.trim_end().split("\n\n").collect();
        assert!(rows.len() > 1);
        assert!(rows[..rows.len() - 1].iter().all(|r| r.len() == LINE_WIDTH));
        assert!(rows.last().unwrap().len() <= LINE_WIDTH);
    }

    #[test]
    fn unchanged_scene_is_never_rewritten() {
        for (name, text) in variants() {
            let scene = load(&text).unwrap().scene;
            assert!(save(&text, &scene, &[]).unwrap().is_none(), "{name}");
            // Same scene, different key order and whitespace, as the editor might send it.
            let (_, reencoded) = edit(&scene, |_| {});
            assert!(save(&text, &reencoded, &[]).unwrap().is_none(), "{name}");
        }
        let text = fixture("links-embeds.excalidraw.md");
        let scene = load(&text).unwrap().scene;
        let known = Embed { id: "1".repeat(40), source: EmbedSource::Image { target: "elsewhere.png".into() } };
        assert!(save(&text, &scene, &[known]).unwrap().is_none());
    }

    #[test]
    fn regenerated_sections_match_the_stored_ones() {
        for (name, text) in variants() {
            let scene: Value = serde_json::from_str(&load(&text).unwrap().scene).unwrap();
            if let Some(stored) = section(&text, Section::Text) {
                assert_eq!(text_section(&scene, &block_ids(stored)), stored, "{name}");
            }
            if let Some(stored) = section(&text, Section::Links) {
                assert_eq!(links_section(&scene, &link_ids(stored)), stored, "{name}");
            }
        }
    }

    /// Rewrites the file from its own scene, bypassing the unchanged check.
    fn forced_rewrite(text: &str) -> String {
        let layout = Layout::parse(text).unwrap();
        let scene = layout.scene().unwrap();
        render(&layout, &scene, &scene, &serde_json::from_str(&scene).unwrap(), &[]).unwrap().text
    }

    #[test]
    fn rewriting_an_unchanged_scene_reproduces_the_file() {
        for (name, text) in variants() {
            assert_eq!(forced_rewrite(&text), text, "{name}");
        }
    }

    #[test]
    fn edited_text_round_trips() {
        for (name, text) in variants() {
            let scene = load(&text).unwrap().scene;
            let (modified, json) = edit(&scene, |v| {
                let el = &mut v["elements"].as_array_mut().unwrap()[0];
                el["x"] = serde_json::json!(el["x"].as_f64().unwrap() + 1.0);
                if el["type"] == "text" {
                    for k in ["text", "rawText", "originalText"] {
                        el[k] = "Changed [[Link]]".into();
                    }
                }
            });
            let saved = save_ok(&text, &json, &[]);
            assert!(saved.scene.is_none(), "{name}");
            let back = load(&saved.text).unwrap().scene;
            assert!(same(&serde_json::from_str(&back).unwrap(), &modified), "{name}");
            assert_eq!(untouched(&saved.text), untouched(&text), "{name}");
            assert_eq!(Style::of(&back).indent, Style::of(&scene).indent, "{name}");
            assert_eq!(Layout::parse(&saved.text).unwrap().compressed, Layout::parse(&text).unwrap().compressed);
            assert_eq!(
                section(&saved.text, Section::Text),
                section(&text, Section::Text).map(|s| text_section(&modified, &block_ids(s))).as_deref(),
                "{name}"
            );
        }
        let text = variants()[0].1.clone();
        let (_, json) = edit(&load(&text).unwrap().scene, |v| {
            for k in ["text", "rawText", "originalText"] {
                element(v, "Tx1aB2c3")[k] = "Bye".into();
            }
        });
        let saved = save_ok(&text, &json, &[]);
        assert_eq!(
            section(&saved.text, Section::Text).unwrap(),
            "Inside ^Bd9kL0pQ\n\nBye ^Tx1aB2c3\n\nLine one \nline two ^Ml4nR5sT\n\n"
        );
    }

    #[test]
    fn long_text_ids_are_shortened_everywhere() {
        let text = variants()[0].1.clone();
        let long = "abcdefghijklmnopqrstu";
        let clash = "Tx1aB2c3ZZZZZZZZZZZZZ";
        let (_, json) = edit(&load(&text).unwrap().scene, |v| {
            let els = v["elements"].as_array_mut().unwrap();
            let mut boxed = els[0].clone();
            boxed["id"] = "rectNEWNEWNEWNEWNEWNE".into();
            boxed["boundElements"] = serde_json::json!([{"type": "text", "id": long}]);
            let mut t = els[1].clone();
            t["id"] = long.into();
            t["containerId"] = "rectNEWNEWNEWNEWNEWNE".into();
            let mut free = els[2].clone();
            free["id"] = clash.into();
            els.extend([boxed, t, free]);
        });
        let saved = save_ok(&text, &json, &[]);
        let stored = saved.scene.clone().unwrap();
        assert_eq!(load(&saved.text).unwrap().scene, stored);
        assert!(!stored.contains(long) && !stored.contains(clash));
        let v: Value = serde_json::from_str(&stored).unwrap();
        let ids: Vec<&str> = elements(&v).filter_map(|e| str_field(e, "id")).collect();
        assert_eq!(ids.iter().collect::<HashSet<_>>().len(), ids.len());
        let bound = v["elements"][6]["boundElements"][0]["id"].as_str().unwrap();
        assert_eq!(bound, "abcdefgh");
        assert_eq!(v["elements"][7]["id"], "abcdefgh");
        assert_eq!(v["elements"][7]["containerId"], "rectNEWNEWNEWNEWNEWNE");
        let other = v["elements"][8]["id"].as_str().unwrap();
        assert_eq!(other.len(), TEXT_ID_LEN);
        assert_ne!(other, "Tx1aB2c3");
        let section = section(&saved.text, Section::Text).unwrap();
        assert!(section.contains("Inside ^abcdefgh\n\n"));
        assert!(section.contains(&format!(" ^{other}\n\n")));
        // Saving the adopted scene again is a no-op.
        assert!(save(&saved.text, &stored, &[]).unwrap().is_none());
    }

    #[test]
    fn minimal_file_stays_minimal() {
        let text = compressed(&fixture("minimal.excalidraw.md"));
        let (_, json) = edit(&load(&text).unwrap().scene, |v| {
            v["elements"][0]["x"] = 5.into();
        });
        let saved = save_ok(&text, &json, &[]);
        let l = Layout::parse(&saved.text).unwrap();
        assert!(l.segments.is_empty());
        assert_eq!(untouched(&saved.text), untouched(&text));
    }

    #[test]
    fn minimal_file_gains_sections_when_needed() {
        let text = compressed(&fixture("minimal.excalidraw.md"));
        let full = compressed(&fixture("full.excalidraw.md"));
        let donor = load(&full).unwrap().scene;
        let (_, json) = edit(&load(&text).unwrap().scene, |v| {
            let d: Value = serde_json::from_str(&donor).unwrap();
            let mut t = d["elements"][2].clone();
            t["link"] = "[[Target]]".into();
            v["elements"].as_array_mut().unwrap().push(t);
        });
        let saved = save_ok(&text, &json, &[]);
        let head = "# Excalidraw Data\n\n## Text Elements\nHello [[Note A]] ünïcode ^Tx1aB2c3\n\n\
                    ## Element Links\nTx1aB2c3: [[Target]]\n\n%%\n## Drawing\n```compressed-json\n";
        let at = text.find("## Drawing").unwrap();
        assert!(saved.text[at..].starts_with(head));
        assert_eq!(saved.text[..at], text[..at]);
        assert!(save(&saved.text, &json, &[]).unwrap().is_none());
    }

    #[test]
    fn links_follow_the_scene() {
        let text = fixture("links-embeds.excalidraw.md");
        let scene = load(&text).unwrap().scene;
        let (_, json) = edit(&scene, |v| element(v, "Lk2mN3oP")["link"] = Value::Null);
        let saved = save_ok(&text, &json, &[]);
        assert_eq!(section(&saved.text, Section::Links).unwrap(), "boxCCCCCCCCCCCCCCCCCC: [[Other note]]\n\n");
        let (_, json) = edit(&scene, |v| {
            element(v, "Lk2mN3oP")["link"] = Value::Null;
            element(v, "boxCCCCCCCCCCCCCCCCCC")["link"] = Value::Null;
        });
        let saved = save_ok(&text, &json, &[]);
        assert!(section(&saved.text, Section::Links).is_none());
        assert_eq!(section(&saved.text, Section::Embedded), section(&text, Section::Embedded));
        assert_eq!(untouched(&saved.text), untouched(&text));
    }

    #[test]
    fn new_embeds_are_listed() {
        let image = |id: &str| {
            serde_json::json!({"id": format!("img{id}"), "type": "image", "x": 0, "y": 0,
                "fileId": id, "isDeleted": false})
        };
        let new = Embed { id: "9".repeat(40), source: EmbedSource::Pdf { target: "Docs/new.pdf".into(), page: 2 } };
        let row = format!("{}: [[Docs/new.pdf#page=2]]\n\n", "9".repeat(40));

        let text = fixture("links-embeds.excalidraw.md");
        let (_, json) = edit(&load(&text).unwrap().scene, |v| {
            v["elements"].as_array_mut().unwrap().push(image(&"9".repeat(40)));
        });
        let saved = save_ok(&text, &json, std::slice::from_ref(&new));
        let before = section(&text, Section::Embedded).unwrap();
        assert_eq!(section(&saved.text, Section::Embedded).unwrap(), format!("{before}{row}"));
        assert!(load(&saved.text).unwrap().embedded.contains(&new));

        let text = variants()[0].1.clone();
        let (_, json) = edit(&load(&text).unwrap().scene, |v| {
            v["elements"].as_array_mut().unwrap().push(image(&"9".repeat(40)));
        });
        let saved = save_ok(&text, &json, std::slice::from_ref(&new));
        assert_eq!(section(&saved.text, Section::Embedded).unwrap(), row);
        assert!(saved.text.contains(&format!("{row}%%\n## Drawing")));
    }

    #[test]
    fn index_text_skips_the_fence() {
        let text = variants()[0].1.clone();
        let indexed = index_text(&text);
        assert!(indexed.starts_with("---\n\nexcalidraw-plugin: parsed"));
        assert!(indexed.contains("Hello [[Note A]] ünïcode"));
        assert!(indexed.contains("Inside"));
        assert!(!indexed.contains("Gone"));
        assert!(!indexed.contains("compressed-json") && !indexed.contains("Synthetic"));
        assert_eq!(index_text("plain"), "");
    }

    #[test]
    fn plain_files_keep_their_style() {
        let text = fixture("full.excalidraw.md");
        let scene = load(&text).unwrap().scene;
        assert!(save_plain(&scene, &scene).unwrap().is_none());
        let (modified, json) = edit(&scene, |v| v["appState"]["scrollX"] = 7.into());
        let saved = save_plain(&scene, &json).unwrap().unwrap();
        assert!(saved.contains("\n\t\"type\": \"excalidraw\""));
        assert!(same(&serde_json::from_str(&saved).unwrap(), &modified));
    }

    #[test]
    fn rejects_broken_files() {
        assert!(load("# Note\n").is_err());
        assert!(load("## Drawing\n```compressed-json\n!!!!\n```\n").is_err());
        assert!(load("## Drawing\n```json\n{}\n").is_err());
    }

    /// Round-trips every drawing in `BEDROCK_EXCALIDRAW_DIR` in memory. Prints counts only:
    /// the drawings are private.
    #[test]
    #[ignore]
    fn real_folder_round_trip() {
        let Ok(dir) = std::env::var("BEDROCK_EXCALIDRAW_DIR") else {
            return;
        };
        let mut paths: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().path())
            .filter(|p| p.extension().is_some_and(|e| e == "md"))
            .collect();
        paths.sort();
        let mut stats: HashMap<&str, usize> = HashMap::new();
        fn add(stats: &mut HashMap<&'static str, usize>, k: &'static str, n: usize) {
            *stats.entry(k).or_default() += n;
        }
        for (n, path) in paths.iter().enumerate() {
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            let text = std::fs::read_to_string(path).unwrap();
            if !is_plugin_file(&name, &text) {
                add(&mut stats, "skipped: not a plugin file", 1);
                continue;
            }
            add(&mut stats, "files", 1);
            let layout = Layout::parse(&text).unwrap();
            let loaded = load(&text).unwrap();
            let scene: Value = serde_json::from_str(&loaded.scene).unwrap();
            add(&mut stats, if layout.compressed { "fence compressed" } else { "fence json" }, 1);
            add(
                &mut stats,
                match Style::of(&loaded.scene).indent.as_deref() {
                    Some("\t") => "json tab-indented",
                    None => "json compact",
                    Some(_) => "json other indent",
                },
                1,
            );
            if layout.segments.is_empty() {
                add(&mut stats, "layout minimal", 1);
            }
            let rows = section(&text, Section::Embedded).map_or(0, |s| entries(s).count());
            assert_eq!(loaded.embedded.len(), rows, "file #{n}: unparsed embed line");
            add(&mut stats, "embeds", rows);
            add(&mut stats, "links", loaded.links.len());
            for el in elements(&scene) {
                add(&mut stats, "elements", 1);
                if el.get("isDeleted").and_then(Value::as_bool) == Some(true) {
                    add(&mut stats, "elements deleted", 1);
                }
            }
            for t in live_texts(&scene) {
                add(&mut stats, "live texts", 1);
                if str_field(t, "id").is_some_and(|i| i.len() != TEXT_ID_LEN) {
                    add(&mut stats, "live texts with id length != 8", 1);
                }
                if t.get("rawText").is_none() {
                    add(&mut stats, "live texts without rawText", 1);
                }
            }
            for link in &loaded.links {
                let kind =
                    elements(&scene).find(|e| str_field(e, "id") == Some(&link.id)).and_then(|e| str_field(e, "type"));
                let on = match kind {
                    Some("text") => "links on text",
                    Some("frame") => "links on frame",
                    Some("embeddable") => "links on embeddable",
                    _ => "links on other",
                };
                add(&mut stats, on, 1);
                if link.id.len() != TEXT_ID_LEN {
                    add(&mut stats, "links with id length != 8", 1);
                }
            }

            if let Some(stored) = section(&text, Section::Text) {
                let mine = text_section(&scene, &block_ids(stored));
                if text_section(&scene, &[]) != mine {
                    add(&mut stats, "text section not in scene order", 1);
                }
                if mine == stored {
                    add(&mut stats, "text section identical", 1);
                } else {
                    let trim = |s: &str| s.lines().map(str::trim_end).collect::<Vec<_>>().join("\n");
                    let why = if trim(&mine) == trim(stored) { "trailing whitespace only" } else { "content" };
                    println!(
                        "file #{n}: text section differs ({why}); stored {} bytes/{} lines, regenerated {} bytes/{} lines",
                        stored.len(),
                        stored.lines().count(),
                        mine.len(),
                        mine.lines().count()
                    );
                    let (s, m): (Vec<_>, Vec<_>) = (stored.lines().collect(), mine.lines().collect());
                    for (i, (a, b)) in s.iter().zip(&m).enumerate() {
                        if a != b {
                            println!(
                                "  first differing line {i}: stored len {} (trailing ws {}), regenerated len {} (trailing ws {})",
                                a.len(),
                                a.len() - a.trim_end().len(),
                                b.len(),
                                b.len() - b.trim_end().len()
                            );
                            break;
                        }
                    }
                    add(&mut stats, "text section differs", 1);
                }
            }
            if let Some(stored) = section(&text, Section::Links) {
                add(
                    &mut stats,
                    if links_section(&scene, &link_ids(stored)) == stored {
                        "links section identical"
                    } else {
                        "links section differs"
                    },
                    1,
                );
            }
            // `assert!` rather than `assert_eq!`: a failure must not print private content.
            assert!(forced_rewrite(&text) == text, "file #{n}: rewrite of the unchanged scene differs");

            assert!(save(&text, &loaded.scene, &[]).unwrap().is_none(), "file #{n}");
            let (modified, json) = edit(&loaded.scene, |v| match v["elements"].get_mut(0) {
                Some(el) => el["x"] = serde_json::json!(el["x"].as_f64().unwrap() + 1.0),
                None => v["appState"]["bedrockProbe"] = 1.into(),
            });
            let saved = save(&text, &json, &[]).unwrap().unwrap();
            let back: Value = serde_json::from_str(&load(&saved.text).unwrap().scene).unwrap();
            assert!(same(&back, &modified), "file #{n}");
            assert!(untouched(&saved.text) == untouched(&text), "file #{n}: bytes outside the rewrite changed");
            if saved.scene.is_some() {
                add(&mut stats, "save shortened ids", 1);
            }
            for kind in [Section::Text, Section::Links, Section::Embedded] {
                if section(&saved.text, kind) != section(&text, kind) {
                    println!("file #{n}: {kind:?} section changed by a geometry-only edit");
                }
            }
        }
        let mut keys: Vec<_> = stats.into_iter().collect();
        keys.sort();
        for (k, v) in keys {
            println!("{k}: {v}");
        }
    }
}
