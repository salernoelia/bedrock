//! Fixture tests: synthetic objects in the style of Nextcloud Tasks and Calendar, Apple Reminders
//! and Calendar, and tasks.org.

use bedrock_dav::caldav::Collection;
use bedrock_dav::carddav::AddressBook;
use chrono::{NaiveDate, TimeZone, Utc};
use chrono_tz::Tz;

use crate::content::Document;
use crate::model::{self, Change};
use crate::store::{Fetched, Kind};
use crate::{
    Birthday, ContactField, EventField, Priority, Reminder, Repeat, Store, TaskField, TaskFilter, TypedValue, When,
};

const CAL: &str = "/remote.php/dav/calendars/u/test/";
const BERLIN: Tz = Tz::Europe__Berlin;

const FIXTURES: [(&str, &str); 5] = [
    ("nextcloud_task", include_str!("../tests/fixtures/nextcloud_task.ics")),
    ("apple_reminder", include_str!("../tests/fixtures/apple_reminder.ics")),
    ("tasksorg_recurring", include_str!("../tests/fixtures/tasksorg_recurring.ics")),
    ("apple_event", include_str!("../tests/fixtures/apple_event.ics")),
    ("nextcloud_allday", include_str!("../tests/fixtures/nextcloud_allday.ics")),
];

fn href(name: &str) -> String {
    format!("{CAL}{name}.ics")
}

fn store() -> (tempfile::TempDir, Store) {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(&dir.path().join("cal.db")).unwrap();
    let col = Collection {
        href: CAL.into(),
        name: Some("Test".into()),
        color: Some("#ff0000".into()),
        components: vec!["VTODO".into(), "VEVENT".into()],
        sync_token: None,
        ctag: None,
    };
    store.set_calendars(&[col]).unwrap();
    let objects: Vec<Fetched> = FIXTURES
        .iter()
        .map(|(name, ics)| Fetched { href: href(name), etag: "\"1\"".into(), text: (*ics).into() })
        .collect();
    store.pulled(Kind::Calendar, CAL, &objects, &[]).unwrap();
    (dir, store)
}

fn ics(store: &Store, name: &str) -> String {
    store.object(Kind::Calendar, &href(name)).unwrap().unwrap().1.text
}

/// Original folded lines, so a check covers exact bytes including folding.
fn raw_lines(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for line in text.split_inclusive('\n') {
        match out.last_mut() {
            Some(last) if line.starts_with(' ') => last.push_str(line),
            _ => out.push(line.to_owned()),
        }
    }
    out
}

/// Every original line except those starting with a `changed` prefix is still present byte for byte.
fn assert_kept(before: &str, after: &str, changed: &[&str]) {
    for line in raw_lines(before) {
        let touched = changed.iter().any(|p| line.starts_with(p));
        assert!(touched || after.contains(&line), "lost {line:?} in\n{after}");
    }
}

#[test]
fn fixtures_round_trip_byte_identical() {
    for (name, text) in FIXTURES {
        assert_eq!(Document::parse(text).serialize(), text, "{name}");
    }
}

#[test]
fn task_edits_keep_unknown_properties() {
    let (_d, store) = store();
    let fields = [TaskField::Summary("Renew passport, urgently".into()), TaskField::Priority(Priority::High)];
    store.update_task(&href("nextcloud_task"), &fields).unwrap();
    let after = ics(&store, "nextcloud_task");
    assert_kept(FIXTURES[0].1, &after, &["SUMMARY", "DTSTAMP", "LAST-MODIFIED"]);
    assert!(after.contains("SUMMARY:Renew passport\\, urgently\r\n"));
    // 3 is already high, so it stays.
    assert!(after.contains("PRIORITY:3\r\n"));

    store.update_task(&href("apple_reminder"), &[TaskField::Description("Short".into())]).unwrap();
    let after = ics(&store, "apple_reminder");
    // The VALARM DESCRIPTION is a different component and survives.
    assert_kept(
        FIXTURES[1].1,
        &after.replace("DESCRIPTION:Short\r\n", ""),
        &["DTSTAMP", "LAST-MODIFIED", "DESCRIPTION:A long"],
    );
    assert!(after.contains("DESCRIPTION:Reminder\r\n"));
    let task = store.task(&href("apple_reminder"), BERLIN).unwrap();
    assert_eq!(task.description.as_deref(), Some("Short"));
}

#[test]
fn event_edits_keep_alarm_timezone_and_override() {
    let (_d, store) = store();
    store.update_event(&href("apple_event"), &[EventField::Location("Room 5".into())]).unwrap();
    let after = ics(&store, "apple_event");
    assert_kept(FIXTURES[3].1, &after, &["LOCATION", "DTSTAMP", "LAST-MODIFIED"]);
    assert!(after.contains("LOCATION:Room 5\r\n"));
    // The override's own DTSTAMP is untouched.
    assert_eq!(after.matches("DTSTAMP:20250301T120000Z").count(), 1);
}

