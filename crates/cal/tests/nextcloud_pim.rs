//! Reminders and contacts end to end against the owner's Nextcloud test account:
//! `set -a; source dev/.env.test; set +a; cargo test -p bedrock-cal -- --ignored`.
//! Works inside the existing TESTCALENDAR and TESTCARD; everything it creates carries a marker
//! and is removed afterwards, even when an assertion fails.

// The whole file is test code, but clippy only exempts `#[test]` functions, not their helpers.
#![allow(clippy::unwrap_used)]

use std::path::Path;

use bedrock_cal::{Birthday, ContactField, EventField, Reminder, Store, TaskField, TaskFilter, TypedValue, When};
use bedrock_dav::{Client, caldav, carddav};
use chrono::{Duration, Timelike, Utc};
use chrono_tz::Tz;

const LOCAL: Tz = Tz::Europe__Berlin;

fn env(key: &str) -> String {
    std::env::var(key).unwrap_or_else(|_| panic!("{key} is not set; source dev/.env.test"))
}

fn client() -> Client {
    Client::new(&env("BEDROCK_NC_URL"), &env("BEDROCK_NC_USER"), &env("BEDROCK_NC_PASS")).unwrap()
}

struct Targets {
    calendar: String,
    card: String,
    contacts: String,
}

async fn targets(client: &Client) -> Targets {
    let home = caldav::calendar_home(client).await.unwrap();
    let cals = caldav::calendars(client, &home).await.unwrap();
    let calendar = cals.into_iter().find(|c| c.name.as_deref() == Some("TESTCALENDAR")).unwrap().href;
    let card_home = carddav::addressbook_home(client).await.unwrap();
    let books = carddav::address_books(client, &card_home).await.unwrap();
    let book = |name: &str| books.iter().find(|b| b.name.as_deref() == Some(name)).unwrap().href.clone();
    Targets { calendar, card: book("TESTCARD"), contacts: book("Contacts") }
}

/// A device: its own database, using only the test calendar and both test address books.
async fn device(dir: &Path, name: &str, client: &Client, t: &Targets) -> Store {
    let store = Store::open(&dir.join(format!("{name}.db"))).unwrap();
    store.sync(client).await.unwrap();
    for c in store.calendars().unwrap() {
        store.set_visible(&c.href, c.href == t.calendar).unwrap();
    }
    for b in store.address_books().unwrap() {
        store.set_book_visible(&b.href, b.href == t.card || b.href == t.contacts).unwrap();
    }
    store.set_default_task_list(&t.calendar).unwrap();
    store.set_default_book(&t.card).unwrap();
    store
}

#[tokio::test]
#[ignore = "needs the Nextcloud test account"]
async fn nextcloud_reminders_and_contacts() {
    let client = client();
    let t = targets(&client).await;
    let marker = format!("bedrock-it-{}", uuid::Uuid::new_v4());
    let run =
        tokio::spawn(scenario(client.clone(), t.calendar.clone(), t.card.clone(), t.contacts.clone(), marker.clone()))
            .await;
    let swept = sweep(&client, &t, &marker).await;
    if let Err(panic) = run {
        std::panic::resume_unwind(panic.into_panic());
    }
    assert_eq!(swept, 0, "the scenario left objects behind");
}

/// Deletes every object in the test collections that carries `marker`; returns how many.
async fn sweep(client: &Client, t: &Targets, marker: &str) -> usize {
    let mut n = 0;
    for col in [&t.calendar, &t.card] {
        let hrefs: Vec<String> = caldav::etags(client, col).await.unwrap().into_iter().map(|(h, _)| h).collect();
        let texts: Vec<(String, String)> = if col == &t.calendar {
            caldav::multiget(client, col, &hrefs).await.unwrap().into_iter().map(|o| (o.href, o.ics)).collect()
        } else {
            carddav::multiget(client, col, &hrefs).await.unwrap().into_iter().map(|c| (c.href, c.vcf)).collect()
        };
        for (href, _) in texts.into_iter().filter(|(_, text)| text.contains(marker)) {
            caldav::delete(client, &href, None).await.unwrap();
            n += 1;
        }
    }
    n
}

