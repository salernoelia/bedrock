//! Property edits that touch only the lines of the edited key.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use specta::Type;

use crate::extract::{frontmatter, top_level_keys};

/// A replacement in UTF-16 code units, the editor's coordinate system.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct TextEdit {
    pub from: u32,
    pub to: u32,
    pub insert: String,
    /// The frontmatter block in the edited text, so the editor hides it in the same update.
    pub frontmatter: Option<(u32, u32)>,
}

pub fn utf16_offset(text: &str, byte: usize) -> u32 {
    text[..byte].encode_utf16().count() as u32
}

/// Byte edit `(from, to, insert)` applied to `text`.
pub fn apply(text: &str, from: usize, to: usize, insert: &str) -> String {
    format!("{}{}{}", &text[..from], insert, &text[to..])
}

fn is_empty(v: &Value) -> bool {
    match v {
        Value::Null => true,
        Value::String(s) => s.trim().is_empty(),
        Value::Array(a) => a.iter().all(is_empty),
        _ => false,
    }
}

/// Sets `key` to `value` (empty value removes the key), returning the byte edit, or `None` when nothing changes.
pub fn set_prop(text: &str, key: &str, value: &Value) -> Option<(usize, usize, String)> {
    set_prop_nl(text, key, value, if text.contains("\r\n") { "\r\n" } else { "\n" })
}

fn set_prop_nl(text: &str, key: &str, value: &Value, nl: &str) -> Option<(usize, usize, String)> {
    let rendered = if is_empty(value) { String::new() } else { render(key, value, nl) };
    match frontmatter(text) {
        None => {
            if rendered.is_empty() {
                return None;
            }
            let at = if text.starts_with('\u{feff}') { 3 } else { 0 };
            Some((at, at, format!("---{nl}{rendered}---{nl}")))
        }
        Some((block, yaml)) => {
            let keys = top_level_keys(&text[yaml.clone()]);
            let found = keys.iter().find(|(k, _)| k == key);
            let (from, to) = match found {
                Some((_, r)) => (yaml.start + r.start, yaml.start + r.end),
                None if rendered.is_empty() => return None,
                None => (yaml.end, yaml.end),
            };
            let old = &text[from..to];
            // A last line without newline before `---` cannot happen; the closing delimiter needs its own line.
            if old == rendered {
                return None;
            }
            let remaining_yaml = format!("{}{}{}", &text[yaml.start..from], rendered, &text[to..yaml.end]);
            if remaining_yaml.trim().is_empty() {
                return Some((block.start, block.end, String::new()));
            }
            Some((from, to, rendered))
        }
    }
}

/// UTF-16 edit for the editor.
pub fn set_prop_edit(text: &str, key: &str, value: &Value) -> Option<TextEdit> {
    set_prop(text, key, value).map(|(from, to, insert)| {
        let after = format!("{}{insert}{}", &text[..from], &text[to..]);
        let frontmatter =
            frontmatter(&after).map(|(block, _)| (utf16_offset(&after, block.start), utf16_offset(&after, block.end)));
        TextEdit { from: utf16_offset(text, from), to: utf16_offset(text, to), insert, frontmatter }
    })
}

fn render(key: &str, value: &Value, nl: &str) -> String {
    let k = scalar(key);
    match value {
        Value::Array(items) => {
            let mut s = format!("{k}:{nl}");
            for item in items.iter().filter(|v| !is_empty(v)) {
                s.push_str(&format!("  - {}{nl}", render_scalar(item)));
            }
            s
        }
        v => format!("{k}: {}{nl}", render_scalar(v)),
    }
}

fn render_scalar(v: &Value) -> String {
    match v {
        Value::String(s) => scalar(s),
        Value::Number(n) => n.to_string(),
        Value::Bool(b) => b.to_string(),
        other => other.to_string(),
    }
}

