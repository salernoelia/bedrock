//! Address books and contacts in `cal.db`, beside the calendars and with the same queue.

use std::collections::HashSet;

use chrono::Utc;
use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};

use crate::content::Document;
use crate::store::{Kind, LIST_SEP, Store};
use crate::vcard::{self, Contact, ContactField, ContactSummary};
use crate::{Error, Result};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, specta::Type)]
pub struct AddressBook {
    pub href: String,
    pub name: String,
    pub visible: bool,
}

/// Derived columns of one contact row.
struct Row {
    summary: ContactSummary,
    is_group: bool,
    categories: Vec<String>,
    members: Vec<String>,
}

fn list(text: &str) -> Vec<String> {
    text.split(LIST_SEP).filter(|s| !s.is_empty()).map(str::to_owned).collect()
}

impl Store {
    pub fn address_books(&self) -> Result<Vec<AddressBook>> {
        let db = self.db();
        let mut stmt = db.prepare("SELECT href, name, visible FROM addressbook ORDER BY name")?;
        let rows = stmt.query_map([], |r| Ok(AddressBook { href: r.get(0)?, name: r.get(1)?, visible: r.get(2)? }))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Hidden books are kept in sync but left out of `contacts` and `groups`.
    pub fn set_book_visible(&self, book: &str, visible: bool) -> Result<()> {
        self.db().execute("UPDATE addressbook SET visible = ?2 WHERE href = ?1", params![book, visible])?;
        Ok(())
    }

    /// The chosen book while it is visible, else the first visible one.
    pub fn default_book(&self) -> Result<Option<String>> {
        let books = self.address_books()?;
        if let Some(href) = self.setting("default_book")?
            && books.iter().any(|b| b.href == href && b.visible)
        {
            return Ok(Some(href));
        }
        Ok(books.into_iter().find(|b| b.visible).map(|b| b.href))
    }

    pub fn set_default_book(&self, book: &str) -> Result<()> {
        self.set_setting("default_book", book)
    }

    /// Contacts of visible books sorted by name. Every word of `query` must occur, ignoring case,
    /// in the name, organization, an email or a phone number (digits only for numbers), so
    /// "leo gre" finds Leon Green. `group` keeps members of that group: the contact's
    /// `CATEGORIES` or a group card (`KIND:group`) listing it.
    pub fn contacts(&self, query: Option<&str>, group: Option<&str>) -> Result<Vec<ContactSummary>> {
        let rows = self.contact_rows()?;
        let group_members: HashSet<&str> = group
            .map(|g| {
                rows.iter()
                    .filter(|r| r.is_group && r.summary.full_name.eq_ignore_ascii_case(g))
                    .flat_map(|r| r.members.iter().map(|m| bare_uid(m)))
                    .collect()
            })
            .unwrap_or_default();
        let words: Vec<String> = query.unwrap_or_default().split_whitespace().map(str::to_lowercase).collect();
        let mut out: Vec<ContactSummary> = rows
            .iter()
            .filter(|r| !r.is_group)
            .filter(|r| {
                group.is_none_or(|g| {
                    r.categories.iter().any(|c| c.eq_ignore_ascii_case(g))
                        || group_members.contains(bare_uid(&r.summary.uid))
                })
            })
            .filter(|r| words.is_empty() || matches(&r.summary, &words))
            .map(|r| r.summary.clone())
            .collect();
        out.sort_by(|a, b| a.full_name.to_lowercase().cmp(&b.full_name.to_lowercase()).then(a.href.cmp(&b.href)));
        Ok(out)
    }

    /// Group names across visible books: categories and group cards, sorted, without duplicates.
    pub fn groups(&self) -> Result<Vec<String>> {
        let mut out: Vec<String> = Vec::new();
        for r in self.contact_rows()? {
            let names = if r.is_group { vec![r.summary.full_name] } else { r.categories };
            for name in names {
                if !name.is_empty() && !out.iter().any(|o| o.eq_ignore_ascii_case(&name)) {
                    out.push(name);
                }
            }
        }
        out.sort_by_key(|g| g.to_lowercase());
        Ok(out)
    }

    pub fn contact(&self, href: &str) -> Result<Contact> {
        let (book, vcf): (String, String) = self
            .db()
            .query_row("SELECT book, vcf FROM contact WHERE href = ?1", [href], |r| Ok((r.get(0)?, r.get(1)?)))
            .optional()?
            .ok_or_else(|| Error::NotFound(href.to_owned()))?;
        vcard::contact(&Document::parse(&vcf), href, &book).ok_or_else(|| Error::NotFound(href.to_owned()))
    }

    /// Creates a vCard 3.0 in `book`, else the default book. Returns its href.
    pub fn create_contact(&self, book: Option<&str>, fields: &[ContactField]) -> Result<String> {
        let book = match book {
            Some(b) => b.to_owned(),
            None => self.default_book()?.ok_or(Error::NoBook)?,
        };
        let uid = uuid::Uuid::new_v4().to_string();
        let href = format!("{}/{uid}.vcf", book.trim_end_matches('/'));
        let mut doc = vcard::new_card(&uid);
        vcard::apply(&mut doc, fields, Utc::now())?;
        self.create_item(Kind::Contacts, &href, &book, &doc.serialize())?;
        Ok(href)
    }

    /// Patches the named fields; every other property is kept as it is.
    pub fn update_contact(&self, href: &str, fields: &[ContactField]) -> Result<()> {
        let payload = serde_json::to_string(fields)?;
        self.edit_item(Kind::Contacts, href, &payload, |doc| vcard::apply(doc, fields, Utc::now()))
    }

    pub fn delete_contact(&self, href: &str) -> Result<()> {
        self.delete_item(Kind::Contacts, href)
    }

    fn contact_rows(&self) -> Result<Vec<Row>> {
        let db = self.db();
        let mut stmt = db.prepare(
            "SELECT c.href, c.uid, c.book, c.full_name, c.org, c.emails, c.phones, c.is_group, c.categories, c.members
             FROM contact c JOIN addressbook b ON b.href = c.book WHERE b.visible = 1",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok(Row {
                summary: ContactSummary {
                    href: r.get(0)?,
                    uid: r.get(1)?,
                    book: r.get(2)?,
                    full_name: r.get(3)?,
                    org: r.get(4)?,
                    emails: list(&r.get::<_, String>(5)?),
                    phones: list(&r.get::<_, String>(6)?),
                },
                is_group: r.get(7)?,
                categories: list(&r.get::<_, String>(8)?),
                members: list(&r.get::<_, String>(9)?),
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }
}

/// Group cards list members as `urn:uuid:<uid>`, and vCard 4.0 UIDs may carry the same prefix.
fn bare_uid(uid: &str) -> &str {
    uid.strip_prefix("urn:uuid:").unwrap_or(uid)
}

fn matches(c: &ContactSummary, words: &[String]) -> bool {
    let mut hay = c.full_name.to_lowercase();
    for part in c.org.iter().chain(&c.emails).chain(&c.phones) {
        hay.push('\n');
        hay.push_str(&part.to_lowercase());
    }
    let digits: Vec<String> = c.phones.iter().map(|p| p.chars().filter(char::is_ascii_digit).collect()).collect();
    words.iter().all(|w| {
        hay.contains(w.as_str())
            || (w.chars().all(|ch| ch.is_ascii_digit()) && digits.iter().any(|d| d.contains(w.as_str())))
    })
}
