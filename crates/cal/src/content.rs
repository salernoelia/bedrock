//! Lossless content lines, the syntax iCalendar (RFC 5545 §3.1) and vCard 3.0/4.0 (RFC 2426,
//! RFC 6350) share.
//!
//! Every line keeps its original folded text until it is changed, so untouched properties and
//! components (X- properties, VALARM, VTIMEZONE, PHOTO, anything unknown) are written back byte for byte.

/// One content line. `raw` is the original folded text with its line terminators; it is dropped
/// as soon as the line is modified and the line is then re-serialized and folded.
#[derive(Debug, Clone)]
pub struct Property {
    name: String,
    params: Vec<(String, String)>,
    value: String,
    raw: Option<String>,
}

#[derive(Debug, Clone)]
pub enum Node {
    Prop(Property),
    Comp(Component),
}

#[derive(Debug, Clone)]
pub struct Component {
    name: String,
    begin: Option<String>,
    end: Option<String>,
    pub children: Vec<Node>,
}

#[derive(Debug, Clone)]
pub struct Document {
    pub nodes: Vec<Node>,
    eol: &'static str,
}

impl Property {
    /// `value` is the raw, already escaped value; use [`Property::text`] for TEXT values.
    pub fn new(name: &str, value: &str) -> Self {
        Self { name: name.to_ascii_uppercase(), params: Vec::new(), value: value.to_owned(), raw: None }
    }

    pub fn text(name: &str, text: &str) -> Self {
        Self::new(name, &escape(text))
    }

    pub fn with_param(mut self, name: &str, value: &str) -> Self {
        self.set_param(name, Some(value));
        self
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    /// Compares the name without its vCard group (`item1.EMAIL` is an `EMAIL`).
    pub fn is(&self, name: &str) -> bool {
        self.base_name().eq_ignore_ascii_case(name)
    }

    fn base_name(&self) -> &str {
        self.name.rsplit_once('.').map_or(&self.name, |(_, n)| n)
    }

    /// The vCard group, e.g. `item1` in `item1.EMAIL`; Apple ties a label (`item1.X-ABLabel`) to it.
    pub fn group(&self) -> Option<&str> {
        self.name.rsplit_once('.').map(|(g, _)| g)
    }

    pub fn value(&self) -> &str {
        &self.value
    }

    pub fn text_value(&self) -> String {
        unescape(&self.value)
    }

    /// Parameter value with surrounding quotes removed.
    pub fn param(&self, name: &str) -> Option<&str> {
        self.params
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.strip_prefix('"').and_then(|v| v.strip_suffix('"')).unwrap_or(v))
    }

    /// Every value of a parameter that may repeat or hold a list (`TYPE=HOME;TYPE=pref`, `TYPE="cell,voice"`).
    pub fn param_values(&self, name: &str) -> Vec<String> {
        self.params
            .iter()
            .filter(|(k, _)| k.eq_ignore_ascii_case(name))
            .flat_map(|(_, v)| v.trim_matches('"').split(','))
            .map(|v| v.trim().to_owned())
            .filter(|v| !v.is_empty())
            .collect()
    }

    /// Appends a parameter even if one of that name exists, for repeated `TYPE` parameters.
    pub fn add_param(mut self, name: &str, value: &str) -> Self {
        self.params.push((name.to_ascii_uppercase(), value.to_owned()));
        self.raw = None;
        self
    }

    pub fn set_param(&mut self, name: &str, value: Option<&str>) {
        let pos = self.params.iter().position(|(k, _)| k.eq_ignore_ascii_case(name));
        let quoted = value.map(|v| if v.contains([':', ';', ',']) { format!("\"{v}\"") } else { v.to_owned() });
        match (pos, quoted) {
            (Some(i), Some(v)) => self.params[i].1 = v,
            (Some(i), None) => {
                self.params.remove(i);
            }
            (None, Some(v)) => self.params.push((name.to_ascii_uppercase(), v)),
            (None, None) => return,
        }
        self.raw = None;
    }

    fn same_content(&self, other: &Property) -> bool {
        self.name.eq_ignore_ascii_case(&other.name) && self.value == other.value && self.params == other.params
    }

    fn write(&self, out: &mut String, eol: &str) {
        if let Some(raw) = &self.raw {
            out.push_str(raw);
            return;
        }
        let mut line = self.name.clone();
        for (k, v) in &self.params {
            line.push(';');
            line.push_str(k);
            line.push('=');
            line.push_str(v);
        }
        line.push(':');
        line.push_str(&self.value);
        fold(&line, eol, out);
    }
}