/// Plain when YAML reads it back as the same string, double-quoted otherwise.
fn scalar(s: &str) -> String {
    let special_start = s.starts_with(|c: char| "-?:,[]{}#&*!|>'\"%@`".contains(c) || c.is_whitespace());
    let ambiguous =
        matches!(s.to_ascii_lowercase().as_str(), "true" | "false" | "yes" | "no" | "null" | "~" | "on" | "off")
            || s.parse::<f64>().is_ok();
    let needs = s.is_empty()
        || special_start
        || s.ends_with(char::is_whitespace)
        || s.contains(": ")
        || s.contains(" #")
        || s.contains('\n')
        || ambiguous;
    if !needs {
        return s.to_owned();
    }
    let escaped = s.replace('\\', "\\\\").replace('"', "\\\"").replace('\n', "\\n");
    format!("\"{escaped}\"")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn run(text: &str, key: &str, v: Value) -> String {
        match set_prop(text, key, &v) {
            Some((f, t, i)) => apply(text, f, t, &i),
            None => text.to_owned(),
        }
    }

    #[test]
    fn untouched_until_value() {
        assert_eq!(run("body\n", "tags", json!([])), "body\n");
        assert_eq!(run("body\n", "tags", json!(["a"])), "---\ntags:\n  - a\n---\nbody\n");
    }

    #[test]
    fn edits_only_its_lines() {
        let t = "---\n# keep\nz: 1 # c\ntags: [a]\nunknown: {x: 1}\n---\nbody";
        assert_eq!(
            run(t, "tags", json!(["a", "b"])),
            "---\n# keep\nz: 1 # c\ntags:\n  - a\n  - b\nunknown: {x: 1}\n---\nbody"
        );
    }

    #[test]
    fn clearing_removes_key_and_block() {
        let t = "---\ntags:\n  - a\n---\nbody";
        assert_eq!(run(t, "tags", json!([])), "body");
        let t2 = "---\na: 1\ntags:\n  - a\n---\nbody";
        assert_eq!(run(t2, "tags", json!(null)), "---\na: 1\n---\nbody");
    }

    #[test]
    fn appends_new_key_and_quotes() {
        let t = "---\na: 1\n---\n";
        assert_eq!(run(t, "title", json!("x: y")), "---\na: 1\ntitle: \"x: y\"\n---\n");
        assert_eq!(run(t, "n", json!("42")), "---\na: 1\nn: \"42\"\n---\n");
        assert_eq!(run(t, "done", json!(true)), "---\na: 1\ndone: true\n---\n");
    }

    #[test]
    fn round_trips_through_reader() {
        for s in ["x: y", "#tag", "yes", "a \"q\"", "  pad", "1.5", "ünï", "a #b"] {
            let t = run("", "k", json!(s));
            let props = crate::extract::extract(&t).props;
            assert_eq!(props[0].value, json!(s), "{t}");
        }
    }

    #[test]
    fn utf16_offsets() {
        let t = "---\na: é😀\n---\n";
        let e = super::set_prop_edit(t, "b", &json!("x")).unwrap();
        assert_eq!(e.from as usize, "---\na: é😀\n".encode_utf16().count());
    }
}

/// Moves a line of only tags at the very top of the body (first non-blank line after the frontmatter)
/// into the `tags` property, so tags written Obsidian's old way show up as properties.
/// Returns `None` when there is nothing to move. Everything else stays byte-identical.
pub fn lift_leading_tags(text: &str) -> Option<String> {
    use crate::extract::{prop_list, top_level_keys, valid_tag};

    let block = frontmatter(text);
    let body_start = block.as_ref().map_or(usize::from(text.starts_with('\u{feff}')) * 3, |(b, _)| b.end);
    let mut pos = body_start;
    let mut line_range = None;
    for line in text[body_start..].split_inclusive('\n') {
        if line.trim().is_empty() {
            pos += line.len();
            continue;
        }
        line_range = Some(pos..pos + line.len());
        break;
    }
    let range = line_range?;
    let tokens: Vec<&str> = text[range.clone()].split_whitespace().collect();
    let tags: Vec<&str> = tokens.iter().filter_map(|t| t.strip_prefix('#')).collect();
    if tags.is_empty() || tags.len() != tokens.len() || !tags.iter().all(|t| valid_tag(t)) {
        return None;
    }

    // Drop the tag line and one blank line right after it, so the body starts where the text starts.
    let mut end = range.end;
    if let Some(next) = text[end..].split_inclusive('\n').next()
        && next.trim().is_empty()
        && next.ends_with('\n')
    {
        end += next.len();
    }
    let without = format!("{}{}", &text[..range.start], &text[end..]);

    let (key, mut existing) = match &block {
        Some((_, yaml)) => {
            let props = crate::extract::parse_props(&text[yaml.clone()]);
            let keys = top_level_keys(&text[yaml.clone()]);
            let key = if keys.iter().any(|(k, _)| k == "tags") || !keys.iter().any(|(k, _)| k == "tag") {
                "tags"
            } else {
                "tag"
            };
            (
                key,
                prop_list(&props, &[key]).into_iter().map(|t| t.trim_start_matches('#').to_owned()).collect::<Vec<_>>(),
            )
        }
        None => ("tags", Vec::new()),
    };
    for t in tags {
        if !existing.iter().any(|e| e.eq_ignore_ascii_case(t)) {
            existing.push(t.to_owned());
        }
    }
    let value = Value::Array(existing.into_iter().map(Value::String).collect());
    let nl = if text.contains("\r\n") { "\r\n" } else { "\n" };
    match set_prop_nl(&without, key, &value, nl) {
        Some((from, to, insert)) => Some(apply(&without, from, to, &insert)),
        // The tags were all present already: removing the duplicate line is the whole change.
        None => Some(without),
    }
}

