//! Tasks and events read from, and edits applied to, the parsed iCalendar object.

use chrono::{DateTime, Duration, NaiveDate, NaiveTime, Timelike, Utc};
use chrono_tz::Tz;
use serde::{Deserialize, Serialize};

use crate::Error;
use crate::alarm::{self, Reminder};
use crate::content::{Component, Document, Node, Property};
use crate::time::{self, When};

/// Upper bound on expanded instances per series, so a pathological rule cannot hang a query.
const MAX_INSTANCES: usize = 20_000;

/// Declared low to high so ordering sorts by importance.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub enum Priority {
    None,
    Low,
    Medium,
    High,
}

impl Priority {
    pub fn from_ical(value: Option<u8>) -> Self {
        match value {
            Some(1..=4) => Self::High,
            Some(5) => Self::Medium,
            Some(6..=9) => Self::Low,
            _ => Self::None,
        }
    }

    /// The value to write: an existing value already in this band is kept as is.
    pub fn to_ical(self, existing: Option<u8>) -> Option<u8> {
        match self {
            Self::None => None,
            _ if Self::from_ical(existing) == self => existing,
            Self::High => Some(1),
            Self::Medium => Some(5),
            Self::Low => Some(9),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub enum Repeat {
    None,
    Daily,
    Weekly,
    Monthly,
    Yearly,
    /// A rule the presets cannot express; kept untouched unless another preset is chosen.
    Custom,
}

impl Repeat {
    fn from_rule(rule: Option<&Property>) -> Self {
        match rule.map(|r| r.value().to_ascii_uppercase()).as_deref() {
            None => Self::None,
            Some("FREQ=DAILY") => Self::Daily,
            Some("FREQ=WEEKLY") => Self::Weekly,
            Some("FREQ=MONTHLY") => Self::Monthly,
            Some("FREQ=YEARLY") => Self::Yearly,
            Some(_) => Self::Custom,
        }
    }

    fn freq(self) -> Option<&'static str> {
        match self {
            Self::Daily => Some("DAILY"),
            Self::Weekly => Some("WEEKLY"),
            Self::Monthly => Some("MONTHLY"),
            Self::Yearly => Some("YEARLY"),
            Self::None | Self::Custom => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, specta::Type)]
pub struct Task {
    pub href: String,
    pub uid: String,
    pub calendar: String,
    pub summary: String,
    pub description: Option<String>,
    /// In local time.
    pub due: Option<When>,
    pub priority: Priority,
    pub completed: bool,
    /// When it was completed (RFC 3339, UTC), if the server recorded it.
    pub completed_at: Option<String>,
    /// UID of the parent task (`RELATED-TO`).
    pub parent: Option<String>,
    pub has_children: bool,
    pub recurring: bool,
    pub reminders: Vec<Reminder>,
}

/// One instance of an event, or the series itself when `recurrence_id` is `None`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, specta::Type)]
pub struct Occurrence {
    pub href: String,
    pub uid: String,
    pub calendar: String,
    pub summary: String,
    pub location: Option<String>,
    pub description: Option<String>,
    /// Start and end in local time; an all-day end is exclusive.
    pub start: When,
    pub end: When,
    pub all_day: bool,
    pub repeat: Repeat,
    /// Original start of this instance in its own zone; pass it to `delete_occurrence`.
    pub recurrence_id: Option<When>,
    pub reminders: Vec<Reminder>,
}

/// Field edits; an empty string clears a text field.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, specta::Type)]
#[serde(tag = "field", content = "value", rename_all = "camelCase")]
pub enum TaskField {
    Summary(String),
    Description(String),
    Due(Option<When>),
    Priority(Priority),
    Parent(Option<String>),
    /// Replaces the managed reminders; an unchanged reminder keeps its original alarm.
    Reminders(Vec<Reminder>),
}

/// Hours ahead a task added in today's daily note is due, before rounding up to the full hour.
pub const DAY_TASK_LEAD_HOURS: i64 = 2;

/// When a task added in a daily note is due. On today's note: two to three hours from now (the
/// next full hour after two hours), but never past the end of the day. On another day's note: that
/// day at `time`, or all day without one.
pub fn day_task_due(date: NaiveDate, now: DateTime<Utc>, local: Tz, time: Option<NaiveTime>) -> When {
    let tz = Some(local.name().to_owned());
    let here = now.with_timezone(&local).naive_local();
    if date != here.date() {
        return match time {
            Some(t) => When::DateTime { at: date.and_time(t), tz },
            None => When::Date { date },
        };
    }
    let soon = here + Duration::hours(DAY_TASK_LEAD_HOURS);
    let hour = soon.date().and_hms_opt(soon.hour(), 0, 0).unwrap_or(soon) + Duration::hours(1);
    let last = date.and_hms_opt(23, 59, 0).unwrap_or(here);
    When::DateTime { at: hour.min(last), tz }
}

/// The fields of a new task, with the default due added when none is given: `days` from the
/// local today, at `time` (local), or as an all-day date without one. `days: None` adds nothing.
pub fn with_default_due(
    fields: &[TaskField],
    now: DateTime<Utc>,
    local: Tz,
    days: Option<u32>,
    time: Option<NaiveTime>,
) -> Vec<TaskField> {
    let mut out = fields.to_vec();
    let given = fields.iter().any(|f| matches!(f, TaskField::Due(_)));
    if let (false, Some(days)) = (given, days) {
        let date = now.with_timezone(&local).date_naive() + Duration::days(i64::from(days));
        out.push(TaskField::Due(Some(match time {
            Some(t) => When::DateTime { at: date.and_time(t), tz: Some(local.name().to_owned()) },
            None => When::Date { date },
        })));
    }
    out
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, specta::Type)]
#[serde(tag = "field", content = "value", rename_all = "camelCase")]
pub enum EventField {
    Summary(String),
    Start(When),
    End(Option<When>),
    Location(String),
    Description(String),
    Repeat(Repeat),
    /// Replaces the managed reminders; an unchanged reminder keeps its original alarm.
    Reminders(Vec<Reminder>),
}

/// What a pending update does; stored so it can be replayed onto a newer server copy after `412`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Change {
    Task(Vec<TaskField>),
    Complete(bool),
    Event(Vec<EventField>),
    DeleteOccurrence(When),
}

/// Values kept in `object` columns for queries.
#[derive(Debug, Default)]
pub struct Derived {
    pub kind: String,
    pub uid: String,
    pub summary: String,
    pub due: Option<String>,
    pub dtstart: Option<String>,
    pub dtend: Option<String>,
    pub all_day: bool,
    pub status: Option<String>,
    pub completed: bool,
    pub priority: Option<u8>,
    pub parent: Option<String>,
    pub recurring: bool,
}

/// The series master: the first VTODO or VEVENT without RECURRENCE-ID.
pub fn master(doc: &Document) -> Option<&Component> {
    doc.calendar()?.components().find(|c| (c.is("VTODO") || c.is("VEVENT")) && c.prop("RECURRENCE-ID").is_none())
}

fn master_mut(doc: &mut Document) -> Result<&mut Component, Error> {
    doc.calendar_mut()
        .and_then(|cal| {
            cal.components_mut().find(|c| (c.is("VTODO") || c.is("VEVENT")) && c.prop("RECURRENCE-ID").is_none())
        })
        .ok_or_else(|| Error::Invalid("no VTODO or VEVENT".into()))
}

fn text(comp: &Component, name: &str) -> Option<String> {
    comp.prop(name).map(Property::text_value).filter(|t| !t.is_empty())
}

pub(crate) fn when(comp: &Component, name: &str) -> Option<When> {
    comp.prop(name).and_then(When::parse)
}

fn priority(comp: &Component) -> Option<u8> {
    comp.prop("PRIORITY").and_then(|p| p.value().trim().parse().ok())
}

fn is_completed(comp: &Component) -> bool {
    comp.prop("STATUS").is_some_and(|s| s.value().eq_ignore_ascii_case("COMPLETED")) || comp.prop("COMPLETED").is_some()
}

fn parent(comp: &Component) -> Option<String> {
    comp.props("RELATED-TO")
        .find(|p| p.param("RELTYPE").is_none_or(|t| t.eq_ignore_ascii_case("PARENT")))
        .map(Property::text_value)
}

/// Event end: DTEND, else DTSTART + DURATION, else one day for dates and zero for times.
pub(crate) fn event_end(comp: &Component, start: &When) -> When {
    if let Some(end) = when(comp, "DTEND") {
        return end;
    }
    let dur = comp
        .prop("DURATION")
        .and_then(|d| time::parse_duration(d.value()))
        .unwrap_or_else(|| if start.is_date() { Duration::days(1) } else { Duration::zero() });
    start.with_naive(start.naive() + dur)
}

/// A sortable UTC key; dates and floating times are keyed as if UTC, so range queries widen by a day.
fn key(w: &When) -> String {
    w.instant(Tz::UTC).format("%Y-%m-%dT%H:%M:%SZ").to_string()
}

pub fn derive(doc: &Document) -> Option<Derived> {
    let comp = master(doc)?;
    let start = when(comp, "DTSTART");
    let end = start.as_ref().filter(|_| comp.is("VEVENT")).map(|s| event_end(comp, s));
    Some(Derived {
        kind: comp.name().to_owned(),
        uid: comp.prop("UID").map(Property::text_value).unwrap_or_default(),
        summary: text(comp, "SUMMARY").unwrap_or_default(),
        due: when(comp, "DUE").as_ref().map(key),
        dtstart: start.as_ref().map(key),
        dtend: end.as_ref().map(key),
        all_day: start.as_ref().is_some_and(When::is_date),
        status: comp.prop("STATUS").map(|s| s.value().to_ascii_uppercase()),
        completed: is_completed(comp),
        priority: priority(comp),
        parent: parent(comp),
        recurring: comp.prop("RRULE").is_some(),
    })
}

pub fn task(doc: &Document, href: &str, calendar: &str, local: Tz) -> Option<Task> {
    let comp = master(doc).filter(|c| c.is("VTODO"))?;
    Some(Task {
        href: href.to_owned(),
        uid: comp.prop("UID").map(Property::text_value).unwrap_or_default(),
        calendar: calendar.to_owned(),
        summary: text(comp, "SUMMARY").unwrap_or_default(),
        description: text(comp, "DESCRIPTION"),
        due: when(comp, "DUE").map(|d| d.to_local(local)),
        priority: Priority::from_ical(priority(comp)),
        completed: is_completed(comp),
        completed_at: comp
            .prop("COMPLETED")
            .and_then(|p| chrono::NaiveDateTime::parse_from_str(p.value(), "%Y%m%dT%H%M%SZ").ok())
            .map(|t| t.and_utc().to_rfc3339()),
        parent: parent(comp),
        has_children: false,
        recurring: comp.prop("RRULE").is_some(),
        reminders: alarm::reminders(comp),
    })
}

/// Where an event comes from and the zone it is shown in.
struct Source<'a> {
    href: &'a str,
    calendar: &'a str,
    local: Tz,
}