#[test]
fn priority_bands() {
    assert_eq!(Priority::from_ical(Some(0)), Priority::None);
    assert_eq!(Priority::from_ical(None), Priority::None);
    for v in 1..=4 {
        assert_eq!(Priority::from_ical(Some(v)), Priority::High);
    }
    assert_eq!(Priority::from_ical(Some(5)), Priority::Medium);
    for v in 6..=9 {
        assert_eq!(Priority::from_ical(Some(v)), Priority::Low);
    }
    assert_eq!(Priority::High.to_ical(Some(2)), Some(2));
    assert_eq!(Priority::High.to_ical(Some(7)), Some(1));
    assert_eq!(Priority::Medium.to_ical(None), Some(5));
    assert_eq!(Priority::Low.to_ical(Some(6)), Some(6));
    assert_eq!(Priority::Low.to_ical(Some(5)), Some(9));
    assert_eq!(Priority::None.to_ical(Some(3)), None);

    let (_d, store) = store();
    store.update_task(&href("nextcloud_task"), &[TaskField::Priority(Priority::Medium)]).unwrap();
    assert!(ics(&store, "nextcloud_task").contains("PRIORITY:5\r\n"));
    store.update_task(&href("nextcloud_task"), &[TaskField::Priority(Priority::None)]).unwrap();
    assert!(!ics(&store, "nextcloud_task").contains("PRIORITY"));
}

#[test]
fn complete_and_reopen() {
    let (_d, store) = store();
    let h = href("nextcloud_task");
    store.complete_task(&h, true).unwrap();
    let done = ics(&store, "nextcloud_task");
    assert!(done.contains("STATUS:COMPLETED\r\n") && done.contains("PERCENT-COMPLETE:100\r\n"));
    assert!(done.contains("\r\nCOMPLETED:"));
    assert!(store.task(&h, BERLIN).unwrap().completed);
    store.complete_task(&h, false).unwrap();
    let open = ics(&store, "nextcloud_task");
    assert!(open.contains("STATUS:NEEDS-ACTION\r\n") && !open.contains("\r\nCOMPLETED:") && !open.contains("PERCENT"));
    assert_kept(FIXTURES[0].1, &open, &["STATUS", "PERCENT-COMPLETE", "DTSTAMP", "LAST-MODIFIED"]);
}

#[test]
fn completing_recurring_task_advances_it() {
    let (_d, store) = store();
    let h = href("tasksorg_recurring");
    store.complete_task(&h, true).unwrap();
    let after = ics(&store, "tasksorg_recurring");
    assert!(after.contains("DUE;VALUE=DATE:20250113\n"), "{after}");
    assert!(after.contains("DTSTART;VALUE=DATE:20250113\n"));
    assert!(after.contains("X-MOZ-SNOOZE-TIME:20250106T080000Z\n"));
    let task = store.task(&h, BERLIN).unwrap();
    assert!(!task.completed && task.recurring);
}

#[test]
fn recurrence_expansion_with_exdate_override_and_dst() {
    let (_d, store) = store();
    let days = store
        .events(NaiveDate::from_ymd_opt(2025, 3, 1).unwrap(), NaiveDate::from_ymd_opt(2025, 4, 30).unwrap(), BERLIN)
        .unwrap();
    let sync: Vec<(NaiveDate, String, String)> = days
        .iter()
        .flat_map(|d| d.occurrences.iter().map(move |o| (d.date, o)))
        .filter(|(_, o)| o.uid.starts_with("5A1B"))
        .map(|(d, o)| (d, o.start.naive().format("%H:%M").to_string(), o.summary.clone()))
        .collect();
    let day = |m, d| NaiveDate::from_ymd_opt(2025, m, d).unwrap();
    assert_eq!(
        sync,
        vec![
            (day(3, 3), "15:00".into(), "Weekly sync".into()),
            // New York is on daylight time, Berlin not yet.
            (day(3, 10), "14:00".into(), "Weekly sync".into()),
            (day(3, 24), "16:00".into(), "Weekly sync (moved)".into()),
            (day(3, 31), "15:00".into(), "Weekly sync".into()),
            (day(4, 7), "15:00".into(), "Weekly sync".into()),
        ]
    );
    let first = &days[0];
    assert_eq!(first.date, day(3, 3));
    assert_eq!(first.occurrences[0].summary, "Conference");
    assert!(first.occurrences[0].all_day);
    assert_eq!(days[1].date, day(3, 4));
    assert_eq!(days[1].occurrences[0].summary, "Conference");
    let o = &first.occurrences[1];
    assert_eq!(o.repeat, Repeat::Custom);
    assert_eq!(o.location.as_deref(), Some("Room 4, Building B"));
    assert_eq!(o.end.naive().format("%H:%M").to_string(), "16:00");
}

