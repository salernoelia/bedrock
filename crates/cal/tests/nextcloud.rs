//! End to end against a real, disposable Nextcloud account:
//! `set -a; source dev/.env.test; set +a; cargo test -p bedrock-cal -- --ignored`.
//! Works in its own new calendar and deletes it afterwards; other calendars are only read.

// The whole file is test code, but clippy only exempts `#[test]` functions, not their helpers.
#![allow(clippy::unwrap_used)]

use std::path::Path;

use bedrock_cal::{EventField, Priority, Repeat, Store, TaskField, TaskFilter, When};
use bedrock_dav::{Client, caldav};
use chrono::{Duration, Utc};
use chrono_tz::Tz;

const LOCAL: Tz = Tz::Europe__Berlin;

fn env(key: &str) -> String {
    std::env::var(key).unwrap_or_else(|_| panic!("{key} is not set; source dev/.env.test"))
}

fn client() -> Client {
    Client::new(&env("BEDROCK_NC_URL"), &env("BEDROCK_NC_USER"), &env("BEDROCK_NC_PASS")).unwrap()
}

/// A device: its own database, showing only the test calendar.
async fn device(dir: &Path, name: &str, client: &Client, calendar: &str) -> Store {
    let store = Store::open(&dir.join(format!("{name}.db"))).unwrap();
    store.sync(client).await.unwrap();
    for c in store.calendars().unwrap() {
        store.set_visible(&c.href, c.href == calendar).unwrap();
    }
    store
}

fn all_tasks(store: &Store) -> Vec<bedrock_cal::Task> {
    let g = store.tasks(&TaskFilter { calendar: None, show_completed: true }, Utc::now(), LOCAL).unwrap();
    [g.overdue, g.today, g.upcoming, g.no_date].concat()
}

#[tokio::test]
#[ignore = "needs a Nextcloud test account"]
async fn nextcloud_round_trip() {
    let client = client();
    let home = caldav::calendar_home(&client).await.unwrap();
    assert!(home.contains("/calendars/"), "{home}");
    let calendar = format!("{home}bedrock-test-{}/", uuid::Uuid::new_v4());
    caldav::mkcalendar(&client, &calendar, "Bedrock test", &["VTODO", "VEVENT"]).await.unwrap();

    let run = tokio::spawn(scenario(client.clone(), calendar.clone())).await;
    // Bypass the trash bin so the disposable calendar leaves no trace.
    let cleanup = client.request("DELETE", &calendar, &[("X-NC-CalDAV-No-Trashbin", "1")], None).await;
    if let Err(panic) = run {
        std::panic::resume_unwind(panic.into_panic());
    }
    cleanup.unwrap();
}