fn occurrence(
    comp: &Component,
    src: &Source,
    start: &When,
    end: &When,
    repeat: Repeat,
    recurrence_id: Option<When>,
) -> Occurrence {
    Occurrence {
        href: src.href.to_owned(),
        uid: comp.prop("UID").map(Property::text_value).unwrap_or_default(),
        calendar: src.calendar.to_owned(),
        summary: text(comp, "SUMMARY").unwrap_or_default(),
        location: text(comp, "LOCATION"),
        description: text(comp, "DESCRIPTION"),
        start: start.to_local(src.local),
        end: end.to_local(src.local),
        all_day: start.is_date(),
        repeat,
        recurrence_id,
        reminders: alarm::reminders(comp),
    }
}

/// The series itself, for the editor.
pub fn event(doc: &Document, href: &str, calendar: &str, local: Tz) -> Option<Occurrence> {
    let comp = master(doc).filter(|c| c.is("VEVENT"))?;
    let start = when(comp, "DTSTART")?;
    let end = event_end(comp, &start);
    let src = Source { href, calendar, local };
    Some(occurrence(comp, &src, &start, &end, Repeat::from_rule(comp.prop("RRULE")), None))
}

/// Instances overlapping `[from, to)`, with EXDATEs removed and RECURRENCE-ID overrides applied.
pub fn occurrences(
    doc: &Document,
    href: &str,
    calendar: &str,
    from: DateTime<Utc>,
    to: DateTime<Utc>,
    local: Tz,
) -> Result<Vec<Occurrence>, Error> {
    let Some(cal) = doc.calendar() else { return Ok(Vec::new()) };
    let Some(comp) = master(doc).filter(|c| c.is("VEVENT")) else { return Ok(Vec::new()) };
    let Some(start) = when(comp, "DTSTART") else { return Ok(Vec::new()) };
    let end = event_end(comp, &start);
    let repeat = Repeat::from_rule(comp.prop("RRULE"));
    let recurring = comp.prop("RRULE").is_some();
    let overrides: Vec<(&Component, When)> =
        cal.components().filter(|c| c.is("VEVENT")).filter_map(|c| Some((c, when(c, "RECURRENCE-ID")?))).collect();
    let src = Source { href, calendar, local };
    let overlaps = |s: &When, e: &When| s.instant(local) < to && (e.instant(local) > from || s.instant(local) >= from);

    let mut out = Vec::new();
    series(&start, comp, |instance| {
        if instance.instant(local) >= to {
            return false;
        }
        if overrides.iter().any(|(_, rid)| same_instant(rid, &instance, local)) {
            return true;
        }
        let inst_end = shifted_end(&start, &end, &instance, local);
        if overlaps(&instance, &inst_end) {
            let rid = recurring.then(|| instance.clone());
            out.push(occurrence(comp, &src, &instance, &inst_end, repeat, rid));
        }
        true
    })?;
    for (o, rid) in overrides {
        if o.prop("STATUS").is_some_and(|s| s.value().eq_ignore_ascii_case("CANCELLED")) {
            continue;
        }
        let o_start = when(o, "DTSTART").unwrap_or_else(|| rid.clone());
        let o_end = event_end(o, &o_start);
        if overlaps(&o_start, &o_end) {
            out.push(occurrence(o, &src, &o_start, &o_end, repeat, Some(rid)));
        }
    }
    Ok(out)
}

