//! Tasks and events from CalDAV and contacts from CardDAV: a SQLite cache of raw iCalendar and
//! vCard text with an offline edit queue. The stored text is the truth; edits patch it and keep
//! everything unknown.

mod alarm;
mod contacts;
mod content;
mod model;
mod store;
mod sync;
mod time;
mod vcard;

#[cfg(test)]
mod tests;

pub use alarm::Reminder;
pub use contacts::AddressBook;
pub use model::{EventField, Occurrence, Priority, Repeat, Task, TaskField, day_task_due, with_default_due};
pub use store::{Calendar, Day, Store, TaskFilter, TaskGroups};
pub use sync::Report;
pub use time::When;
pub use vcard::{Address, Birthday, Contact, ContactField, ContactSummary, Name, TypedValue};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(transparent)]
    Dav(#[from] bedrock_dav::Error),
    #[error("database: {0}")]
    Db(#[from] rusqlite::Error),
    #[error("pending change: {0}")]
    Json(#[from] serde_json::Error),
    #[error("invalid calendar data: {0}")]
    Invalid(String),
    #[error("not found: {0}")]
    NotFound(String),
    #[error("no calendar supports {0}")]
    NoCalendar(&'static str),
    #[error("no address book")]
    NoBook,
}

// The UI only shows the message, so the error crosses IPC as its display string.
impl serde::Serialize for Error {
    fn serialize<S: serde::Serializer>(&self, s: S) -> std::result::Result<S::Ok, S::Error> {
        s.serialize_str(&self.to_string())
    }
}

pub type Result<T> = std::result::Result<T, Error>;