async fn scenario(client: Client, calendar: String, card: String, contacts: String, marker: String) {
    let t = Targets { calendar, card, contacts };
    let dir = tempfile::tempdir().unwrap();
    let a = device(dir.path(), "a", &client, &t).await;
    let b = device(dir.path(), "b", &client, &t).await;

    // Discovery through the store found the owner's collections.
    assert!(a.calendars().unwrap().iter().any(|c| c.href == t.calendar && c.name == "TESTCALENDAR"));
    let books: Vec<String> = a.address_books().unwrap().into_iter().map(|b| b.name).collect();
    assert!(books.contains(&"TESTCARD".to_owned()) && books.contains(&"Contacts".to_owned()), "{books:?}");
    let leon = a.contacts(Some("leon gre"), None).unwrap();
    assert_eq!(leon.len(), 1);
    assert_eq!(a.contact(&leon[0].href).unwrap().emails[0].value, "leon@example.com");
    assert!(a.contact(&leon[0].href).unwrap().has_photo);
    assert_eq!(a.contacts(Some("testcontact"), None).unwrap().len(), 1);

    // A task and an event with reminders reach the server as alarms and read back on B.
    let now = Utc::now().with_timezone(&LOCAL);
    let due = When::DateTime {
        at: (now.date_naive() + Duration::days(3)).and_hms_opt(17, 0, 0).unwrap(),
        tz: Some(LOCAL.name().into()),
    };
    let at = (Utc::now() + Duration::days(2)).with_nanosecond(0).unwrap().with_second(0).unwrap();
    let task_reminders = vec![Reminder::Before { minutes: 15 }, Reminder::At { at }];
    let task = a
        .create_task(
            None,
            &[
                TaskField::Summary(format!("Task {marker}")),
                TaskField::Due(Some(due)),
                TaskField::Reminders(task_reminders.clone()),
            ],
        )
        .unwrap();
    let start = (now.date_naive() + Duration::days(4)).and_hms_opt(9, 0, 0).unwrap();
    let event_reminders = vec![Reminder::Before { minutes: 30 }, Reminder::Before { minutes: 1440 }];
    let event = a
        .create_event(
            Some(&t.calendar),
            &[
                EventField::Summary(format!("Event {marker}")),
                EventField::Start(When::DateTime { at: start, tz: Some(LOCAL.name().into()) }),
                EventField::End(Some(When::DateTime { at: start + Duration::hours(1), tz: Some(LOCAL.name().into()) })),
                EventField::Reminders(event_reminders.clone()),
            ],
        )
        .unwrap();
    assert_eq!(a.sync(&client).await.unwrap().pushed, 2);
    let server = caldav::get(&client, &task).await.unwrap().unwrap().ics;
    assert!(server.contains("BEGIN:VALARM") && server.contains("TRIGGER;RELATED=END:-PT15M"), "{server}");
    assert!(server.contains("TRIGGER;VALUE=DATE-TIME:"), "{server}");
    let server = caldav::get(&client, &event).await.unwrap().unwrap().ics;
    assert!(
        server.contains("TRIGGER;RELATED=START:-PT30M") && server.contains("TRIGGER;RELATED=START:-P1D"),
        "{server}"
    );
    b.sync(&client).await.unwrap();
    assert_eq!(b.task(&task, LOCAL).unwrap().reminders, task_reminders);
    assert_eq!(b.event(&event, LOCAL).unwrap().reminders, event_reminders);
    b.update_event(&event, &[EventField::Reminders(vec![Reminder::Before { minutes: 30 }])]).unwrap();
    b.sync(&client).await.unwrap();
    a.sync(&client).await.unwrap();
    assert_eq!(a.event(&event, LOCAL).unwrap().reminders, [Reminder::Before { minutes: 30 }]);
    let server = caldav::get(&client, &event).await.unwrap().unwrap().ics;
    assert_eq!(server.matches("BEGIN:VALARM").count(), 1, "{server}");
    let tasks = a.tasks(&TaskFilter { calendar: None, show_completed: true }, Utc::now(), LOCAL).unwrap();
    assert!(tasks.upcoming.iter().any(|x| x.href == task && x.reminders.len() == 2));

    // Contact create on A, group filter and edit on B, incremental pull back on A.
    let group = format!("Group {marker}");
    let fields = [
        ContactField::FullName(format!("Ada {marker}")),
        ContactField::Emails(vec![TypedValue { value: "ada@example.invalid".into(), types: vec!["work".into()] }]),
        ContactField::Birthday(Some(Birthday { year: Some(1815), month: 12, day: 10 })),
        ContactField::Groups(vec![group.clone()]),
    ];
    let ada = a.create_contact(None, &fields).unwrap();
    assert!(ada.starts_with(&t.card));
    assert_eq!(a.sync(&client).await.unwrap().pushed, 1);
    let server = carddav::get(&client, &ada).await.unwrap().unwrap().vcf;
    assert!(
        server.contains(&format!("CATEGORIES:Group {marker}"))
            && server.contains("EMAIL;TYPE=WORK:ada@example.invalid")
    );
    b.sync(&client).await.unwrap();
    let in_group = b.contacts(None, Some(&group)).unwrap();
    assert_eq!(in_group.iter().map(|c| c.href.as_str()).collect::<Vec<_>>(), [ada.as_str()]);
    assert!(b.groups().unwrap().contains(&group));
    assert!(b.contacts(Some("leon"), Some(&group)).unwrap().is_empty());
    let phones = vec![TypedValue { value: "+49 30 123456".into(), types: vec!["cell".into()] }];
    b.update_contact(&ada, &[ContactField::Phones(phones.clone())]).unwrap();
    b.sync(&client).await.unwrap();
    assert_eq!(a.sync(&client).await.unwrap().pulled, 1);
    assert_eq!(a.contact(&ada).unwrap().phones, phones);
    assert_eq!(a.contacts(Some("123456"), None).unwrap().len(), 1);

    // Properties the app does not edit survive a field edit on the server copy.
    let raw = format!(
        "BEGIN:VCARD\r\nVERSION:3.0\r\nUID:{marker}-raw\r\nFN:Raw {marker}\r\nN:{marker};Raw;;;\r\nX-BEDROCK-KEEP;X-P=1:kept\r\nPHOTO;ENCODING=b;TYPE=PNG:iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNkYPhfDwAChwGA60e6kgAAAABJRU5ErkJggg==\r\nCATEGORIES:Keep\r\nEND:VCARD\r\n"
    );
    let raw_href = format!("{}{marker}-raw.vcf", t.card);
    carddav::put(&client, &raw_href, &raw, carddav::Write::IfNoneMatch).await.unwrap();
    a.sync(&client).await.unwrap();
    a.update_contact(&raw_href, &[ContactField::Note("Edited".into())]).unwrap();
    a.sync(&client).await.unwrap();
    let server = carddav::get(&client, &raw_href).await.unwrap().unwrap().vcf;
    assert!(server.contains("X-BEDROCK-KEEP;X-P=1:kept") && server.contains("CATEGORIES:Keep"), "{server}");
    assert!(server.contains("PHOTO;ENCODING=b;TYPE=PNG:iVBORw0KGgo") && server.contains("NOTE:Edited"), "{server}");

    // 412: A edits the note while B already changed the title on the server.
    b.sync(&client).await.unwrap();
    a.update_contact(&ada, &[ContactField::Note("Note from A".into())]).unwrap();
    b.update_contact(&ada, &[ContactField::Title("Title from B".into())]).unwrap();
    b.sync(&client).await.unwrap();
    assert_eq!(a.sync(&client).await.unwrap().conflicts, 1);
    let server = carddav::get(&client, &ada).await.unwrap().unwrap().vcf;
    assert!(server.contains("NOTE:Note from A") && server.contains("TITLE:Title from B"), "{server}");

    // Incremental pull: nothing changed pulls nothing; a delete pulls exactly that.
    b.sync(&client).await.unwrap();
    assert_eq!(b.sync(&client).await.unwrap().pulled, 0);
    a.delete_contact(&raw_href).unwrap();
    a.sync(&client).await.unwrap();
    assert_eq!(b.sync(&client).await.unwrap().pulled, 1);
    assert!(b.contact(&raw_href).is_err());

    // Clean up through the app itself.
    a.delete_contact(&ada).unwrap();
    a.delete_task(&task).unwrap();
    a.delete_event(&event).unwrap();
    assert_eq!(a.sync(&client).await.unwrap().pushed, 3);
    assert!(carddav::get(&client, &ada).await.unwrap().is_none());
    assert!(caldav::get(&client, &task).await.unwrap().is_none());
    assert_eq!(a.pending_count().unwrap(), 0);
}