fn same_instant(a: &When, b: &When, local: Tz) -> bool {
    if a.is_date() || b.is_date() { a.naive().date() == b.naive().date() } else { a.instant(local) == b.instant(local) }
}

fn shifted_end(start: &When, end: &When, instance: &When, local: Tz) -> When {
    if start.is_date() {
        return instance.with_naive(instance.naive() + (end.naive() - start.naive()));
    }
    let at = instance.instant(local) + (end.instant(local) - start.instant(local));
    When::DateTime { at: at.naive_utc(), tz: Some("UTC".into()) }
}

/// Calls `f` with each instance start in order until it returns `false`. Expansion runs in the
/// series' own zone (UTC stands in for dates and floating times), so wall-clock times hold across
/// DST. UNTIL is applied here because the `rrule` crate rejects UNTIL forms valid in RFC 5545.
fn series(start: &When, comp: &Component, mut f: impl FnMut(When) -> bool) -> Result<(), Error> {
    let Some(rule) = comp.prop("RRULE") else {
        f(start.clone());
        return Ok(());
    };
    let mut parts = Vec::new();
    let mut until = None;
    for part in rule.value().split(';') {
        match part.split_once('=') {
            Some((k, v)) if k.eq_ignore_ascii_case("UNTIL") => until = When::parse(&Property::new("UNTIL", v)),
            _ => parts.push(part),
        }
    }
    let parsed: rrule::RRule<rrule::Unvalidated> =
        parts.join(";").parse().map_err(|e| Error::Invalid(format!("RRULE: {e}")))?;
    let nominal = start.zone().unwrap_or(chrono_tz::UTC);
    let dt_start = time::resolve(nominal, start.naive()).with_timezone(&rrule::Tz::Tz(nominal));
    let set = parsed.build(dt_start).map_err(|e| Error::Invalid(format!("RRULE: {e}")))?;
    let exdates: Vec<When> = comp.props("EXDATE").flat_map(When::parse_all).collect();
    for dt in set.into_iter().take(MAX_INSTANCES) {
        let instance = start.with_naive(dt.naive_local());
        let past_until = match &until {
            Some(When::Date { date }) => instance.naive().date() > *date,
            Some(u @ When::DateTime { tz: Some(_), .. }) => instance.instant(nominal) > u.instant(nominal),
            Some(u) => instance.naive() > u.naive(),
            None => false,
        };
        if past_until {
            break;
        }
        if exdates.iter().any(|x| same_instant(x, &instance, nominal)) {
            continue;
        }
        if !f(instance) {
            break;
        }
    }
    Ok(())
}