impl Component {
    pub fn new(name: &str) -> Self {
        Self { name: name.to_ascii_uppercase(), begin: None, end: None, children: Vec::new() }
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn is(&self, name: &str) -> bool {
        self.name.eq_ignore_ascii_case(name)
    }

    pub fn props<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a Property> {
        self.children.iter().filter_map(move |n| match n {
            Node::Prop(p) if p.is(name) => Some(p),
            _ => None,
        })
    }

    pub fn prop(&self, name: &str) -> Option<&Property> {
        self.children.iter().find_map(|n| match n {
            Node::Prop(p) if p.is(name) => Some(p),
            _ => None,
        })
    }

    pub fn components(&self) -> impl Iterator<Item = &Component> {
        self.children.iter().filter_map(|n| match n {
            Node::Comp(c) => Some(c),
            _ => None,
        })
    }

    pub fn components_mut(&mut self) -> impl Iterator<Item = &mut Component> {
        self.children.iter_mut().filter_map(|n| match n {
            Node::Comp(c) => Some(c),
            _ => None,
        })
    }

    /// Replaces the first property of that name in place and drops the others. An identical
    /// value keeps the original bytes.
    pub fn set(&mut self, prop: Property) {
        let name = prop.name.clone();
        let Some(first) = self.children.iter().position(|n| matches!(n, Node::Prop(p) if p.is(&name))) else {
            self.push(prop);
            return;
        };
        if let Node::Prop(old) = &mut self.children[first]
            && !old.same_content(&prop)
        {
            *old = prop;
        }
        let mut i = 0;
        self.children.retain(|n| {
            let keep = i <= first || !matches!(n, Node::Prop(p) if p.is(&name));
            i += 1;
            keep
        });
    }

    pub fn set_text(&mut self, name: &str, text: &str) {
        self.set(Property::text(name, text));
    }

    /// Adds a property after the last property, before any sub-component.
    pub fn push(&mut self, prop: Property) {
        let at = self.children.iter().position(|n| matches!(n, Node::Comp(_))).unwrap_or(self.children.len());
        self.children.insert(at, Node::Prop(prop));
    }

    pub fn remove(&mut self, name: &str) {
        self.children.retain(|n| !matches!(n, Node::Prop(p) if p.is(name)));
    }

    pub fn remove_where(&mut self, name: &str, pred: impl Fn(&Property) -> bool) {
        self.children.retain(|n| !matches!(n, Node::Prop(p) if p.is(name) && pred(p)));
    }

    fn write(&self, out: &mut String, eol: &str) {
        match &self.begin {
            Some(raw) => out.push_str(raw),
            None => fold(&format!("BEGIN:{}", self.name), eol, out),
        }
        for child in &self.children {
            ensure_eol(out, eol);
            match child {
                Node::Prop(p) => p.write(out, eol),
                Node::Comp(c) => c.write(out, eol),
            }
        }
        ensure_eol(out, eol);
        match &self.end {
            Some(raw) => out.push_str(raw),
            None => fold(&format!("END:{}", self.name), eol, out),
        }
    }
}

impl Document {
    pub fn parse(text: &str) -> Self {
        let eol = match text.find('\n') {
            Some(i) if i > 0 && text.as_bytes()[i - 1] == b'\r' => "\r\n",
            Some(_) => "\n",
            None => "\r\n",
        };
        let mut stack: Vec<Component> = Vec::new();
        let mut nodes = Vec::new();
        for (raw, line) in logical_lines(text) {
            let prop = parse_line(&line, raw);
            if prop.is("BEGIN") {
                let mut comp = Component::new(&prop.value);
                comp.begin = prop.raw;
                stack.push(comp);
                continue;
            }
            if prop.is("END") && stack.last().is_some_and(|c| c.is(&prop.value)) {
                if let Some(mut comp) = stack.pop() {
                    comp.end = prop.raw;
                    attach(&mut stack, &mut nodes, Node::Comp(comp));
                }
                continue;
            }
            attach(&mut stack, &mut nodes, Node::Prop(prop));
        }
        // An unterminated component is closed on write rather than dropped.
        while let Some(comp) = stack.pop() {
            attach(&mut stack, &mut nodes, Node::Comp(comp));
        }
        Self { nodes, eol }
    }

