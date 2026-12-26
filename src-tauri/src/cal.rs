//! Calendar commands: adapters to `bedrock-cal`. Times cross IPC in the local zone.

use std::sync::Arc;

use bedrock_cal::{
    AddressBook, Calendar, Contact, ContactField, ContactSummary, Day, EventField, Occurrence, Report, Store, Task,
    TaskField, TaskFilter, TaskGroups, When, day_task_due, with_default_due,
};
use chrono::NaiveDate;
use chrono_tz::Tz;
use tauri::{AppHandle, State};
use tauri_specta::Event;

use crate::accounts;
use crate::error::{Error, Result};
use crate::events::CalChanged;
use crate::state::App;

type AppState<'a> = State<'a, Arc<App>>;

fn local() -> Tz {
    iana_time_zone::get_timezone().ok().and_then(|n| n.parse().ok()).unwrap_or(Tz::UTC)
}

fn store(app: &App) -> Result<Arc<Store>> {
    let mut slot = app.cal.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(s) = slot.as_ref() {
        return Ok(s.clone());
    }
    let s = Arc::new(Store::open(&app.paths.cal_db())?);
    s.bind(&owner(app))?;
    *slot = Some(s.clone());
    Ok(s)
}

/// Who the calendar cache belongs to: the calendar account's server and user, or nobody.
fn owner(app: &App) -> String {
    accounts::calendar_account(app).map(|a| accounts::identity(&a)).unwrap_or_default()
}

/// Called whenever accounts change: a different (or no) calendar account drops the old cache locally.
pub fn rebind(handle: &AppHandle, app: &App) -> Result<()> {
    if store(app)?.bind(&owner(app))? {
        changed(handle);
    }
    Ok(())
}

fn changed(handle: &AppHandle) {
    let _ = CalChanged {}.emit(handle);
}

/// Pushes a local edit in the background; offline edits stay queued.
fn push_later(handle: &AppHandle, app: &Arc<App>) {
    let handle = handle.clone();
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let _ = sync_inner(&handle, &app).await;
    });
}

async fn sync_inner(handle: &AppHandle, app: &Arc<App>) -> Result<Report> {
    let account = accounts::calendar_account(app).ok_or_else(|| Error::Calendar("no calendar account".into()))?;
    let client = accounts::client(&account)?;
    let store = store(app)?;
    store.bind(&owner(app))?;
    let report = store.sync(&client).await?;
    changed(handle);
    Ok(report)
}

#[tauri::command]
pub async fn cal_sync(handle: AppHandle, app: AppState<'_>) -> Result<Report> {
    sync_inner(&handle, app.inner()).await
}

#[tauri::command]
pub fn cal_calendars(app: AppState) -> Result<Vec<Calendar>> {
    Ok(store(&app)?.calendars()?)
}

#[tauri::command]
pub fn cal_set_visible(handle: AppHandle, app: AppState, href: String, visible: bool) -> Result<()> {
    store(&app)?.set_visible(&href, visible)?;
    changed(&handle);
    Ok(())
}

#[tauri::command]
pub fn cal_default_list(app: AppState) -> Result<Option<String>> {
    Ok(store(&app)?.default_task_list()?)
}

#[tauri::command]
pub fn cal_set_default_list(app: AppState, href: String) -> Result<()> {
    Ok(store(&app)?.set_default_task_list(&href)?)
}

#[tauri::command]
pub fn cal_tasks(app: AppState, filter: TaskFilter) -> Result<TaskGroups> {
    Ok(store(&app)?.tasks(&filter, chrono::Utc::now(), local())?)
}

/// Open tasks for a daily note's day; `None` when the note is not a daily note or no calendar account is set.
#[tauri::command]
pub fn cal_day_tasks(app: AppState, path: String) -> Result<Option<Vec<Task>>> {
    let Some(date) = app.vault()?.daily_date(&path) else { return Ok(None) };
    if accounts::calendar_account(&app).is_none() {
        return Ok(None);
    }
    Ok(Some(store(&app)?.tasks_on(date, chrono::Utc::now(), local())?))
}

#[tauri::command]
pub fn cal_task(app: AppState, href: String) -> Result<Task> {
    Ok(store(&app)?.task(&href, local())?)
}

/// Adds a task from a daily note, due later that day (today's note) or at the default time of its day.
#[tauri::command]
pub fn cal_day_task_create(handle: AppHandle, app: AppState, path: String, summary: String) -> Result<String> {
    let date = app.vault()?.daily_date(&path).ok_or_else(|| Error::Calendar("not a daily note".into()))?;
    let time = chrono::NaiveTime::parse_from_str(&app.config().settings.task_due_time, "%H:%M").ok();
    let due = day_task_due(date, chrono::Utc::now(), local(), time);
    let fields = [TaskField::Summary(summary.trim().to_owned()), TaskField::Due(Some(due))];
    let href = store(&app)?.create_task(None, &fields)?;
    changed(&handle);
    push_later(&handle, app.inner());
    Ok(href)
}