#[cfg(test)]
mod lift_tests {
    use super::lift_leading_tags as lift;
    use crate::extract::extract;

    #[test]
    fn plain_file_gets_frontmatter() {
        assert_eq!(
            lift("#computer-science/android\n\nAndroid Debug Bridge…\n").as_deref(),
            Some("---\ntags:\n  - computer-science/android\n---\nAndroid Debug Bridge…\n")
        );
    }

    /// The editor hides the block in the same update as the edit, so it must know the new range.
    #[test]
    fn edits_carry_the_resulting_frontmatter() {
        let e = super::set_prop_edit("body\n", "tags", &serde_json::json!(["a"])).unwrap();
        let after = format!("{}body\n", e.insert);
        assert_eq!(e.frontmatter, Some((0, after.find("body").unwrap() as u32)));
        let gone = super::set_prop_edit("---\ntags: [a]\n---\nbody\n", "tags", &serde_json::json!([])).unwrap();
        assert_eq!(gone.frontmatter, None);
    }

    #[test]
    fn several_tags_on_one_line() {
        assert_eq!(lift("#a #b/c  #d\nbody").as_deref(), Some("---\ntags:\n  - a\n  - b/c\n  - d\n---\nbody"));
    }

    #[test]
    fn merges_with_existing_tags_and_keeps_other_keys() {
        let t = "---\n# comment\naliases: [X]\ntags: [old]\nunknown: {a: 1}\n---\n#new #old\n\nText\n";
        assert_eq!(
            lift(t).as_deref(),
            Some("---\n# comment\naliases: [X]\ntags:\n  - old\n  - new\nunknown: {a: 1}\n---\nText\n")
        );
    }

    #[test]
    fn tag_after_blank_lines_below_frontmatter() {
        let t = "---\ntitle: T\n---\n\n#x\nbody\n";
        assert_eq!(lift(t).as_deref(), Some("---\ntitle: T\ntags:\n  - x\n---\n\nbody\n"));
    }

    #[test]
    fn only_duplicates_removes_the_line() {
        assert_eq!(lift("---\ntags:\n  - a\n---\n#A\n\nbody").as_deref(), Some("---\ntags:\n  - a\n---\nbody"));
    }

    #[test]
    fn leaves_everything_else_alone() {
        for t in [
            "",
            "body only\n",
            "# Heading\n",
            "#tag and words\n",
            "Words #tag\n",
            "#123\n",
            "```\n#tag\n```\n",
            "---\ntags: [a]\n---\nText first\n#later\n",
            "  \n\n",
            "#/bad\n",
        ] {
            assert_eq!(lift(t), None, "{t:?}");
        }
    }

    #[test]
    fn crlf_and_bom_are_kept() {
        assert_eq!(lift("\u{feff}#a\r\nbody\r\n").as_deref(), Some("\u{feff}---\r\ntags:\r\n  - a\r\n---\r\nbody\r\n"));
    }

    #[test]
    fn singular_tag_key_is_used_when_present() {
        assert_eq!(lift("---\ntag: one\n---\n#two\n").as_deref(), Some("---\ntag:\n  - one\n  - two\n---\n"));
    }

    #[test]
    fn idempotent_and_tags_survive() {
        let inputs = ["#a\nbody", "---\nx: 1\n---\n#b #c\n\nmore #inline\n", "\u{feff}#a\r\n\r\nbody"];
        for t in inputs {
            let before = extract(t).tags;
            let once = lift(t).unwrap();
            assert_eq!(lift(&once), None, "{once:?}");
            let mut after = extract(&once).tags;
            let mut b = before.clone();
            after.sort();
            b.sort();
            assert_eq!(after, b, "tags must survive in {once:?}");
        }
    }

    #[test]
    fn last_line_without_newline() {
        assert_eq!(lift("#only").as_deref(), Some("---\ntags:\n  - only\n---\n"));
    }
}