#[test]
fn delete_occurrence_adds_exdate_and_drops_override() {
    let (_d, store) = store();
    let h = href("apple_event");
    let rid = When::DateTime {
        at: NaiveDate::from_ymd_opt(2025, 3, 24).unwrap().and_hms_opt(9, 0, 0).unwrap(),
        tz: Some("America/New_York".into()),
    };
    store.delete_occurrence(&h, &rid).unwrap();
    let after = ics(&store, "apple_event");
    assert!(after.contains("EXDATE;TZID=America/New_York:20250324T090000\r\n"), "{after}");
    assert!(!after.contains("RECURRENCE-ID"));
    let days = store
        .events(NaiveDate::from_ymd_opt(2025, 3, 20).unwrap(), NaiveDate::from_ymd_opt(2025, 3, 26).unwrap(), BERLIN)
        .unwrap();
    assert!(days.iter().all(|d| d.occurrences.iter().all(|o| !o.uid.starts_with("5A1B"))));
}

#[test]
fn new_event_with_zone_gets_vtimezone_and_repeat() {
    let (_d, store) = store();
    let at = NaiveDate::from_ymd_opt(2025, 6, 2).unwrap().and_hms_opt(18, 30, 0).unwrap();
    let fields = [
        EventField::Summary("Choir".into()),
        EventField::Start(When::DateTime { at, tz: Some("Europe/Berlin".into()) }),
        EventField::End(Some(When::DateTime { at: at + chrono::Duration::hours(2), tz: Some("Europe/Berlin".into()) })),
        EventField::Repeat(Repeat::Weekly),
    ];
    let h = store.create_event(None, &fields).unwrap();
    let text = store.object(Kind::Calendar, &h).unwrap().unwrap().1.text;
    assert!(text.contains("BEGIN:VTIMEZONE\r\nTZID:Europe/Berlin\r\n"));
    assert!(text.contains("DTSTART;TZID=Europe/Berlin:20250602T183000\r\nDTEND;TZID=Europe/Berlin:20250602T203000"));
    assert!(text.contains("RRULE:FREQ=WEEKLY\r\n"));
    let ev = store.event(&h, Tz::UTC).unwrap();
    assert_eq!(ev.repeat, Repeat::Weekly);
    assert_eq!(ev.start.naive().format("%H:%M").to_string(), "16:30");
    let days = store
        .events(NaiveDate::from_ymd_opt(2025, 6, 1).unwrap(), NaiveDate::from_ymd_opt(2025, 6, 30).unwrap(), BERLIN)
        .unwrap();
    assert_eq!(days.iter().filter(|d| d.occurrences.iter().any(|o| o.summary == "Choir")).count(), 5);
}

#[test]
fn grouping_by_due() {
    let (_d, store) = store();
    let now = Utc.with_ymd_and_hms(2025, 1, 20, 17, 0, 0).unwrap(); // 18:00 in Berlin
    let date = |d| When::Date { date: NaiveDate::from_ymd_opt(2025, 1, d).unwrap() };
    let at = |d, h| When::DateTime {
        at: NaiveDate::from_ymd_opt(2025, 1, d).unwrap().and_hms_opt(h, 0, 0).unwrap(),
        tz: Some("Europe/Berlin".into()),
    };
    for (summary, due) in [
        ("yesterday", Some(date(19))),
        ("today", Some(date(20))),
        ("tonight", Some(at(20, 21))),
        ("tomorrow", Some(at(21, 9))),
        ("someday", None),
    ] {
        store.create_task(None, &[TaskField::Summary(summary.into()), TaskField::Due(due)]).unwrap();
    }
    let groups = store.tasks(&TaskFilter::default(), now, BERLIN).unwrap();
    let names = |ts: &[crate::Task]| ts.iter().map(|t| t.summary.clone()).collect::<Vec<_>>();
    // Fixtures: plants due on the 6th, the passport at 17:00 today (past), the dentist tomorrow.
    assert_eq!(names(&groups.overdue), ["Water the plants", "yesterday", "Renew passport"]);
    assert_eq!(names(&groups.today), ["today", "tonight"]);
    assert_eq!(names(&groups.upcoming), ["Call the dentist", "tomorrow"]);
    assert_eq!(names(&groups.no_date), ["someday"]);

    // A daily note's list: its day; today's also carries everything overdue.
    let day = |d| NaiveDate::from_ymd_opt(2025, 1, d).unwrap();
    let on = |d| names(&store.tasks_on(day(d), now, BERLIN).unwrap());
    assert_eq!(on(20), ["Water the plants", "yesterday", "Renew passport", "today", "tonight"]);
    assert_eq!(on(21), ["Call the dentist", "tomorrow"]);
    assert_eq!(on(19), ["yesterday"]);
    assert!(on(25).is_empty());

    store.complete_task(&href("apple_reminder"), true).unwrap();
    let groups = store.tasks(&TaskFilter::default(), now, BERLIN).unwrap();
    assert_eq!(names(&groups.upcoming), ["tomorrow"]);
    let all = store.tasks(&TaskFilter { calendar: Some(CAL.into()), show_completed: true }, now, BERLIN).unwrap();
    // Completed tasks leave their date groups for their own, most recently completed first.
    assert_eq!(names(&all.upcoming), ["tomorrow"]);
    assert_eq!(all.completed.first().map(|t| t.summary.as_str()), Some("Call the dentist"));
    assert!(all.completed[0].completed_at.is_some());
    assert!(all.completed.windows(2).all(|w| w[0].completed_at >= w[1].completed_at));
    store.set_visible(CAL, false).unwrap();
    assert!(store.tasks(&TaskFilter::default(), now, BERLIN).unwrap().overdue.is_empty());
}

