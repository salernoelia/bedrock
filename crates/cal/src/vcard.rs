//! Contacts read from, and field edits applied to, a parsed vCard (3.0 or 4.0). Edits touch only
//! the properties they name; PHOTO, X- properties and everything else stay byte for byte.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::Error;
use crate::content::{self, Component, Document, Node, Property};
use crate::time;

/// The structured name (`N`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct Name {
    pub family: String,
    pub given: String,
    pub additional: String,
    pub prefix: String,
    pub suffix: String,
}

/// An email or phone number with its `TYPE`s, lowercased (`home`, `work`, `cell`, `pref`, ...).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct TypedValue {
    pub value: String,
    pub types: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct Address {
    pub types: Vec<String>,
    pub po_box: String,
    pub extended: String,
    pub street: String,
    pub locality: String,
    pub region: String,
    pub postal_code: String,
    pub country: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct Birthday {
    /// `None` when the year is unknown.
    pub year: Option<i32>,
    pub month: u32,
    pub day: u32,
}

/// A row of the contact list, read from derived columns only.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, specta::Type)]
pub struct ContactSummary {
    pub href: String,
    pub uid: String,
    pub book: String,
    pub full_name: String,
    pub org: Option<String>,
    pub emails: Vec<String>,
    pub phones: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, specta::Type)]
pub struct Contact {
    pub href: String,
    pub uid: String,
    pub book: String,
    pub full_name: String,
    pub name: Name,
    pub org: Option<String>,
    pub title: Option<String>,
    pub emails: Vec<TypedValue>,
    pub phones: Vec<TypedValue>,
    pub addresses: Vec<Address>,
    pub birthday: Option<Birthday>,
    pub url: Option<String>,
    pub note: Option<String>,
    /// The photo is kept as it is; it is never decoded or rewritten.
    pub has_photo: bool,
    /// `CATEGORIES`, which Nextcloud shows as contact groups.
    pub groups: Vec<String>,
}

/// Field edits; an empty string clears a text field, an empty list removes every value.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, specta::Type)]
#[serde(tag = "field", content = "value", rename_all = "camelCase")]
pub enum ContactField {
    /// Sets `FN` and derives `N` from it, keeping the name's prefix and suffix.
    FullName(String),
    Name(Name),
    Org(String),
    Title(String),
    Emails(Vec<TypedValue>),
    Phones(Vec<TypedValue>),
    Addresses(Vec<Address>),
    Birthday(Option<Birthday>),
    Url(String),
    Note(String),
    Groups(Vec<String>),
}

/// Values kept in `contact` columns for listing and search.
#[derive(Debug, Default)]
pub struct Derived {
    pub uid: String,
    pub full_name: String,
    pub org: Option<String>,
    pub emails: Vec<String>,
    pub phones: Vec<String>,
    pub is_group: bool,
    pub categories: Vec<String>,
    /// UIDs listed by a group card.
    pub members: Vec<String>,
}

pub fn card(doc: &Document) -> Option<&Component> {
    doc.root("VCARD")
}

fn text(card: &Component, name: &str) -> Option<String> {
    card.prop(name).map(Property::text_value).filter(|t| !t.trim().is_empty())
}

fn is_v4(card: &Component) -> bool {
    card.prop("VERSION").is_some_and(|v| v.value().trim().starts_with('4'))
}

fn name(card: &Component) -> Name {
    let parts = card.prop("N").map(|n| content::split(n.value(), ';')).unwrap_or_default();
    let part = |i: usize| parts.get(i).cloned().unwrap_or_default();
    Name { family: part(0), given: part(1), additional: part(2), prefix: part(3), suffix: part(4) }
}

fn compose(n: &Name) -> String {
    [&n.prefix, &n.given, &n.additional, &n.family, &n.suffix]
        .into_iter()
        .filter(|p| !p.is_empty())
        .cloned()
        .collect::<Vec<_>>()
        .join(" ")
}

fn org(card: &Component) -> Option<String> {
    card.prop("ORG").and_then(|o| content::split(o.value(), ';').into_iter().next()).filter(|o| !o.trim().is_empty())
}

