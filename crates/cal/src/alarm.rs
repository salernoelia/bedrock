//! Reminders: the VALARMs the app manages, `ACTION:DISPLAY` with a `TRIGGER`. Every other alarm
//! (audio, email, Apple location alarms) is left as it is.

use chrono::{DateTime, Duration, Utc};
use chrono_tz::Tz;
use serde::{Deserialize, Serialize};

use crate::content::{Component, Node, Property};
use crate::model::{event_end, when};
use crate::time::{self, When};

/// A reminder is anchored at an event's start, or at a task's due time (its start when it has no due).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Reminder {
    /// Minutes before the anchor; 0 is at the anchor, negative is after it.
    Before {
        minutes: i64,
    },
    At {
        at: DateTime<Utc>,
    },
}

fn managed(alarm: &Component) -> bool {
    alarm.is("VALARM")
        && alarm.prop("ACTION").is_some_and(|a| a.value().trim().eq_ignore_ascii_case("DISPLAY"))
        && alarm.prop("TRIGGER").is_some()
        // Apple location alarms carry a placeholder trigger date.
        && alarm.prop("X-APPLE-PROXIMITY").is_none()
}

pub fn reminders(item: &Component) -> Vec<Reminder> {
    item.components().filter(|c| managed(c)).filter_map(|c| read(item, c)).collect()
}

fn read(item: &Component, alarm: &Component) -> Option<Reminder> {
    let trigger = alarm.prop("TRIGGER")?;
    let value = trigger.value().trim();
    let absolute = trigger.param("VALUE").is_some_and(|v| v.eq_ignore_ascii_case("DATE-TIME"))
        || !value.trim_start_matches(['-', '+']).starts_with('P');
    if absolute {
        return Some(Reminder::At { at: When::parse(trigger)?.instant(Tz::UTC) });
    }
    let offset = time::parse_duration(value)?;
    let to_end = trigger.param("RELATED").is_some_and(|r| r.eq_ignore_ascii_case("END"));
    Some(Reminder::Before { minutes: -(offset + related_shift(item, to_end)).num_minutes() })
}

/// How far the property `RELATED` names lies after the reminder anchor, so triggers written
/// relative to the other end of an event or task still read as minutes before the anchor.
fn related_shift(item: &Component, to_end: bool) -> Duration {
    let start = when(item, "DTSTART");
    let at = |w: &When| w.instant(Tz::UTC);
    if item.is("VEVENT") {
        return match start {
            Some(s) if to_end => at(&event_end(item, &s)) - at(&s),
            _ => Duration::zero(),
        };
    }
    match (to_end, start, when(item, "DUE")) {
        (false, Some(s), Some(d)) => at(&s) - at(&d),
        _ => Duration::zero(),
    }
}

/// Keeps the managed alarms that are still wanted byte for byte, drops the others and adds the
/// missing ones. Tasks with a due time get `RELATED=END` (relative to DUE), as Thunderbird and
/// tasks.org write them; everything else is relative to the start.
pub fn set_reminders(item: &mut Component, wanted: &[Reminder]) {
    let current: Vec<Option<Reminder>> = item
        .children
        .iter()
        .map(|n| match n {
            Node::Comp(c) if managed(c) => read(item, c),
            _ => None,
        })
        .collect();
    let mut missing: Vec<&Reminder> = wanted.iter().collect();
    let mut i = 0;
    item.children.retain(|n| {
        let keep = match (&current[i], n) {
            (Some(r), _) => match missing.iter().position(|w| *w == r) {
                Some(at) => {
                    missing.remove(at);
                    true
                }
                None => false,
            },
            _ => true,
        };
        i += 1;
        keep
    });
    let related = if item.is("VTODO") && item.prop("DUE").is_some() { "END" } else { "START" };
    for reminder in missing {
        let trigger = match reminder {
            Reminder::Before { minutes } => {
                Property::new("TRIGGER", &duration(-minutes)).with_param("RELATED", related)
            }
            Reminder::At { at } => Property::new("TRIGGER", &time::utc_stamp(*at)).with_param("VALUE", "DATE-TIME"),
        };
        let mut alarm = Component::new("VALARM");
        alarm.push(Property::new("ACTION", "DISPLAY"));
        alarm.push(Property::text("DESCRIPTION", "Reminder"));
        alarm.push(trigger);
        item.children.push(Node::Comp(alarm));
    }
}

/// RFC 5545 DURATION in the largest whole unit, as Nextcloud writes them (`-PT15M`, `-P1D`, `PT0S`).
fn duration(minutes: i64) -> String {
    let sign = if minutes < 0 { "-" } else { "" };
    let m = minutes.abs();
    match m {
        0 => "PT0S".to_owned(),
        _ if m % (7 * 1440) == 0 => format!("{sign}P{}W", m / (7 * 1440)),
        _ if m % 1440 == 0 => format!("{sign}P{}D", m / 1440),
        _ if m % 60 == 0 => format!("{sign}PT{}H", m / 60),
        _ => format!("{sign}PT{m}M"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn durations_use_the_largest_unit() {
        assert_eq!(duration(-15), "-PT15M");
        assert_eq!(duration(-1440), "-P1D");
        assert_eq!(duration(-120), "-PT2H");
        assert_eq!(duration(-10080), "-P1W");
        assert_eq!(duration(0), "PT0S");
        assert_eq!(duration(30), "PT30M");
    }
}