#[test]
fn subtasks_mark_their_parent() {
    let (_d, store) = store();
    let parent = store.create_task(None, &[TaskField::Summary("Trip".into())]).unwrap();
    let uid = store.task(&parent, BERLIN).unwrap().uid;
    let child =
        store.create_task(None, &[TaskField::Summary("Pack".into()), TaskField::Parent(Some(uid.clone()))]).unwrap();
    assert_eq!(store.task(&child, BERLIN).unwrap().parent.as_deref(), Some(uid.as_str()));
    let groups = store.tasks(&TaskFilter::default(), Utc::now(), BERLIN).unwrap();
    assert!(groups.no_date.iter().any(|t| t.href == parent && t.has_children));
    // The Nextcloud fixture's parent link survives, a new one replaces it.
    assert_eq!(
        store.task(&href("nextcloud_task"), BERLIN).unwrap().parent.as_deref(),
        Some("a1a1a1a1-0000-4000-8000-000000000000")
    );
}

#[test]
fn pending_queue() {
    let (_d, store) = store();
    let ops = |s: &Store| s.pending(Kind::Calendar).unwrap().into_iter().map(|p| p.op).collect::<Vec<_>>();
    let h = store.create_task(None, &[TaskField::Summary("Local".into())]).unwrap();
    store.update_task(&h, &[TaskField::Summary("Local 2".into())]).unwrap();
    assert_eq!(ops(&store), ["create", "update"]);
    // Never pushed: deleting it leaves nothing to send.
    store.delete_task(&h).unwrap();
    assert!(ops(&store).is_empty());

    store.update_task(&href("apple_reminder"), &[TaskField::Summary("x".into())]).unwrap();
    store.delete_task(&href("apple_reminder")).unwrap();
    let pending = store.pending(Kind::Calendar).unwrap();
    assert_eq!(pending.len(), 1);
    assert_eq!((pending[0].op.as_str(), pending[0].payload.as_deref()), ("delete", Some("\"1\"")));

    let moved = store.move_object(&href("nextcloud_task"), CAL).unwrap();
    assert_eq!(ops(&store), ["delete", "create", "delete"]);
    assert_eq!(store.task(&moved, BERLIN).unwrap().summary, "Renew passport");
}

#[tokio::test]
async fn offline_sync_keeps_the_queue() {
    let (_d, store) = store();
    store.create_task(None, &[TaskField::Summary("Offline".into())]).unwrap();
    store.update_task(&href("nextcloud_task"), &[TaskField::Summary("Edited offline".into())]).unwrap();
    // Port 9 (discard) is closed on test machines: every request fails to connect.
    let client = bedrock_dav::Client::new("http://127.0.0.1:9/", "u", "p").unwrap();
    assert!(store.sync(&client).await.is_err());
    assert_eq!(store.pending_count().unwrap(), 2);
    assert_eq!(store.task(&href("nextcloud_task"), BERLIN).unwrap().summary, "Edited offline");
}

#[test]
fn conflict_replays_field_edit_onto_server_copy() {
    // The server copy gained a new description and category since the local edit's base.
    let server =
        FIXTURES[0].1.replace("CLASS:PUBLIC", "CLASS:PRIVATE").replace("Bring two photos", "Bring three photos");
    let mut doc = Document::parse(&server);
    let change = Change::Task(vec![TaskField::Summary("Renew passport now".into())]);
    model::apply(&mut doc, &change, Utc::now()).unwrap();
    let merged = doc.serialize();
    assert!(merged.contains("SUMMARY:Renew passport now\r\n"));
    assert!(merged.contains("Bring three photos") && merged.contains("CLASS:PRIVATE"));
    // A pending change survives its queue round trip.
    let json = serde_json::to_string(&change).unwrap();
    assert_eq!(serde_json::from_str::<Change>(&json).unwrap(), change);
}

