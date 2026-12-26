//! `cal.db`: calendars and address books, cached objects and contacts with derived query columns,
//! and their pending queues.

use std::collections::{BTreeMap, HashSet};
use std::path::Path;
use std::sync::{Mutex, MutexGuard, PoisonError};

use chrono::{DateTime, Duration, NaiveDate, NaiveTime, Utc};
use chrono_tz::Tz;
use rusqlite::{Connection, OptionalExtension, Transaction, params};
use serde::{Deserialize, Serialize};

use crate::content::Document;
use crate::model::{self, Change, EventField, Occurrence, Task, TaskField};
use crate::time::{self, When};
use crate::{Error, Result, vcard};

const SCHEMA: &str = "
PRAGMA journal_mode = WAL;
CREATE TABLE IF NOT EXISTS calendar (
    href TEXT PRIMARY KEY, name TEXT NOT NULL, color TEXT, components TEXT NOT NULL,
    sync_token TEXT, ctag TEXT, visible INTEGER NOT NULL DEFAULT 1
);
CREATE TABLE IF NOT EXISTS object (
    href TEXT PRIMARY KEY, calendar TEXT NOT NULL, etag TEXT, uid TEXT NOT NULL, ics TEXT NOT NULL,
    kind TEXT NOT NULL, summary TEXT NOT NULL, due TEXT, dtstart TEXT, dtend TEXT,
    all_day INTEGER NOT NULL, status TEXT, completed INTEGER NOT NULL, priority INTEGER,
    parent TEXT, recurring INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS object_calendar ON object(calendar, kind);
CREATE TABLE IF NOT EXISTS pending (id INTEGER PRIMARY KEY, op TEXT NOT NULL, href TEXT NOT NULL, payload TEXT);
CREATE TABLE IF NOT EXISTS setting (key TEXT PRIMARY KEY, value TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS addressbook (
    href TEXT PRIMARY KEY, name TEXT NOT NULL, sync_token TEXT, ctag TEXT, visible INTEGER NOT NULL DEFAULT 1
);
CREATE TABLE IF NOT EXISTS contact (
    href TEXT PRIMARY KEY, book TEXT NOT NULL, etag TEXT, uid TEXT NOT NULL, vcf TEXT NOT NULL,
    full_name TEXT NOT NULL, org TEXT, emails TEXT NOT NULL, phones TEXT NOT NULL,
    is_group INTEGER NOT NULL, categories TEXT NOT NULL, members TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS contact_book ON contact(book);
CREATE TABLE IF NOT EXISTS contact_pending (id INTEGER PRIMARY KEY, op TEXT NOT NULL, href TEXT NOT NULL, payload TEXT);
";

/// Separator of list columns (`emails`, `phones`, `categories`, `members`); never part of a value.
pub(crate) const LIST_SEP: char = '\u{1f}';

/// Which half of the database a synced item belongs to. Both share the sync and queue logic.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    Calendar,
    Contacts,
}

impl Kind {
    /// `(collection table, item table, item's collection column, item's text column, pending table)`.
    /// Fixed identifiers, never user input, so they can be formatted into SQL.
    fn tables(self) -> (&'static str, &'static str, &'static str, &'static str, &'static str) {
        match self {
            Kind::Calendar => ("calendar", "object", "calendar", "ics", "pending"),
            Kind::Contacts => ("addressbook", "contact", "book", "vcf", "contact_pending"),
        }
    }
}

/// An item fetched from the server.
pub(crate) struct Fetched {
    pub href: String,
    pub etag: String,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, specta::Type)]
pub struct Calendar {
    pub href: String,
    pub name: String,
    pub color: Option<String>,
    pub components: Vec<String>,
    pub visible: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, specta::Type)]
pub struct TaskFilter {
    /// One list; `None` means every visible list.
    pub calendar: Option<String>,
    pub show_completed: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, specta::Type)]
pub struct TaskGroups {
    pub overdue: Vec<Task>,
    pub today: Vec<Task>,
    pub upcoming: Vec<Task>,
    pub no_date: Vec<Task>,
    /// Only when completed tasks are shown: most recently completed first.
    pub completed: Vec<Task>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, specta::Type)]