    pub fn new(root: Component) -> Self {
        Self { nodes: vec![Node::Comp(root)], eol: "\r\n" }
    }

    /// The first top-level component of that name, `VCALENDAR` or `VCARD`.
    pub fn root(&self, name: &str) -> Option<&Component> {
        self.nodes.iter().find_map(|n| match n {
            Node::Comp(c) if c.is(name) => Some(c),
            _ => None,
        })
    }

    pub fn root_mut(&mut self, name: &str) -> Option<&mut Component> {
        self.nodes.iter_mut().find_map(|n| match n {
            Node::Comp(c) if c.is(name) => Some(c),
            _ => None,
        })
    }

    pub fn calendar(&self) -> Option<&Component> {
        self.root("VCALENDAR")
    }

    pub fn calendar_mut(&mut self) -> Option<&mut Component> {
        self.root_mut("VCALENDAR")
    }

    pub fn serialize(&self) -> String {
        let mut out = String::new();
        for node in &self.nodes {
            ensure_eol(&mut out, self.eol);
            match node {
                Node::Prop(p) => p.write(&mut out, self.eol),
                Node::Comp(c) => c.write(&mut out, self.eol),
            }
        }
        out
    }
}

fn attach(stack: &mut [Component], nodes: &mut Vec<Node>, node: Node) {
    match stack.last_mut() {
        Some(parent) => parent.children.push(node),
        None => nodes.push(node),
    }
}

/// Only the final line of a file may lack a terminator; anything written after it needs one.
fn ensure_eol(out: &mut String, eol: &str) {
    if !out.is_empty() && !out.ends_with('\n') {
        out.push_str(eol);
    }
}

/// Yields `(raw folded text, unfolded line)` pairs.
fn logical_lines(text: &str) -> Vec<(String, String)> {
    let mut lines: Vec<(String, String)> = Vec::new();
    for phys in text.split_inclusive('\n') {
        let content = phys.strip_suffix('\n').map(|l| l.strip_suffix('\r').unwrap_or(l)).unwrap_or(phys);
        match lines.last_mut() {
            Some((raw, line)) if content.starts_with([' ', '\t']) => {
                raw.push_str(phys);
                line.push_str(&content[1..]);
            }
            _ => lines.push((phys.to_owned(), content.to_owned())),
        }
    }
    lines
}

fn parse_line(line: &str, raw: String) -> Property {
    let unparsed =
        |raw: String| Property { name: String::new(), params: Vec::new(), value: String::new(), raw: Some(raw) };
    let Some(name_end) = line.find([';', ':']) else {
        return unparsed(raw);
    };
    let name = line[..name_end].to_owned();
    let mut params = Vec::new();
    let mut rest = &line[name_end..];
    while let Some(p) = rest.strip_prefix(';') {
        let Some(eq) = p.find('=') else {
            return unparsed(raw);
        };
        let key = p[..eq].to_owned();
        let mut quoted = false;
        let mut end = None;
        for (i, ch) in p[eq + 1..].char_indices() {
            match ch {
                '"' => quoted = !quoted,
                ';' | ':' if !quoted => {
                    end = Some(eq + 1 + i);
                    break;
                }
                _ => {}
            }
        }
        let Some(end) = end else {
            return unparsed(raw);
        };
        params.push((key, p[eq + 1..end].to_owned()));
        rest = &p[end..];
    }
    match rest.strip_prefix(':') {
        Some(value) => Property { name, params, value: value.to_owned(), raw: Some(raw) },
        None => unparsed(raw),
    }
}

/// Folds at 75 octets without splitting a UTF-8 sequence.
fn fold(line: &str, eol: &str, out: &mut String) {
    let mut start = 0;
    let mut limit = 75;
    while line.len() - start > limit {
        let mut cut = start + limit;
        while !line.is_char_boundary(cut) {
            cut -= 1;
        }
        out.push_str(&line[start..cut]);
        out.push_str(eol);
        out.push(' ');
        start = cut;
        limit = 74;
    }
    out.push_str(&line[start..]);
    out.push_str(eol);
}

pub fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            ';' => out.push_str("\\;"),
            ',' => out.push_str("\\,"),
            '\n' => out.push_str("\\n"),
            '\r' => {}
            c => out.push(c),
        }
    }
    out
}