#[test]
fn store_and_sync_future_are_send() {
    fn send<T: Send + Sync>(_: &T) {}
    fn send_future<T: Send>(_: &T) {}
    let (_d, store) = store();
    let client = bedrock_dav::Client::new("http://127.0.0.1:9/", "u", "p").unwrap();
    send(&store);
    send_future(&store.sync(&client));
}

const BOOK: &str = "/remote.php/dav/addressbooks/users/test/contacts/";

const CARDS: [(&str, &str); 4] = [
    ("nextcloud_leon", include_str!("../tests/fixtures/nextcloud_leon.vcf")),
    ("apple_contact", include_str!("../tests/fixtures/apple_contact.vcf")),
    ("v4_contact", include_str!("../tests/fixtures/v4_contact.vcf")),
    ("apple_group", include_str!("../tests/fixtures/apple_group.vcf")),
];

fn card_href(name: &str) -> String {
    format!("{BOOK}{name}.vcf")
}

fn book_store() -> (tempfile::TempDir, Store) {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(&dir.path().join("cal.db")).unwrap();
    let book = AddressBook { href: BOOK.into(), name: Some("Contacts".into()), sync_token: None, ctag: None };
    store.set_books(&[book]).unwrap();
    let cards: Vec<Fetched> = CARDS
        .iter()
        .map(|(name, vcf)| Fetched { href: card_href(name), etag: "\"1\"".into(), text: (*vcf).into() })
        .collect();
    store.pulled(Kind::Contacts, BOOK, &cards, &[]).unwrap();
    (dir, store)
}

fn vcf(store: &Store, name: &str) -> String {
    store.object(Kind::Contacts, &card_href(name)).unwrap().unwrap().1.text
}

fn task_reminders(store: &Store, name: &str) -> Vec<Reminder> {
    store.task(&href(name), BERLIN).unwrap().reminders
}

#[test]
fn reminders_are_read_relative_to_due_or_absolute() {
    let (_d, store) = store();
    let at = Utc.with_ymd_and_hms(2025, 1, 21, 8, 0, 0).unwrap();
    assert_eq!(task_reminders(&store, "apple_reminder"), [Reminder::At { at }]);
    assert_eq!(task_reminders(&store, "tasksorg_recurring"), [Reminder::Before { minutes: 0 }]);
    assert!(task_reminders(&store, "nextcloud_task").is_empty());
    // An audio alarm is not one the app manages.
    assert!(store.event(&href("apple_event"), BERLIN).unwrap().reminders.is_empty());
}

#[test]
fn reminder_edits_keep_unchanged_alarms_byte_for_byte() {
    let (_d, store) = store();
    let wanted = vec![Reminder::Before { minutes: 15 }, Reminder::Before { minutes: 1440 }];
    store.update_task(&href("nextcloud_task"), &[TaskField::Reminders(wanted.clone())]).unwrap();
    let after = ics(&store, "nextcloud_task");
    assert_kept(FIXTURES[0].1, &after, &["DTSTAMP", "LAST-MODIFIED"]);
    assert!(after.contains(
        "BEGIN:VALARM\r\nACTION:DISPLAY\r\nDESCRIPTION:Reminder\r\nTRIGGER;RELATED=END:-PT15M\r\nEND:VALARM\r\n"
    ));
    assert!(after.contains("TRIGGER;RELATED=END:-P1D\r\n"));
    assert_eq!(task_reminders(&store, "nextcloud_task"), wanted);

    // The existing absolute alarm stays as Apple wrote it; one more is added.
    let at = Utc.with_ymd_and_hms(2025, 1, 21, 8, 0, 0).unwrap();
    let wanted = vec![Reminder::At { at }, Reminder::At { at: at + chrono::Duration::hours(2) }];
    store.update_task(&href("apple_reminder"), &[TaskField::Reminders(wanted.clone())]).unwrap();
    let after = ics(&store, "apple_reminder");
    assert_kept(FIXTURES[1].1, &after, &["DTSTAMP", "LAST-MODIFIED"]);
    assert!(after.contains("TRIGGER;VALUE=DATE-TIME:20250121T100000Z\r\n"));
    assert_eq!(task_reminders(&store, "apple_reminder"), wanted);
    store.update_task(&href("apple_reminder"), &[TaskField::Reminders(Vec::new())]).unwrap();
    assert!(!ics(&store, "apple_reminder").contains("VALARM"));

    // Re-saving the same reminders changes nothing in the alarm.
    let same = task_reminders(&store, "tasksorg_recurring");
    store.update_task(&href("tasksorg_recurring"), &[TaskField::Reminders(same)]).unwrap();
    assert_kept(FIXTURES[2].1, &ics(&store, "tasksorg_recurring"), &["DTSTAMP", "LAST-MODIFIED"]);
}