fn types(p: &Property) -> Vec<String> {
    p.param_values("TYPE").into_iter().map(|t| t.to_lowercase()).filter(|t| t != "internet").collect()
}

fn email(p: &Property) -> Option<TypedValue> {
    Some(TypedValue { value: p.text_value().trim().to_owned(), types: types(p) }).filter(|e| !e.value.is_empty())
}

fn phone(p: &Property) -> Option<TypedValue> {
    let value = p.text_value();
    // vCard 4.0 writes numbers as `tel:` URIs.
    let value = value.trim().strip_prefix("tel:").unwrap_or(value.trim()).to_owned();
    Some(TypedValue { value, types: types(p) }).filter(|t| !t.value.is_empty())
}

fn address(p: &Property) -> Option<Address> {
    let parts = content::split(p.value(), ';');
    let part = |i: usize| parts.get(i).cloned().unwrap_or_default();
    let a = Address {
        types: types(p),
        po_box: part(0),
        extended: part(1),
        street: part(2),
        locality: part(3),
        region: part(4),
        postal_code: part(5),
        country: part(6),
    };
    let fields = [&a.po_box, &a.extended, &a.street, &a.locality, &a.region, &a.postal_code, &a.country];
    fields.iter().any(|f| !f.trim().is_empty()).then_some(a)
}

/// `YYYY-MM-DD`, `YYYYMMDD`, `--MMDD`, `--MM-DD`, with any time part ignored. Apple marks an
/// unknown year with `X-APPLE-OMIT-YEAR`.
fn birthday(card: &Component) -> Option<Birthday> {
    let p = card.prop("BDAY")?;
    let value = p.value().trim();
    let date = value.split('T').next()?;
    let (year, rest) = match date.strip_prefix("--") {
        Some(rest) => (None, rest.replace('-', "")),
        None => {
            let digits = date.replace('-', "");
            (Some(digits.get(..4)?.parse::<i32>().ok()?), digits.get(4..)?.to_owned())
        }
    };
    let omitted = p.param("X-APPLE-OMIT-YEAR").and_then(|y| y.parse::<i32>().ok());
    let year = year.filter(|y| Some(*y) != omitted);
    let month = rest.get(..2)?.parse().ok()?;
    let day = rest.get(2..4)?.parse().ok()?;
    Some(Birthday { year, month, day })
}

fn categories(card: &Component) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for c in card.props("CATEGORIES").flat_map(|p| content::split(p.value(), ',')) {
        let c = c.trim().to_owned();
        if !c.is_empty() && !out.contains(&c) {
            out.push(c);
        }
    }
    out
}

fn is_group(card: &Component) -> bool {
    card.prop("KIND")
        .or_else(|| card.prop("X-ADDRESSBOOKSERVER-KIND"))
        .is_some_and(|k| k.value().trim().eq_ignore_ascii_case("group"))
}

/// FN, else the composed N, else the organization, else the first email.
fn display_name(card: &Component) -> String {
    text(card, "FN")
        .or_else(|| Some(compose(&name(card))).filter(|n| !n.is_empty()))
        .or_else(|| org(card))
        .or_else(|| card.props("EMAIL").find_map(email).map(|e| e.value))
        .unwrap_or_default()
}

pub fn derive(doc: &Document) -> Option<Derived> {
    let card = card(doc)?;
    let members = card
        .props("MEMBER")
        .chain(card.props("X-ADDRESSBOOKSERVER-MEMBER"))
        .map(|m| {
            let v = m.value().trim();
            v.strip_prefix("urn:uuid:").unwrap_or(v).to_owned()
        })
        .collect();
    Some(Derived {
        uid: card.prop("UID").map(|u| u.text_value().trim().to_owned()).unwrap_or_default(),
        full_name: display_name(card),
        org: org(card),
        emails: card.props("EMAIL").filter_map(email).map(|e| e.value).collect(),
        phones: card.props("TEL").filter_map(phone).map(|t| t.value).collect(),
        is_group: is_group(card),
        categories: categories(card),
        members,
    })
}