pub fn new_object(kind: &str, uid: &str, now: DateTime<Utc>) -> Document {
    let mut cal = Component::new("VCALENDAR");
    cal.push(Property::new("VERSION", "2.0"));
    cal.push(Property::new("PRODID", "-//Bedrock//Bedrock//EN"));
    let mut item = Component::new(kind);
    item.push(Property::text("UID", uid));
    item.push(Property::new("CREATED", &time::utc_stamp(now)));
    if kind == "VTODO" {
        item.push(Property::new("STATUS", "NEEDS-ACTION"));
    }
    cal.children.push(Node::Comp(item));
    Document::new(cal)
}

/// Applies one change to the master component, stamps it and adds missing VTIMEZONEs.
pub fn apply(doc: &mut Document, change: &Change, now: DateTime<Utc>) -> Result<(), Error> {
    let comp = master_mut(doc)?;
    match change {
        Change::Task(fields) => fields.iter().for_each(|f| apply_task_field(comp, f)),
        Change::Event(fields) => fields.iter().for_each(|f| apply_event_field(comp, f)),
        Change::Complete(done) => complete(comp, *done, now)?,
        Change::DeleteOccurrence(rid) => {
            let tzid = comp.prop("DTSTART").and_then(|p| p.param("TZID")).map(str::to_owned);
            let mut ex = rid.to_prop("EXDATE");
            if let (When::DateTime { tz: Some(tz), .. }, Some(tzid)) = (rid, &tzid)
                && tz != "UTC"
            {
                // Same TZID spelling as DTSTART so the server matches it to its VTIMEZONE.
                ex.set_param("TZID", Some(tzid));
            }
            comp.push(ex);
            let rid = rid.clone();
            if let Some(cal) = doc.calendar_mut() {
                cal.children.retain(|n| match n {
                    Node::Comp(c) => {
                        c.prop("RECURRENCE-ID").and_then(When::parse).is_none_or(|r| !same_instant(&r, &rid, Tz::UTC))
                    }
                    Node::Prop(_) => true,
                });
            }
        }
    }
    let comp = master_mut(doc)?;
    comp.set(Property::new("DTSTAMP", &time::utc_stamp(now)));
    comp.set(Property::new("LAST-MODIFIED", &time::utc_stamp(now)));
    add_timezones(doc, now);
    Ok(())
}