#[test]
fn event_reminders_sit_beside_foreign_alarms() {
    let (_d, store) = store();
    store.update_event(&href("apple_event"), &[EventField::Reminders(vec![Reminder::Before { minutes: 30 }])]).unwrap();
    let after = ics(&store, "apple_event");
    assert_kept(FIXTURES[3].1, &after, &["DTSTAMP:20250301T120000Z\r\nSEQUENCE:2", "LAST-MODIFIED"]);
    assert!(after.contains("ACTION:AUDIO\r\n") && after.contains("TRIGGER;RELATED=START:-PT30M\r\n"));
    assert_eq!(store.event(&href("apple_event"), BERLIN).unwrap().reminders, [Reminder::Before { minutes: 30 }]);

    let at = NaiveDate::from_ymd_opt(2025, 6, 2).unwrap().and_hms_opt(18, 0, 0).unwrap();
    let fields = [
        EventField::Summary("Dentist".into()),
        EventField::Start(When::DateTime { at, tz: Some("Europe/Berlin".into()) }),
        EventField::Reminders(vec![Reminder::Before { minutes: 0 }, Reminder::Before { minutes: 60 }]),
    ];
    let h = store.create_event(None, &fields).unwrap();
    let text = store.object(Kind::Calendar, &h).unwrap().unwrap().1.text;
    assert!(text.contains("TRIGGER;RELATED=START:PT0S\r\n") && text.contains("TRIGGER;RELATED=START:-PT1H\r\n"));
    // A trigger relative to the end reads as minutes before the start.
    let end_related = FIXTURES[4].1.replace(
        "END:VEVENT",
        "BEGIN:VALARM\r\nACTION:DISPLAY\r\nDESCRIPTION:x\r\nTRIGGER;RELATED=END:-P1D\r\nEND:VALARM\r\nEND:VEVENT",
    );
    let doc = Document::parse(&end_related);
    let ev = model::event(&doc, "h", CAL, BERLIN).unwrap();
    // The two-day event ends on the 5th, so a day before the end is a day after the start.
    assert_eq!(ev.reminders, [Reminder::Before { minutes: -1440 }]);
}

#[test]
fn vcards_round_trip_byte_identical() {
    for (name, text) in CARDS {
        assert_eq!(Document::parse(text).serialize(), text, "{name}");
    }
}

#[test]
fn contacts_read_nextcloud_apple_and_v4() {
    let (_d, store) = book_store();
    let leon = store.contact(&card_href("nextcloud_leon")).unwrap();
    assert_eq!(
        (leon.full_name.as_str(), leon.org.as_deref(), leon.title.as_deref()),
        ("Leon Green", Some("Company"), Some("Manager"))
    );
    assert_eq!(leon.emails, [TypedValue { value: "leon@example.com".into(), types: vec!["home".into()] }]);
    assert_eq!(leon.phones[0].types, ["home", "voice"]);
    assert_eq!(leon.addresses[0].street, "123 Street Street");
    assert_eq!(leon.addresses[0].country, "Country");
    assert_eq!(leon.birthday, Some(Birthday { year: Some(2000), month: 1, day: 1 }));
    assert_eq!(leon.url.as_deref(), Some("www.nextcloud.com"));
    assert!(leon.has_photo);

    let johnny = store.contact(&card_href("apple_contact")).unwrap();
    assert_eq!(johnny.name.family, "Appleseed");
    assert_eq!(johnny.name.prefix, "Dr.");
    assert_eq!(johnny.org.as_deref(), Some("Apple Inc."));
    assert_eq!(johnny.emails[0].types, ["home", "pref"]);
    assert_eq!(johnny.addresses[0].country, "United States");
    assert_eq!(johnny.url.as_deref(), Some("https://example.invalid/orchard"));
    assert_eq!(johnny.birthday, Some(Birthday { year: None, month: 4, day: 15 }));
    assert_eq!(johnny.note.as_deref(), Some("Plants trees, mostly apples.\nSecond line."));
    assert_eq!(johnny.groups, ["Friends", "Gardening"]);

    let jane = store.contact(&card_href("v4_contact")).unwrap();
    assert_eq!(
        jane.phones,
        [TypedValue { value: "+49-30-1234567".into(), types: vec!["cell".into(), "voice".into()] }]
    );
    assert_eq!(jane.birthday, Some(Birthday { year: None, month: 4, day: 15 }));
    assert!(jane.has_photo);
}