#[tauri::command]
pub fn cal_task_create(
    handle: AppHandle,
    app: AppState,
    calendar: Option<String>,
    fields: Vec<TaskField>,
) -> Result<String> {
    let (days, time) = {
        let c = app.config();
        (c.settings.task_due_days, chrono::NaiveTime::parse_from_str(&c.settings.task_due_time, "%H:%M").ok())
    };
    let fields = with_default_due(&fields, chrono::Utc::now(), local(), days, time);
    let href = store(&app)?.create_task(calendar.as_deref(), &fields)?;
    changed(&handle);
    push_later(&handle, app.inner());
    Ok(href)
}

#[tauri::command]
pub fn cal_task_update(handle: AppHandle, app: AppState, href: String, fields: Vec<TaskField>) -> Result<()> {
    store(&app)?.update_task(&href, &fields)?;
    changed(&handle);
    push_later(&handle, app.inner());
    Ok(())
}

#[tauri::command]
pub fn cal_task_complete(handle: AppHandle, app: AppState, href: String, done: bool) -> Result<()> {
    store(&app)?.complete_task(&href, done)?;
    changed(&handle);
    push_later(&handle, app.inner());
    Ok(())
}

#[tauri::command]
pub fn cal_task_delete(handle: AppHandle, app: AppState, href: String) -> Result<()> {
    store(&app)?.delete_task(&href)?;
    changed(&handle);
    push_later(&handle, app.inner());
    Ok(())
}

/// Moves a task or event to another list or calendar; returns its new href.
#[tauri::command]
pub fn cal_move(handle: AppHandle, app: AppState, href: String, calendar: String) -> Result<String> {
    let new = store(&app)?.move_object(&href, &calendar)?;
    changed(&handle);
    push_later(&handle, app.inner());
    Ok(new)
}

#[tauri::command]
pub fn cal_events(app: AppState, from: NaiveDate, to: NaiveDate) -> Result<Vec<Day>> {
    Ok(store(&app)?.events(from, to, local())?)
}

#[tauri::command]
pub fn cal_event(app: AppState, href: String) -> Result<Occurrence> {
    Ok(store(&app)?.event(&href, local())?)
}

#[tauri::command]
pub fn cal_event_create(
    handle: AppHandle,
    app: AppState,
    calendar: Option<String>,
    fields: Vec<EventField>,
) -> Result<String> {
    let href = store(&app)?.create_event(calendar.as_deref(), &fields)?;
    changed(&handle);
    push_later(&handle, app.inner());
    Ok(href)
}

#[tauri::command]
pub fn cal_event_update(handle: AppHandle, app: AppState, href: String, fields: Vec<EventField>) -> Result<()> {
    store(&app)?.update_event(&href, &fields)?;
    changed(&handle);
    push_later(&handle, app.inner());
    Ok(())
}

#[tauri::command]
pub fn cal_event_delete(handle: AppHandle, app: AppState, href: String, occurrence: Option<When>) -> Result<()> {
    let s = store(&app)?;
    match occurrence {
        Some(w) => s.delete_occurrence(&href, &w)?,
        None => s.delete_event(&href)?,
    }
    changed(&handle);
    push_later(&handle, app.inner());
    Ok(())
}

/// The local IANA zone name, so the UI writes new times in it.
#[tauri::command]
pub fn cal_timezone() -> String {
    local().name().to_owned()
}

#[tauri::command]
pub fn contact_books(app: AppState) -> Result<Vec<AddressBook>> {
    Ok(store(&app)?.address_books()?)
}

#[tauri::command]
pub fn contact_book_visible(handle: AppHandle, app: AppState, href: String, visible: bool) -> Result<()> {
    store(&app)?.set_book_visible(&href, visible)?;
    changed(&handle);
    Ok(())
}

/// Contacts in visible address books; every word of `query` must match name, organization, email or phone.
#[tauri::command]
pub fn contacts(app: AppState, query: Option<String>, group: Option<String>) -> Result<Vec<ContactSummary>> {
    Ok(store(&app)?.contacts(query.as_deref().filter(|q| !q.trim().is_empty()), group.as_deref())?)
}

#[tauri::command]
pub fn contact_groups(app: AppState) -> Result<Vec<String>> {
    Ok(store(&app)?.groups()?)
}

#[tauri::command]
pub fn contact(app: AppState, href: String) -> Result<Contact> {
    Ok(store(&app)?.contact(&href)?)
}

#[tauri::command]
pub fn contact_create(
    handle: AppHandle,
    app: AppState,
    book: Option<String>,
    fields: Vec<ContactField>,
) -> Result<String> {
    let href = store(&app)?.create_contact(book.as_deref(), &fields)?;
    changed(&handle);
    push_later(&handle, app.inner());
    Ok(href)
}

#[tauri::command]
pub fn contact_update(handle: AppHandle, app: AppState, href: String, fields: Vec<ContactField>) -> Result<()> {
    store(&app)?.update_contact(&href, &fields)?;
    changed(&handle);
    push_later(&handle, app.inner());
    Ok(())
}

#[tauri::command]
pub fn contact_delete(handle: AppHandle, app: AppState, href: String) -> Result<()> {
    store(&app)?.delete_contact(&href)?;
    changed(&handle);
    push_later(&handle, app.inner());
    Ok(())
}