pub fn contact(doc: &Document, href: &str, book: &str) -> Option<Contact> {
    let card = card(doc)?;
    Some(Contact {
        href: href.to_owned(),
        uid: card.prop("UID").map(|u| u.text_value().trim().to_owned()).unwrap_or_default(),
        book: book.to_owned(),
        full_name: display_name(card),
        name: name(card),
        org: org(card),
        title: text(card, "TITLE"),
        emails: card.props("EMAIL").filter_map(email).collect(),
        phones: card.props("TEL").filter_map(phone).collect(),
        addresses: card.props("ADR").filter_map(address).collect(),
        birthday: birthday(card),
        url: text(card, "URL"),
        note: text(card, "NOTE"),
        has_photo: card.props("PHOTO").any(|p| !p.value().trim().is_empty()),
        groups: categories(card),
    })
}

/// vCard 3.0, the version every CardDAV server and Apple accept.
pub fn new_card(uid: &str) -> Document {
    let mut card = Component::new("VCARD");
    card.push(Property::new("VERSION", "3.0"));
    card.push(Property::new("PRODID", "-//Bedrock//Bedrock//EN"));
    card.push(Property::text("UID", uid));
    card.push(Property::new("FN", ""));
    card.push(Property::new("N", ";;;;"));
    Document::new(card)
}

/// Applies field edits; `REV` is stamped only when something changed, so a no-op edit is byte-identical.
pub fn apply(doc: &mut Document, fields: &[ContactField], now: DateTime<Utc>) -> Result<(), Error> {
    let before = doc.serialize();
    let card = doc.root_mut("VCARD").ok_or_else(|| Error::Invalid("no VCARD".into()))?;
    for field in fields {
        apply_field(card, field);
    }
    if doc.serialize() != before
        && let Some(card) = doc.root_mut("VCARD")
    {
        card.set(Property::new("REV", &time::utc_stamp(now)));
    }
    Ok(())
}

fn set_text(card: &mut Component, name: &str, value: &str) {
    if text(card, name).unwrap_or_default() == value.trim() {
        return;
    }
    if value.trim().is_empty() { card.remove(name) } else { card.set_text(name, value.trim()) }
}

fn set_name(card: &mut Component, n: &Name) {
    if name(card) != *n {
        let parts = [&n.family, &n.given, &n.additional, &n.prefix, &n.suffix];
        card.set(Property::new("N", &content::join(&parts, ';')));
    }
}