async fn scenario(client: Client, calendar: String) {
    let dir = tempfile::tempdir().unwrap();
    let a = device(dir.path(), "a", &client, &calendar).await;
    let b = device(dir.path(), "b", &client, &calendar).await;

    // Discovery found the new calendar with its component set.
    let cal = a.calendars().unwrap().into_iter().find(|c| c.href == calendar).unwrap();
    assert_eq!(cal.name, "Bedrock test");
    assert!(cal.components.contains(&"VTODO".to_owned()) && cal.components.contains(&"VEVENT".to_owned()));
    a.set_default_task_list(&calendar).unwrap();
    b.set_default_task_list(&calendar).unwrap();

    // Task: create on A, see it on B, edit and complete on B, see that on A.
    let due = When::Date { date: Utc::now().with_timezone(&LOCAL).date_naive() + Duration::days(2) };
    let fields =
        [TaskField::Summary("Buy milk".into()), TaskField::Due(Some(due.clone())), TaskField::Priority(Priority::High)];
    let task = a.create_task(None, &fields).unwrap();
    assert_eq!(a.sync(&client).await.unwrap().pushed, 1);
    let server = caldav::get(&client, &task).await.unwrap().unwrap();
    assert!(server.ics.contains("SUMMARY:Buy milk"));
    b.sync(&client).await.unwrap();
    let on_b = b.task(&task, LOCAL).unwrap();
    assert_eq!((on_b.summary.as_str(), on_b.priority, on_b.due.clone()), ("Buy milk", Priority::High, Some(due)));
    b.update_task(&task, &[TaskField::Summary("Buy oat milk".into())]).unwrap();
    b.complete_task(&task, true).unwrap();
    b.sync(&client).await.unwrap();
    a.sync(&client).await.unwrap();
    let on_a = a.task(&task, LOCAL).unwrap();
    assert!(on_a.completed);
    assert_eq!(on_a.summary, "Buy oat milk");
    assert!(all_tasks(&a).iter().any(|t| t.href == task && t.completed));

    // Recurring event with one deleted instance.
    let today = Utc::now().with_timezone(&LOCAL).date_naive();
    let start = (today + Duration::days(1)).and_hms_opt(10, 0, 0).unwrap();
    let fields = [
        EventField::Summary("Standup".into()),
        EventField::Start(When::DateTime { at: start, tz: Some(LOCAL.name().into()) }),
        EventField::End(Some(When::DateTime { at: start + Duration::minutes(15), tz: Some(LOCAL.name().into()) })),
        EventField::Repeat(Repeat::Daily),
    ];
    let event = a.create_event(Some(&calendar), &fields).unwrap();
    let second = When::DateTime { at: start + Duration::days(1), tz: Some(LOCAL.name().into()) };
    a.delete_occurrence(&event, &second).unwrap();
    a.sync(&client).await.unwrap();
    let server = caldav::get(&client, &event).await.unwrap().unwrap();
    assert!(server.ics.contains("RRULE:FREQ=DAILY") && server.ics.contains("EXDATE;TZID=Europe/Berlin:"));
    assert!(server.ics.contains("BEGIN:VTIMEZONE"));
    b.sync(&client).await.unwrap();
    let standups = |s: &Store| -> Vec<chrono::NaiveDate> {
        s.events(today, today + Duration::days(4), LOCAL)
            .unwrap()
            .into_iter()
            .filter(|d| d.occurrences.iter().any(|o| o.summary.starts_with("Standup")))
            .map(|d| d.date)
            .collect()
    };
    assert_eq!(standups(&b), [today + Duration::days(1), today + Duration::days(3), today + Duration::days(4)]);

    // Offline edits on A apply after reconnecting.
    let offline = Client::new("http://127.0.0.1:9/", "u", "p").unwrap();
    a.update_event(&event, &[EventField::Summary("Standup (remote)".into())]).unwrap();
    let offline_task = a.create_task(None, &[TaskField::Summary("Written offline".into())]).unwrap();
    assert!(a.sync(&offline).await.is_err());
    assert_eq!(a.pending_count().unwrap(), 2);
    assert_eq!(a.sync(&client).await.unwrap().pushed, 2);
    assert_eq!(a.pending_count().unwrap(), 0);
    b.sync(&client).await.unwrap();
    assert_eq!(b.event(&event, LOCAL).unwrap().summary, "Standup (remote)");
    assert_eq!(b.task(&offline_task, LOCAL).unwrap().summary, "Written offline");

    // 412: A edits the title while B already changed the notes on the server.
    a.update_task(&offline_task, &[TaskField::Summary("Title from A".into())]).unwrap();
    b.update_task(&offline_task, &[TaskField::Description("Notes from B".into())]).unwrap();
    b.sync(&client).await.unwrap();
    let report = a.sync(&client).await.unwrap();
    assert_eq!(report.conflicts, 1);
    let server = caldav::get(&client, &offline_task).await.unwrap().unwrap();
    assert!(
        server.ics.contains("SUMMARY:Title from A") && server.ics.contains("DESCRIPTION:Notes from B"),
        "{}",
        server.ics
    );
    let on_a = a.task(&offline_task, LOCAL).unwrap();
    assert_eq!((on_a.summary.as_str(), on_a.description.as_deref()), ("Title from A", Some("Notes from B")));

    // Incremental pull: nothing changed pulls nothing, one change pulls one object.
    b.sync(&client).await.unwrap();
    assert_eq!(b.sync(&client).await.unwrap().pulled, 0);
    a.delete_task(&task).unwrap();
    a.sync(&client).await.unwrap();
    assert_eq!(b.sync(&client).await.unwrap().pulled, 1);
    assert!(b.task(&task, LOCAL).is_err());
    let c = b.create_task(None, &[TaskField::Summary("From B".into())]).unwrap();
    b.sync(&client).await.unwrap();
    assert_eq!(a.sync(&client).await.unwrap().pulled, 1);
    assert_eq!(a.task(&c, LOCAL).unwrap().summary, "From B");

    // A rejected sync token falls back to a full listing without refetching unchanged objects.
    let db = rusqlite::Connection::open(dir.path().join("a.db")).unwrap();
    db.execute("UPDATE calendar SET sync_token = 'http://sabre.io/ns/sync/999999999', ctag = NULL", []).unwrap();
    assert_eq!(a.sync(&client).await.unwrap().pulled, 0);
    assert_eq!(all_tasks(&a).len(), 2);
}