#[test]
fn contact_search_groups_and_visibility() {
    let (_d, store) = book_store();
    let names = |v: Vec<crate::ContactSummary>| v.into_iter().map(|c| c.full_name).collect::<Vec<_>>();
    assert_eq!(
        names(store.contacts(None, None).unwrap()),
        ["Dr. Johnny Appleseed Jr.", "Jane Q. Public", "Leon Green"]
    );
    assert_eq!(names(store.contacts(Some("leo GRE"), None).unwrap()), ["Leon Green"]);
    assert_eq!(names(store.contacts(Some("apple inc"), None).unwrap()), ["Dr. Johnny Appleseed Jr."]);
    assert_eq!(names(store.contacts(Some("5550100199"), None).unwrap()), ["Dr. Johnny Appleseed Jr."]);
    assert_eq!(names(store.contacts(Some("example.invalid"), None).unwrap()).len(), 2);
    assert_eq!(store.groups().unwrap(), ["Book club", "Colleagues", "Friends", "Gardening"]);
    assert_eq!(names(store.contacts(None, Some("friends")).unwrap()), ["Dr. Johnny Appleseed Jr."]);
    assert_eq!(names(store.contacts(None, Some("Book club")).unwrap()), ["Jane Q. Public"]);
    assert_eq!(names(store.contacts(Some("leon"), Some("Friends")).unwrap()), Vec::<String>::new());
    assert_eq!(store.default_book().unwrap().as_deref(), Some(BOOK));
    store.set_book_visible(BOOK, false).unwrap();
    assert!(store.contacts(None, None).unwrap().is_empty() && store.groups().unwrap().is_empty());
    assert_eq!(store.default_book().unwrap(), None);
}

#[test]
fn contact_edits_are_lossless() {
    let (_d, store) = book_store();
    let leon = card_href("nextcloud_leon");
    let mut emails = store.contact(&leon).unwrap().emails;
    emails.push(TypedValue { value: "leon@work.example".into(), types: vec!["work".into()] });
    store
        .update_contact(
            &leon,
            &[
                ContactField::Title("Director".into()),
                ContactField::Emails(emails),
                ContactField::Groups(vec!["VIP".into()]),
            ],
        )
        .unwrap();
    let after = vcf(&store, "nextcloud_leon");
    assert_kept(CARDS[0].1, &after, &["TITLE", "REV"]);
    assert!(after.contains("EMAIL;TYPE=HOME:leon@example.com\r\nEMAIL;TYPE=WORK:leon@work.example\r\n"), "{after}");
    assert!(after.contains("TITLE:Director\r\n") && after.contains("CATEGORIES:VIP\r\n"));
    assert_eq!(store.contacts(None, Some("VIP")).unwrap().len(), 1);

    store.update_contact(&leon, &[ContactField::FullName("Leon A. Greene".into())]).unwrap();
    let after = vcf(&store, "nextcloud_leon");
    assert!(after.contains("FN:Leon A. Greene\r\n") && after.contains("N:Greene;Leon;A.;;\r\n"));

    // Removing an Apple email takes its label along; the rest stays byte for byte.
    let johnny = card_href("apple_contact");
    let first = store.contact(&johnny).unwrap().emails[0].clone();
    store.update_contact(&johnny, &[ContactField::Emails(vec![first])]).unwrap();
    let after = vcf(&store, "apple_contact");
    assert!(!after.contains("item2."));
    assert_kept(CARDS[1].1, &after, &["item2.", "REV"]);

    let jane = card_href("v4_contact");
    store
        .update_contact(&jane, &[ContactField::Birthday(Some(Birthday { year: Some(1990), month: 4, day: 15 }))])
        .unwrap();
    let after = vcf(&store, "v4_contact");
    assert!(after.contains("\nBDAY:19900415\n"));
    assert_kept(CARDS[2].1, &after, &["BDAY", "REV"]);

    // Saving unchanged values is byte-identical, REV included.
    let before = vcf(&store, "apple_contact");
    let c = store.contact(&johnny).unwrap();
    let same = [
        ContactField::FullName(c.full_name),
        ContactField::Org(c.org.unwrap_or_default()),
        ContactField::Emails(c.emails),
        ContactField::Phones(c.phones),
        ContactField::Addresses(c.addresses),
        ContactField::Birthday(c.birthday),
        ContactField::Url(c.url.unwrap_or_default()),
        ContactField::Note(c.note.unwrap_or_default()),
        ContactField::Groups(c.groups),
    ];
    store.update_contact(&johnny, &same).unwrap();
    assert_eq!(vcf(&store, "apple_contact"), before);
}