pub struct Day {
    pub date: NaiveDate,
    /// All-day first, then by start.
    pub occurrences: Vec<Occurrence>,
}

/// A queued local change, pushed on the next sync.
pub(crate) struct Pending {
    pub id: i64,
    pub op: String,
    pub href: String,
    pub payload: Option<String>,
}

pub(crate) struct StoredObject {
    pub etag: Option<String>,
    pub text: String,
}

pub struct Store {
    db: Mutex<Connection>,
    /// One sync at a time. Overlapping runs let a pull fetched before an edit's push land after it
    /// and write the old server copy over the edit; queued runs simply follow each other.
    pub(crate) sync_lock: tokio::sync::Mutex<()>,
}

impl Store {
    pub fn open(path: &Path) -> Result<Self> {
        let db = Connection::open(path)?;
        db.execute_batch(SCHEMA)?;
        Ok(Self { db: Mutex::new(db), sync_lock: tokio::sync::Mutex::new(()) })
    }

    /// A panic mid-transaction rolls the transaction back, so the connection stays usable.
    pub(crate) fn db(&self) -> MutexGuard<'_, Connection> {
        self.db.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn calendars(&self) -> Result<Vec<Calendar>> {
        let db = self.db();
        let mut stmt = db.prepare("SELECT href, name, color, components, visible FROM calendar ORDER BY name")?;
        let rows = stmt.query_map([], |r| {
            let components: String = r.get(3)?;
            Ok(Calendar {
                href: r.get(0)?,
                name: r.get(1)?,
                color: r.get(2)?,
                components: components.split(',').filter(|c| !c.is_empty()).map(str::to_owned).collect(),
                visible: r.get(4)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn set_visible(&self, calendar: &str, visible: bool) -> Result<()> {
        self.db().execute("UPDATE calendar SET visible = ?2 WHERE href = ?1", params![calendar, visible])?;
        Ok(())
    }

    /// The chosen task list, else the first visible calendar that holds tasks.
    pub fn default_task_list(&self) -> Result<Option<String>> {
        if let Some(href) = self.setting("default_task_list")?
            && self.calendars()?.iter().any(|c| c.href == href && c.visible)
        {
            return Ok(Some(href));
        }
        self.first_calendar("VTODO")
    }

    pub fn set_default_task_list(&self, calendar: &str) -> Result<()> {
        self.set_setting("default_task_list", calendar)
    }

    /// Queued changes of calendars and contacts together.
    pub fn pending_count(&self) -> Result<usize> {
        let sql = "SELECT (SELECT COUNT(*) FROM pending) + (SELECT COUNT(*) FROM contact_pending)";
        Ok(self.db().query_row(sql, [], |r| r.get::<_, i64>(0))? as usize)
    }

    pub fn tasks(&self, filter: &TaskFilter, now: DateTime<Utc>, local: Tz) -> Result<TaskGroups> {
        let rows = self.select(
            "SELECT o.href, o.calendar, o.ics FROM object o JOIN calendar c ON c.href = o.calendar
             WHERE o.kind = 'VTODO' AND (o.calendar = ?1 OR (?1 IS NULL AND c.visible = 1))
               AND (?2 OR o.completed = 0)",
            params![filter.calendar, filter.show_completed],
        )?;
        let parents: HashSet<String> = {
            let db = self.db();
            let mut stmt =
                db.prepare("SELECT DISTINCT parent FROM object WHERE kind = 'VTODO' AND parent IS NOT NULL")?;
            stmt.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?
        };
        let mut tasks: Vec<Task> = rows
            .iter()
            .filter_map(|(href, cal, ics)| model::task(&Document::parse(ics), href, cal, local))
            .map(|mut t| {
                t.has_children = parents.contains(&t.uid);
                t
            })
            .collect();
        tasks.sort_by(|a, b| {
            let due = |t: &Task| t.due.as_ref().map(|d| d.instant(local));
            due(a)
                .is_none()
                .cmp(&due(b).is_none())
                .then(due(a).cmp(&due(b)))
                .then(b.priority.cmp(&a.priority))
                .then(a.summary.to_lowercase().cmp(&b.summary.to_lowercase()))
        });
        Ok(group_tasks(tasks, now, local))
    }

    /// Open tasks for one day, as a daily note lists them: due that day, and on today also everything
    /// overdue. In due order, like the task list.
    pub fn tasks_on(&self, date: NaiveDate, now: DateTime<Utc>, local: Tz) -> Result<Vec<Task>> {
        let groups = self.tasks(&TaskFilter::default(), now, local)?;
        let today = now.with_timezone(&local).date_naive();
        let day = |t: &Task| t.due.as_ref().map(|d| d.instant(local).with_timezone(&local).date_naive());
        Ok(if date == today {
            groups.overdue.into_iter().chain(groups.today).collect()
        } else {
            groups
                .overdue
                .into_iter()
                .chain(groups.today)
                .chain(groups.upcoming)
                .filter(|t| day(t) == Some(date))
                .collect()
        })
    }

    pub fn task(&self, href: &str, local: Tz) -> Result<Task> {
        let (cal, ics) = self.object_text(href)?;
        model::task(&Document::parse(&ics), href, &cal, local).ok_or_else(|| Error::NotFound(href.to_owned()))
    }

    pub fn create_task(&self, calendar: Option<&str>, fields: &[TaskField]) -> Result<String> {
        let calendar = match calendar {
            Some(c) => c.to_owned(),
            None => self.default_task_list()?.ok_or(Error::NoCalendar("VTODO"))?,
        };
        self.create(&calendar, "VTODO", &Change::Task(fields.to_vec()))
    }

    pub fn update_task(&self, href: &str, fields: &[TaskField]) -> Result<()> {
        self.edit(href, Change::Task(fields.to_vec()))
    }

    /// Sets STATUS, COMPLETED and PERCENT-COMPLETE; a recurring task moves to its next instance.
    pub fn complete_task(&self, href: &str, done: bool) -> Result<()> {
        self.edit(href, Change::Complete(done))
    }

    pub fn delete_task(&self, href: &str) -> Result<()> {
        self.delete(href)
    }

    pub fn events(&self, from: NaiveDate, to: NaiveDate, local: Tz) -> Result<Vec<Day>> {
        let start = time::resolve(local, from.and_time(NaiveTime::MIN)).with_timezone(&Utc);
        let end = time::resolve(local, (to + Duration::days(1)).and_time(NaiveTime::MIN)).with_timezone(&Utc);
        // Keys treat dates and floating times as UTC, so the prefilter widens by more than any offset.
        let key = |t: DateTime<Utc>| t.format("%Y-%m-%dT%H:%M:%SZ").to_string();
        let rows = self.select(
            "SELECT o.href, o.calendar, o.ics FROM object o JOIN calendar c ON c.href = o.calendar
             WHERE o.kind = 'VEVENT' AND c.visible = 1
               AND (o.recurring = 1 OR (o.dtstart < ?2 AND o.dtend >= ?1))",
            params![key(start - Duration::days(2)), key(end + Duration::days(2))],
        )?;
        let mut days: BTreeMap<NaiveDate, Vec<Occurrence>> = BTreeMap::new();
        for (href, cal, ics) in rows {
            for o in model::occurrences(&Document::parse(&ics), &href, &cal, start, end, local)? {
                for day in model::days(&o, from, to) {
                    days.entry(day).or_default().push(o.clone());
                }
            }
        }
        Ok(days
            .into_iter()
            .map(|(date, mut occurrences)| {
                occurrences.sort_by(|a, b| {
                    b.all_day
                        .cmp(&a.all_day)
                        .then(a.start.naive().cmp(&b.start.naive()))
                        .then(a.summary.cmp(&b.summary))
                });
                Day { date, occurrences }
            })
            .collect())
    }

    /// The series as stored, for the editor.
    pub fn event(&self, href: &str, local: Tz) -> Result<Occurrence> {
        let (cal, ics) = self.object_text(href)?;
        model::event(&Document::parse(&ics), href, &cal, local).ok_or_else(|| Error::NotFound(href.to_owned()))
    }

    /// Requires an `EventField::Start`.
    pub fn create_event(&self, calendar: Option<&str>, fields: &[EventField]) -> Result<String> {
        if !fields.iter().any(|f| matches!(f, EventField::Start(_))) {
            return Err(Error::Invalid("an event needs a start".into()));
        }
        let calendar = match calendar {
            Some(c) => c.to_owned(),
            None => self.first_calendar("VEVENT")?.ok_or(Error::NoCalendar("VEVENT"))?,
        };
        self.create(&calendar, "VEVENT", &Change::Event(fields.to_vec()))
    }

    /// Edits the whole series.
    pub fn update_event(&self, href: &str, fields: &[EventField]) -> Result<()> {
        self.edit(href, Change::Event(fields.to_vec()))
    }

    pub fn delete_event(&self, href: &str) -> Result<()> {
        self.delete(href)
    }

    /// Excludes one instance of a series (EXDATE) and drops its override if there is one.
    pub fn delete_occurrence(&self, href: &str, recurrence_id: &When) -> Result<()> {
        self.edit(href, Change::DeleteOccurrence(recurrence_id.clone()))
    }

    /// Moves a task or event to another calendar: created there, deleted here. Returns the new href.
    pub fn move_object(&self, href: &str, calendar: &str) -> Result<String> {
        let (_, ics) = self.object_text(href)?;
        let new_href = object_href(calendar);
        let mut db = self.db();
        let tx = db.transaction()?;
        save(&tx, Kind::Calendar, &new_href, calendar, None, &ics)?;
        tx.execute("INSERT INTO pending(op, href) VALUES ('create', ?1)", [&new_href])?;
        delete_local(&tx, Kind::Calendar, href)?;
        tx.commit()?;
        Ok(new_href)
    }

    fn create(&self, calendar: &str, kind: &str, change: &Change) -> Result<String> {
        let href = object_href(calendar);
        let uid = uuid::Uuid::new_v4().to_string();
        let mut doc = model::new_object(kind, &uid, Utc::now());
        model::apply(&mut doc, change, Utc::now())?;
        self.create_item(Kind::Calendar, &href, calendar, &doc.serialize())?;
        Ok(href)
    }

    /// Applies the change locally now and queues it. Even an object whose create is still queued
    /// gets an entry, so an edit made while that create is in flight is not overwritten.
    fn edit(&self, href: &str, change: Change) -> Result<()> {
        let payload = serde_json::to_string(&change)?;
        self.edit_item(Kind::Calendar, href, &payload, |doc| model::apply(doc, &change, Utc::now()))
    }

    /// Patches a stored item locally and queues the change as `payload`.
    pub(crate) fn edit_item(
        &self,
        kind: Kind,
        href: &str,
        payload: &str,
        patch: impl FnOnce(&mut Document) -> Result<()>,
    ) -> Result<()> {
        let mut db = self.db();
        let tx = db.transaction()?;
        let (parent, obj) = load(&tx, kind, href)?.ok_or_else(|| Error::NotFound(href.to_owned()))?;
        let mut doc = Document::parse(&obj.text);
        patch(&mut doc)?;
        save(&tx, kind, href, &parent, obj.etag.as_deref(), &doc.serialize())?;
        let (.., pending) = kind.tables();
        tx.execute(
            &format!("INSERT INTO {pending}(op, href, payload) VALUES ('update', ?1, ?2)"),
            params![href, payload],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// Stores a new item and queues its creation.
    pub(crate) fn create_item(&self, kind: Kind, href: &str, parent: &str, text: &str) -> Result<()> {
        let mut db = self.db();
        let tx = db.transaction()?;
        save(&tx, kind, href, parent, None, text)?;
        let (.., pending) = kind.tables();
        tx.execute(&format!("INSERT INTO {pending}(op, href) VALUES ('create', ?1)"), [href])?;
        tx.commit()?;
        Ok(())
    }

    fn delete(&self, href: &str) -> Result<()> {
        self.delete_item(Kind::Calendar, href)
    }

    pub(crate) fn delete_item(&self, kind: Kind, href: &str) -> Result<()> {
        let mut db = self.db();
        let tx = db.transaction()?;
        delete_local(&tx, kind, href)?;
        tx.commit()?;
        Ok(())
    }

    fn first_calendar(&self, component: &str) -> Result<Option<String>> {
        Ok(self
            .calendars()?
            .into_iter()
            .find(|c| c.visible && (c.components.is_empty() || c.components.iter().any(|x| x == component)))
            .map(|c| c.href))
    }

    fn object_text(&self, href: &str) -> Result<(String, String)> {
        self.db()
            .query_row("SELECT calendar, ics FROM object WHERE href = ?1", [href], |r| Ok((r.get(0)?, r.get(1)?)))
            .optional()?
            .ok_or_else(|| Error::NotFound(href.to_owned()))
    }

    fn select(&self, sql: &str, args: impl rusqlite::Params) -> Result<Vec<(String, String, String)>> {
        let db = self.db();
        let mut stmt = db.prepare(sql)?;
        let rows = stmt.query_map(args, |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Ties the cache to one account (`owner`, e.g. `server|user`; empty for none). When the owner
    /// changes, everything cached and queued for the previous one is dropped locally, so its items
    /// are never shown under, or pushed with, another account. Nothing on any server is touched.
    /// Returns whether the cache was cleared.
    pub fn bind(&self, owner: &str) -> Result<bool> {
        if self.setting("owner")?.as_deref() == Some(owner) {
            return Ok(false);
        }
        let mut db = self.db();
        let tx = db.transaction()?;
        for table in ["object", "pending", "calendar", "contact", "contact_pending", "addressbook", "setting"] {
            tx.execute(&format!("DELETE FROM {table}"), [])?;
        }
        tx.execute("INSERT INTO setting(key, value) VALUES ('owner', ?1)", [owner])?;
        tx.commit()?;
        Ok(true)
    }

    pub(crate) fn setting(&self, key: &str) -> Result<Option<String>> {
        Ok(self.db().query_row("SELECT value FROM setting WHERE key = ?1", [key], |r| r.get(0)).optional()?)
    }

    pub(crate) fn set_setting(&self, key: &str, value: &str) -> Result<()> {
        self.db().execute("INSERT OR REPLACE INTO setting(key, value) VALUES (?1, ?2)", [key, value])?;
        Ok(())
    }

    pub(crate) fn pending(&self, kind: Kind) -> Result<Vec<Pending>> {
        let (.., pending) = kind.tables();
        let db = self.db();
        let mut stmt = db.prepare(&format!("SELECT id, op, href, payload FROM {pending} ORDER BY id"))?;
        let rows =
            stmt.query_map([], |r| Ok(Pending { id: r.get(0)?, op: r.get(1)?, href: r.get(2)?, payload: r.get(3)? }))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// `(collection, stored item)`.
    pub(crate) fn object(&self, kind: Kind, href: &str) -> Result<Option<(String, StoredObject)>> {
        let mut db = self.db();
        let tx = db.transaction()?;
        load(&tx, kind, href)
    }

    /// Records a finished push. A local edit made meanwhile keeps its text and only takes the etag,
    /// so its own pending entry pushes it next.
    pub(crate) fn pushed(&self, kind: Kind, href: &str, done: &[i64], result: Option<(&str, &str)>) -> Result<()> {
        let (_, items, .., pending) = kind.tables();
        let mut db = self.db();
        let tx = db.transaction()?;
        for id in done {
            tx.execute(&format!("DELETE FROM {pending} WHERE id = ?1"), [id])?;
        }
        if let Some((etag, text)) = result {
            let newer = queued(&tx, kind, href)?;
            match load(&tx, kind, href)? {
                Some((parent, _)) if !newer => save(&tx, kind, href, &parent, Some(etag), text)?,
                Some(_) => {
                    tx.execute(&format!("UPDATE {items} SET etag = ?2 WHERE href = ?1"), [href, etag])?;
                }
                None => {}
            }
        }
        tx.commit()?;
        Ok(())
    }

    /// Replaces the calendar list with the server's; vanished calendars lose their objects.
    pub(crate) fn set_calendars(&self, remote: &[bedrock_dav::caldav::Collection]) -> Result<()> {
        let mut db = self.db();
        let tx = db.transaction()?;
        let remote_hrefs: Vec<&str> = remote.iter().map(|c| c.href.as_str()).collect();
        drop_vanished(&tx, Kind::Calendar, &remote_hrefs)?;
        for c in remote {
            tx.execute(
                "INSERT INTO calendar(href, name, color, components) VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT(href) DO UPDATE SET name = ?2, color = ?3, components = ?4",
                params![c.href, collection_name(&c.href, c.name.as_deref()), c.color, c.components.join(",")],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    /// Replaces the address book list with the server's; vanished books lose their contacts.
    pub(crate) fn set_books(&self, remote: &[bedrock_dav::carddav::AddressBook]) -> Result<()> {
        let mut db = self.db();
        let tx = db.transaction()?;
        let remote_hrefs: Vec<&str> = remote.iter().map(|b| b.href.as_str()).collect();
        drop_vanished(&tx, Kind::Contacts, &remote_hrefs)?;
        for b in remote {
            tx.execute(
                "INSERT INTO addressbook(href, name) VALUES (?1, ?2) ON CONFLICT(href) DO UPDATE SET name = ?2",
                params![b.href, collection_name(&b.href, b.name.as_deref())],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    /// `(sync_token, ctag)` from the last completed pull.
    pub(crate) fn sync_state(&self, kind: Kind, collection: &str) -> Result<(Option<String>, Option<String>)> {
        let (table, ..) = kind.tables();
        Ok(self
            .db()
            .query_row(&format!("SELECT sync_token, ctag FROM {table} WHERE href = ?1"), [collection], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .optional()?
            .unwrap_or_default())
    }

    pub(crate) fn set_sync_state(
        &self,
        kind: Kind,
        collection: &str,
        token: Option<&str>,
        ctag: Option<&str>,
    ) -> Result<()> {
        let (table, ..) = kind.tables();
        self.db().execute(
            &format!("UPDATE {table} SET sync_token = ?2, ctag = ?3 WHERE href = ?1"),
            params![collection, token, ctag],
        )?;
        Ok(())
    }

    /// `(href, etag)` of pushed items in a collection.
    pub(crate) fn etags(&self, kind: Kind, collection: &str) -> Result<Vec<(String, String)>> {
        let (_, items, parent, ..) = kind.tables();
        let db = self.db();
        let mut stmt =
            db.prepare(&format!("SELECT href, etag FROM {items} WHERE {parent} = ?1 AND etag IS NOT NULL"))?;
        let rows = stmt.query_map([collection], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Stores pulled items and removes deleted ones, skipping anything with a queued local change.
    pub(crate) fn pulled(&self, kind: Kind, collection: &str, items: &[Fetched], deleted: &[String]) -> Result<usize> {
        let (_, table, ..) = kind.tables();
        let mut db = self.db();
        let tx = db.transaction()?;
        let mut n = 0;
        for o in items {
            if !queued(&tx, kind, &o.href)? {
                save(&tx, kind, &o.href, collection, Some(&o.etag), &o.text)?;
                n += 1;
            }
        }
        for href in deleted {
            if !queued(&tx, kind, href)? {
                n += tx.execute(&format!("DELETE FROM {table} WHERE href = ?1"), [href])?;
            }
        }
        tx.commit()?;
        Ok(n)
    }
}

fn object_href(calendar: &str) -> String {
    format!("{}/{}.ics", calendar.trim_end_matches('/'), uuid::Uuid::new_v4())
}

/// The display name, else the last path segment.
fn collection_name(href: &str, name: Option<&str>) -> String {
    name.map(str::to_owned)
        .unwrap_or_else(|| href.trim_end_matches('/').rsplit('/').next().unwrap_or_default().to_owned())
}

fn drop_vanished(tx: &Transaction, kind: Kind, remote: &[&str]) -> Result<()> {
    let (table, items, parent, _, pending) = kind.tables();
    let known: Vec<String> = {
        let mut stmt = tx.prepare(&format!("SELECT href FROM {table}"))?;
        stmt.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?
    };
    for href in known.iter().filter(|h| !remote.contains(&h.as_str())) {
        tx.execute(
            &format!("DELETE FROM {pending} WHERE href IN (SELECT href FROM {items} WHERE {parent} = ?1)"),
            [href],
        )?;
        tx.execute(&format!("DELETE FROM {items} WHERE {parent} = ?1"), [href])?;
        tx.execute(&format!("DELETE FROM {table} WHERE href = ?1"), [href])?;
    }
    Ok(())
}

fn queued(tx: &Transaction, kind: Kind, href: &str) -> rusqlite::Result<bool> {
    let (.., pending) = kind.tables();
    tx.query_row(&format!("SELECT EXISTS(SELECT 1 FROM {pending} WHERE href = ?1)"), [href], |r| r.get(0))
}

pub(crate) fn load(tx: &Transaction, kind: Kind, href: &str) -> Result<Option<(String, StoredObject)>> {
    let (_, items, parent, text, _) = kind.tables();
    Ok(tx
        .query_row(&format!("SELECT {parent}, etag, {text} FROM {items} WHERE href = ?1"), [href], |r| {
            Ok((r.get(0)?, StoredObject { etag: r.get(1)?, text: r.get(2)? }))
        })
        .optional()?)
}

fn save(tx: &Transaction, kind: Kind, href: &str, parent: &str, etag: Option<&str>, text: &str) -> Result<()> {
    let doc = Document::parse(text);
    if kind == Kind::Contacts {
        let d = vcard::derive(&doc).unwrap_or_default();
        let list = |v: &[String]| v.join(&LIST_SEP.to_string());
        tx.execute(
            "INSERT OR REPLACE INTO contact(href, book, etag, uid, vcf, full_name, org, emails, phones, is_group,
                 categories, members)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
            params![
                href,
                parent,
                etag,
                d.uid,
                text,
                d.full_name,
                d.org,
                list(&d.emails),
                list(&d.phones),
                d.is_group,
                list(&d.categories),
                list(&d.members)
            ],
        )?;
        return Ok(());
    }
    let d = model::derive(&doc).unwrap_or_default();
    tx.execute(
        "INSERT OR REPLACE INTO object(href, calendar, etag, uid, ics, kind, summary, due, dtstart, dtend,
             all_day, status, completed, priority, parent, recurring)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16)",
        params![
            href,
            parent,
            etag,
            d.uid,
            text,
            d.kind,
            d.summary,
            d.due,
            d.dtstart,
            d.dtend,
            d.all_day,
            d.status,
            d.completed,
            d.priority,
            d.parent,
            d.recurring
        ],
    )?;
    Ok(())
}

/// A never-pushed item just disappears with its queue; a pushed one queues a DELETE with its etag.
fn delete_local(tx: &Transaction, kind: Kind, href: &str) -> Result<()> {
    let (_, items, .., pending) = kind.tables();
    let (_, obj) = load(tx, kind, href)?.ok_or_else(|| Error::NotFound(href.to_owned()))?;
    tx.execute(&format!("DELETE FROM {items} WHERE href = ?1"), [href])?;
    tx.execute(&format!("DELETE FROM {pending} WHERE href = ?1"), [href])?;
    if let Some(etag) = obj.etag {
        tx.execute(&format!("INSERT INTO {pending}(op, href, payload) VALUES ('delete', ?1, ?2)"), [href, &etag])?;
    }
    Ok(())
}

fn group_tasks(tasks: Vec<Task>, now: DateTime<Utc>, local: Tz) -> TaskGroups {
    let today = now.with_timezone(&local).date_naive();
    let mut groups = TaskGroups::default();
    for t in tasks {
        if t.completed {
            groups.completed.push(t);
            continue;
        }
        let bucket = match &t.due {
            None => &mut groups.no_date,
            Some(When::Date { date }) if *date < today => &mut groups.overdue,
            Some(When::Date { date }) if *date == today => &mut groups.today,
            Some(When::Date { .. }) => &mut groups.upcoming,
            Some(due) if due.instant(local) < now => &mut groups.overdue,
            Some(due) if due.instant(local).with_timezone(&local).date_naive() == today => &mut groups.today,
            Some(_) => &mut groups.upcoming,
        };
        bucket.push(t);
    }
    // RFC 3339 in UTC sorts as text; tasks without a completion time go last.
    groups.completed.sort_by(|a, b| b.completed_at.cmp(&a.completed_at));
    groups
}