pub fn unescape(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    let mut chars = value.chars();
    while let Some(ch) = chars.next() {
        if ch != '\\' {
            out.push(ch);
            continue;
        }
        match chars.next() {
            Some('n' | 'N') => out.push('\n'),
            Some(c) => out.push(c),
            None => out.push('\\'),
        }
    }
    out
}

/// Components of a structured value (`N`, `ADR`, `ORG`) or a list (`CATEGORIES`), split on
/// unescaped `sep` and unescaped.
pub fn split(value: &str, sep: char) -> Vec<String> {
    let mut parts = Vec::new();
    let mut start = 0;
    let mut escaped = false;
    for (i, ch) in value.char_indices() {
        match ch {
            _ if escaped => escaped = false,
            '\\' => escaped = true,
            c if c == sep => {
                parts.push(unescape(&value[start..i]));
                start = i + 1;
            }
            _ => {}
        }
    }
    parts.push(unescape(&value[start..]));
    parts
}

pub fn join<S: AsRef<str>>(parts: &[S], sep: char) -> String {
    parts.iter().map(|p| escape(p.as_ref())).collect::<Vec<_>>().join(&sep.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn groups_lists_and_structured_values() {
        let doc = Document::parse(
            "BEGIN:VCARD\r\nitem1.EMAIL;type=INTERNET;type=HOME;TYPE=\"pref,x\":a@b\r\nADR:;;1\\; Main St;Town\\, X;;;\r\nEND:VCARD\r\n",
        );
        let card = doc.root("vcard").unwrap();
        let email = card.prop("EMAIL").unwrap();
        assert_eq!((email.group(), email.name()), (Some("item1"), "item1.EMAIL"));
        assert_eq!(email.param_values("TYPE"), ["INTERNET", "HOME", "pref", "x"]);
        let adr = split(card.prop("ADR").unwrap().value(), ';');
        assert_eq!(adr, ["", "", "1; Main St", "Town, X", "", "", ""]);
        assert_eq!(join(&adr, ';'), card.prop("ADR").unwrap().value());
    }

    #[test]
    fn untouched_round_trip_is_byte_identical() {
        let text = "BEGIN:VCALENDAR\r\nX-ODD;A=\"x:y\";B=1:v\r\nDESCRIPTION:long \r\n line\r\nnot a line\r\n\r\nBEGIN:X-THING\r\nFOO:bar\r\nEND:X-THING\r\nEND:VCALENDAR";
        assert_eq!(Document::parse(text).serialize(), text);
    }

    #[test]
    fn folds_at_75_octets_on_char_boundaries() {
        let mut out = String::new();
        let line = format!("SUMMARY:{}", "é".repeat(60));
        fold(&line, "\r\n", &mut out);
        for l in out.split("\r\n") {
            assert!(l.len() <= 75, "{l}");
        }
        let doc = Document::parse(&format!("BEGIN:X\r\n{out}END:X\r\n"));
        let Some(Node::Comp(c)) = doc.nodes.first() else { panic!() };
        assert_eq!(c.prop("SUMMARY").unwrap().text_value(), "é".repeat(60));
    }

    #[test]
    fn params_and_escaping() {
        let doc =
            Document::parse("BEGIN:X\nATTENDEE;CN=\"Doe; J\";ROLE=REQ:mailto:j@x\nSUMMARY:a\\, b\\nc\\;\nEND:X\n");
        let Some(Node::Comp(c)) = doc.nodes.first() else { panic!() };
        let a = c.prop("attendee").unwrap();
        assert_eq!(a.param("cn"), Some("Doe; J"));
        assert_eq!(a.value(), "mailto:j@x");
        assert_eq!(c.prop("SUMMARY").unwrap().text_value(), "a, b\nc;");
        assert_eq!(escape("a, b\nc;\\"), "a\\, b\\nc\\;\\\\");
    }

    #[test]
    fn set_keeps_position_and_identical_bytes() {
        let text = "BEGIN:X\nsummary:same\nA:1\nA:2\nB:3\nEND:X\n";
        let mut doc = Document::parse(text);
        let Some(Node::Comp(c)) = doc.nodes.first_mut() else { panic!() };
        c.set_text("SUMMARY", "same");
        assert_eq!(doc.serialize(), text);
        let Some(Node::Comp(c)) = doc.nodes.first_mut() else { panic!() };
        c.set(Property::new("A", "9"));
        assert_eq!(doc.serialize(), "BEGIN:X\nsummary:same\nA:9\nB:3\nEND:X\n");
    }
}