#[test]
fn contact_create_and_delete_queue() {
    let (_d, store) = book_store();
    let fields = [
        ContactField::FullName("Ada Lovelace".into()),
        ContactField::Emails(vec![TypedValue { value: "ada@example.invalid".into(), types: vec!["work".into()] }]),
        ContactField::Birthday(Some(Birthday { year: None, month: 12, day: 10 })),
    ];
    let h = store.create_contact(None, &fields).unwrap();
    let text = store.object(Kind::Contacts, &h).unwrap().unwrap().1.text;
    assert!(text.starts_with("BEGIN:VCARD\r\nVERSION:3.0\r\n"));
    assert!(text.contains("FN:Ada Lovelace\r\nN:Lovelace;Ada;;;\r\n"), "{text}");
    assert!(text.contains("EMAIL;TYPE=WORK:ada@example.invalid\r\n"));
    assert!(text.contains("BDAY;X-APPLE-OMIT-YEAR=1604:1604-12-10\r\n"));
    let ops = |s: &Store| s.pending(Kind::Contacts).unwrap().into_iter().map(|p| p.op).collect::<Vec<_>>();
    assert_eq!(ops(&store), ["create"]);
    assert_eq!(store.pending_count().unwrap(), 1);
    store.delete_contact(&h).unwrap();
    assert!(ops(&store).is_empty());
    store.delete_contact(&card_href("nextcloud_leon")).unwrap();
    assert_eq!(ops(&store), ["delete"]);
    assert!(store.contact(&card_href("nextcloud_leon")).is_err());
}

/// Switching accounts must never show, or push, the previous account's items.
#[test]
fn bind_drops_another_accounts_cache_and_queue() {
    let (_d, store) = store();
    assert!(store.bind("https://a.example|alice").unwrap(), "unowned cache is cleared");
    store
        .set_calendars(&[Collection {
            href: CAL.into(),
            name: Some("Test".into()),
            color: None,
            components: vec!["VTODO".into()],
            sync_token: None,
            ctag: None,
        }])
        .unwrap();
    store.create_task(Some(CAL), &[TaskField::Summary("Alice's".into())]).unwrap();
    assert!(!store.bind("https://a.example|alice").unwrap(), "same owner keeps everything");
    assert_eq!(store.pending(Kind::Calendar).unwrap().len(), 1);

    assert!(store.bind("https://b.example|bob").unwrap());
    assert!(store.calendars().unwrap().is_empty());
    assert!(store.pending(Kind::Calendar).unwrap().is_empty());
    assert!(store.setting("home").unwrap().is_none());
    assert_eq!(store.setting("owner").unwrap().as_deref(), Some("https://b.example|bob"));
}

#[test]
fn new_tasks_default_to_tomorrow_at_nine() {
    // 23:30 local: "tomorrow" counts from the local date, not the UTC one.
    let now = BERLIN.with_ymd_and_hms(2026, 12, 17, 23, 30, 0).unwrap().with_timezone(&chrono::Utc);
    let nine = chrono::NaiveTime::from_hms_opt(9, 0, 0);
    let fields = crate::with_default_due(&[TaskField::Summary("x".into())], now, BERLIN, Some(1), nine);
    let want = When::DateTime {
        at: NaiveDate::from_ymd_opt(2026, 12, 18).unwrap().and_hms_opt(9, 0, 0).unwrap(),
        tz: Some("Europe/Berlin".into()),
    };
    assert_eq!(fields[1], TaskField::Due(Some(want)));
    // A due given by the creator, even "none", is kept.
    let given = [TaskField::Due(None)];
    assert_eq!(crate::with_default_due(&given, now, BERLIN, Some(1), nine), given);
    // All-day when no time is set; nothing when no default is set.
    let date = crate::with_default_due(&[], now, BERLIN, Some(0), None);
    assert_eq!(date, [TaskField::Due(Some(When::Date { date: NaiveDate::from_ymd_opt(2026, 12, 17).unwrap() }))]);
    assert!(crate::with_default_due(&[], now, BERLIN, None, nine).is_empty());
}

#[test]
fn daily_note_tasks_are_due_later_that_day() {
    let local = |h, m| BERLIN.with_ymd_and_hms(2026, 12, 17, h, m, 0).unwrap().with_timezone(&Utc);
    let at = |d, h, m| When::DateTime {
        at: NaiveDate::from_ymd_opt(2026, 12, d).unwrap().and_hms_opt(h, m, 0).unwrap(),
        tz: Some("Europe/Berlin".into()),
    };
    let today = NaiveDate::from_ymd_opt(2026, 12, 17).unwrap();
    let nine = chrono::NaiveTime::from_hms_opt(9, 0, 0);
    // Today: the next full hour after two hours from now.
    assert_eq!(crate::day_task_due(today, local(14, 20), BERLIN, nine), at(17, 17, 0));
    assert_eq!(crate::day_task_due(today, local(14, 0), BERLIN, nine), at(17, 17, 0));
    // Late in the day it stays on the day.
    assert_eq!(crate::day_task_due(today, local(22, 30), BERLIN, nine), at(17, 23, 59));
    // Another day: its default time, or all day without one.
    let tomorrow = today.succ_opt().unwrap();
    assert_eq!(crate::day_task_due(tomorrow, local(14, 20), BERLIN, nine), at(18, 9, 0));
    assert_eq!(crate::day_task_due(tomorrow, local(14, 20), BERLIN, None), When::Date { date: tomorrow });
}