fn set_or_remove_text(comp: &mut Component, name: &str, value: &str) {
    if value.is_empty() { comp.remove(name) } else { comp.set_text(name, value) }
}

fn apply_task_field(comp: &mut Component, field: &TaskField) {
    match field {
        TaskField::Summary(s) => comp.set_text("SUMMARY", s),
        TaskField::Description(d) => set_or_remove_text(comp, "DESCRIPTION", d),
        TaskField::Due(None) => comp.remove("DUE"),
        TaskField::Due(Some(due)) => {
            // RFC 5545 requires DTSTART and DUE to share a value type.
            if let Some(start) = when(comp, "DTSTART")
                && start.is_date() != due.is_date()
            {
                let start = match due {
                    When::Date { .. } => When::Date { date: start.naive().date() },
                    When::DateTime { tz, .. } => {
                        When::DateTime { at: start.naive().date().and_time(NaiveTime::MIN), tz: tz.clone() }
                    }
                };
                comp.set(start.to_prop("DTSTART"));
            }
            comp.set(due.to_prop("DUE"));
        }
        TaskField::Priority(p) => match p.to_ical(priority(comp)) {
            Some(v) if Some(v) == priority(comp) => {}
            Some(v) => comp.set(Property::new("PRIORITY", &v.to_string())),
            None => comp.remove("PRIORITY"),
        },
        TaskField::Parent(p) => {
            comp.remove_where("RELATED-TO", |r| r.param("RELTYPE").is_none_or(|t| t.eq_ignore_ascii_case("PARENT")));
            if let Some(uid) = p {
                comp.push(Property::text("RELATED-TO", uid).with_param("RELTYPE", "PARENT"));
            }
        }
        TaskField::Reminders(r) => alarm::set_reminders(comp, r),
    }
}