fn apply_field(card: &mut Component, field: &ContactField) {
    let v4 = is_v4(card);
    match field {
        ContactField::FullName(full) => {
            if text(card, "FN").unwrap_or_default() == full.trim() {
                return;
            }
            card.set_text("FN", full.trim());
            let old = name(card);
            let mut words: Vec<&str> = full.split_whitespace().collect();
            // The kept prefix and suffix are not part of the given or family name.
            if !old.prefix.is_empty() && words.first() == Some(&old.prefix.as_str()) {
                words.remove(0);
            }
            if !old.suffix.is_empty() && words.last() == Some(&old.suffix.as_str()) {
                words.pop();
            }
            let (given, family, additional) = match words.as_slice() {
                [] => ("", "", String::new()),
                [one] => (*one, "", String::new()),
                [first, middle @ .., last] => (*first, *last, middle.join(" ")),
            };
            let n = Name { family: family.into(), given: given.into(), additional, ..old.clone() };
            if compose(&old) != compose(&n) {
                set_name(card, &n);
            }
        }
        ContactField::Name(n) => set_name(card, n),
        ContactField::Org(o) => {
            if org(card).unwrap_or_default() == o.trim() {
                return;
            }
            let mut parts = card.prop("ORG").map(|p| content::split(p.value(), ';')).unwrap_or_default();
            match parts.first_mut() {
                Some(first) => *first = o.trim().to_owned(),
                None => parts.push(o.trim().to_owned()),
            }
            // The department and further units stay.
            if parts.iter().all(|p| p.trim().is_empty()) {
                card.remove("ORG");
            } else {
                card.set(Property::new("ORG", &content::join(&parts, ';')));
            }
        }
        ContactField::Title(t) => set_text(card, "TITLE", t),
        ContactField::Note(n) => set_text(card, "NOTE", n),
        ContactField::Url(u) => {
            if text(card, "URL").unwrap_or_default() != u.trim() {
                if u.trim().is_empty() { card.remove("URL") } else { card.set(Property::new("URL", u.trim())) }
            }
        }
        ContactField::Emails(list) => {
            set_values(card, "EMAIL", list, email, |e| typed(Property::text("EMAIL", &e.value), &e.types))
        }
        ContactField::Phones(list) => {
            set_values(card, "TEL", list, phone, |t| typed(Property::text("TEL", &t.value), &t.types))
        }
        ContactField::Addresses(list) => set_values(card, "ADR", list, address, |a| {
            let parts = [&a.po_box, &a.extended, &a.street, &a.locality, &a.region, &a.postal_code, &a.country];
            typed(Property::new("ADR", &content::join(&parts, ';')), &a.types)
        }),
        ContactField::Birthday(b) => {
            if birthday(card) == *b {
                return;
            }
            match b {
                None => card.remove("BDAY"),
                Some(Birthday { year: Some(y), month, day }) if v4 => {
                    card.set(Property::new("BDAY", &format!("{y:04}{month:02}{day:02}")))
                }
                Some(Birthday { year: None, month, day }) if v4 => {
                    card.set(Property::new("BDAY", &format!("--{month:02}{day:02}")))
                }
                Some(Birthday { year: Some(y), month, day }) => {
                    card.set(Property::new("BDAY", &format!("{y:04}-{month:02}-{day:02}")))
                }
                // vCard 3.0 has no year-less date; this is the form Apple and Nextcloud use.
                Some(Birthday { year: None, month, day }) => card.set(
                    Property::new("BDAY", &format!("1604-{month:02}-{day:02}")).with_param("X-APPLE-OMIT-YEAR", "1604"),
                ),
            }
        }
        ContactField::Groups(groups) => {
            let wanted: Vec<String> = groups.iter().map(|g| g.trim().to_owned()).filter(|g| !g.is_empty()).collect();
            if categories(card) == wanted {
                return;
            }
            if wanted.is_empty() {
                card.remove("CATEGORIES")
            } else {
                card.set(Property::new("CATEGORIES", &content::join(&wanted, ',')))
            }
        }
    }
}

fn typed(mut p: Property, types: &[String]) -> Property {
    for t in types.iter().filter(|t| !t.trim().is_empty()) {
        p = p.add_param("TYPE", &t.trim().to_ascii_uppercase());
    }
    p
}

/// Makes the values of a repeatable property equal `wanted`: properties whose value is still
/// wanted keep their bytes, the rest (including empty placeholders) are removed with their Apple
/// group labels, and new values are inserted where the removed ones were.
fn set_values<T: PartialEq>(
    card: &mut Component,
    name: &str,
    wanted: &[T],
    read: impl Fn(&Property) -> Option<T>,
    build: impl Fn(&T) -> Property,
) {
    if card.props(name).filter_map(&read).collect::<Vec<T>>().iter().eq(wanted) {
        return;
    }
    let mut missing: Vec<&T> = wanted.iter().collect();
    let mut dropped_groups: Vec<String> = Vec::new();
    let mut insert_at = None;
    let mut kept = Vec::with_capacity(card.children.len());
    for node in std::mem::take(&mut card.children) {
        if let Node::Prop(p) = &node
            && p.is(name)
        {
            match read(p).and_then(|value| missing.iter().position(|w| **w == value)) {
                Some(i) => {
                    missing.remove(i);
                    kept.push(node);
                    insert_at = Some(kept.len());
                }
                None => {
                    dropped_groups.extend(p.group().map(str::to_owned));
                    insert_at.get_or_insert(kept.len());
                }
            }
            continue;
        }
        kept.push(node);
    }
    card.children = kept;
    let new: Vec<Node> = missing.into_iter().map(|w| Node::Prop(build(w))).collect();
    match insert_at {
        Some(at) => {
            card.children.splice(at..at, new);
        }
        None => new.into_iter().for_each(|n| {
            if let Node::Prop(p) = n {
                card.push(p);
            }
        }),
    }
    for group in dropped_groups {
        card.children.retain(|n| {
            !matches!(n, Node::Prop(p) if p.group().is_some_and(|g| g.eq_ignore_ascii_case(&group))
                && p.name().to_ascii_uppercase().contains(".X-"))
        });
    }
}