fn apply_event_field(comp: &mut Component, field: &EventField) {
    match field {
        EventField::Summary(s) => comp.set_text("SUMMARY", s),
        EventField::Start(s) => comp.set(s.to_prop("DTSTART")),
        EventField::End(None) => {
            comp.remove("DTEND");
            comp.remove("DURATION");
        }
        EventField::End(Some(e)) => {
            comp.remove("DURATION");
            comp.set(e.to_prop("DTEND"));
        }
        EventField::Location(l) => set_or_remove_text(comp, "LOCATION", l),
        EventField::Description(d) => set_or_remove_text(comp, "DESCRIPTION", d),
        EventField::Repeat(r) => match (r, r.freq()) {
            (Repeat::Custom, _) => {}
            (_, Some(freq)) => {
                if Repeat::from_rule(comp.prop("RRULE")) != *r {
                    comp.set(Property::new("RRULE", &format!("FREQ={freq}")));
                }
            }
            (_, None) => {
                comp.remove("RRULE");
                comp.remove("EXDATE");
                comp.remove("RDATE");
            }
        },
        EventField::Reminders(r) => alarm::set_reminders(comp, r),
    }
}

/// Completion of a recurring task moves it to its next instance instead.
fn complete(comp: &mut Component, done: bool, now: DateTime<Utc>) -> Result<(), Error> {
    if done && let Some(anchor) = when(comp, "DTSTART").or_else(|| when(comp, "DUE")) {
        let mut next = None;
        series(&anchor, comp, |instance| {
            if instance.naive() > anchor.naive() {
                next = Some(instance);
                false
            } else {
                true
            }
        })?;
        if let Some(next) = next {
            let shift = next.naive() - anchor.naive();
            for name in ["DTSTART", "DUE"] {
                if let Some(w) = when(comp, name) {
                    comp.set(w.with_naive(w.naive() + shift).to_prop(name));
                }
            }
            reopen(comp);
            return Ok(());
        }
    }
    if done {
        comp.set(Property::new("STATUS", "COMPLETED"));
        comp.set(Property::new("COMPLETED", &time::utc_stamp(now)));
        comp.set(Property::new("PERCENT-COMPLETE", "100"));
    } else {
        reopen(comp);
    }
    Ok(())
}

fn reopen(comp: &mut Component) {
    comp.set(Property::new("STATUS", "NEEDS-ACTION"));
    comp.remove("COMPLETED");
    comp.remove("PERCENT-COMPLETE");
}

/// Every TZID used without a matching VTIMEZONE gets a generated one.
fn add_timezones(doc: &mut Document, now: DateTime<Utc>) {
    let Some(cal) = doc.calendar_mut() else { return };
    let mut used: Vec<String> = Vec::new();
    for comp in cal.components().filter(|c| !c.is("VTIMEZONE")) {
        for node in &comp.children {
            if let Node::Prop(p) = node
                && let Some(tzid) = p.param("TZID")
                && !used.iter().any(|u| u == tzid)
            {
                used.push(tzid.to_owned());
            }
        }
    }
    for tzid in used {
        let known = cal.components().any(|c| c.is("VTIMEZONE") && c.prop("TZID").is_some_and(|t| t.value() == tzid));
        let Some(tz) = time::zone(&tzid).filter(|tz| tz.name() == tzid) else { continue };
        if known {
            continue;
        }
        let at = cal
            .children
            .iter()
            .position(|n| matches!(n, Node::Comp(c) if !c.is("VTIMEZONE")))
            .unwrap_or(cal.children.len());
        cal.children.insert(at, Node::Comp(time::vtimezone(tz, chrono::Datelike::year(&now.date_naive()))));
    }
}

/// Local days `from..=to` each instance touches.
pub fn days(o: &Occurrence, from: NaiveDate, to: NaiveDate) -> impl Iterator<Item = NaiveDate> {
    let first = o.start.naive().date();
    let last = if o.all_day {
        (o.end.naive().date() - Duration::days(1)).max(first)
    } else {
        (o.end.naive() - Duration::seconds(1)).date().max(first)
    };
    first.max(from).iter_days().take_while(move |d| *d <= last.min(to))
}
