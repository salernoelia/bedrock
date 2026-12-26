//! Date and date-time values, time zones and generated VTIMEZONE components.

use chrono::{DateTime, Datelike, Duration, LocalResult, NaiveDate, NaiveDateTime, NaiveTime, Offset, TimeZone, Utc};
use chrono_tz::{OffsetComponents, OffsetName, Tz};
use serde::{Deserialize, Serialize};

use crate::content::{Component, Property};

/// A DATE or DATE-TIME value. `tz` is an IANA zone name, `"UTC"` for `Z` values, or `None` for
/// floating times, which are read in the local zone.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum When {
    Date { date: NaiveDate },
    DateTime { at: NaiveDateTime, tz: Option<String> },
}

const DATE: &str = "%Y%m%d";
const DATE_TIME: &str = "%Y%m%dT%H%M%S";

impl When {
    pub fn is_date(&self) -> bool {
        matches!(self, Self::Date { .. })
    }

    /// The wall-clock value in its own zone.
    pub fn naive(&self) -> NaiveDateTime {
        match self {
            Self::Date { date } => date.and_time(NaiveTime::MIN),
            Self::DateTime { at, .. } => *at,
        }
    }

    pub fn zone(&self) -> Option<Tz> {
        match self {
            Self::DateTime { tz: Some(name), .. } => zone(name),
            _ => None,
        }
    }

    /// Dates start at local midnight; floating times are local.
    pub fn instant(&self, local: Tz) -> DateTime<Utc> {
        resolve(self.zone().unwrap_or(local), self.naive()).with_timezone(&Utc)
    }

    /// Same instant expressed as local wall time, for display.
    pub fn to_local(&self, local: Tz) -> Self {
        match self {
            Self::DateTime { tz: Some(_), .. } => Self::DateTime {
                at: self.instant(local).with_timezone(&local).naive_local(),
                tz: Some(local.name().into()),
            },
            _ => self.clone(),
        }
    }

    /// Another value of the same kind and zone at a new wall-clock time.
    pub fn with_naive(&self, naive: NaiveDateTime) -> Self {
        match self {
            Self::Date { .. } => Self::Date { date: naive.date() },
            Self::DateTime { tz, .. } => Self::DateTime { at: naive, tz: tz.clone() },
        }
    }

    pub fn parse(prop: &Property) -> Option<Self> {
        Self::parse_value(prop.value().split(',').next()?, prop)
    }

    /// Every value of a multi-valued property such as EXDATE.
    pub fn parse_all(prop: &Property) -> Vec<Self> {
        prop.value().split(',').filter_map(|v| Self::parse_value(v, prop)).collect()
    }

    fn parse_value(value: &str, prop: &Property) -> Option<Self> {
        let value = value.trim();
        if prop.param("VALUE").is_some_and(|v| v.eq_ignore_ascii_case("DATE")) || value.len() == 8 {
            return NaiveDate::parse_from_str(value, DATE).ok().map(|date| Self::Date { date });
        }
        if let Some(utc) = value.strip_suffix('Z') {
            let at = NaiveDateTime::parse_from_str(utc, DATE_TIME).ok()?;
            return Some(Self::DateTime { at, tz: Some("UTC".into()) });
        }
        let at = NaiveDateTime::parse_from_str(value, DATE_TIME).ok()?;
        // Unknown zones degrade to floating so the value still shows at its wall-clock time.
        let tz = prop.param("TZID").and_then(zone).map(|z| z.name().to_owned());
        Some(Self::DateTime { at, tz })
    }

    /// The property value as written for this value's kind and zone.
    pub fn to_prop(&self, name: &str) -> Property {
        match self {
            Self::Date { date } => Property::new(name, &date.format(DATE).to_string()).with_param("VALUE", "DATE"),
            Self::DateTime { at, tz: Some(tz) } if tz == "UTC" => {
                Property::new(name, &format!("{}Z", at.format(DATE_TIME)))
            }
            Self::DateTime { at, tz: Some(tz) } => {
                Property::new(name, &at.format(DATE_TIME).to_string()).with_param("TZID", tz)
            }
            Self::DateTime { at, tz: None } => Property::new(name, &at.format(DATE_TIME).to_string()),
        }
    }
}

pub fn utc_stamp(now: DateTime<Utc>) -> String {
    format!("{}Z", now.format(DATE_TIME))
}

/// IANA name, or a vendor TZID that ends in one (`/mozilla.org/20050126_1/Europe/Berlin`).
pub fn zone(name: &str) -> Option<Tz> {
    let name = name.trim_matches('"');
    if let Ok(tz) = name.parse() {
        return Some(tz);
    }
    let mut rest = name;
    while let Some(i) = rest.find('/') {
        rest = &rest[i + 1..];
        if let Ok(tz) = rest.parse() {
            return Some(tz);
        }
    }
    None
}

/// Wall time to instant: the earlier of an ambiguous pair, and an hour later inside a gap.
pub fn resolve(tz: Tz, naive: NaiveDateTime) -> DateTime<Tz> {
    match tz.from_local_datetime(&naive) {
        LocalResult::Single(t) | LocalResult::Ambiguous(t, _) => t,
        LocalResult::None => tz
            .from_local_datetime(&(naive + Duration::hours(1)))
            .earliest()
            .unwrap_or_else(|| tz.from_utc_datetime(&naive)),
    }
}

/// RFC 5545 DURATION, e.g. `P1D`, `PT1H30M`, `-P1W`.
pub fn parse_duration(value: &str) -> Option<Duration> {
    let (neg, rest) = match value.strip_prefix('-') {
        Some(r) => (true, r),
        None => (false, value.strip_prefix('+').unwrap_or(value)),
    };
    let rest = rest.strip_prefix('P')?;
    let mut total = Duration::zero();
    let mut num = String::new();
    for ch in rest.chars() {
        match ch {
            'T' => {}
            '0'..='9' => num.push(ch),
            unit => {
                let n: i64 = num.parse().ok()?;
                num.clear();
                total += match unit {
                    'W' => Duration::weeks(n),
                    'D' => Duration::days(n),
                    'H' => Duration::hours(n),
                    'M' => Duration::minutes(n),
                    'S' => Duration::seconds(n),
                    _ => return None,
                };
            }
        }
    }
    Some(if neg { -total } else { total })
}

/// A VTIMEZONE describing `tz` with yearly rules taken from `year`'s transitions. Clients that
/// know IANA names ignore it; the rest need it to place the TZID.
pub fn vtimezone(tz: Tz, year: i32) -> Component {
    let mut comp = Component::new("VTIMEZONE");
    comp.push(Property::new("TZID", tz.name()));
    let start = Utc.with_ymd_and_hms(year, 1, 1, 0, 0, 0).single();
    let Some(start) = start else { return comp };
    let offset_at = |t: DateTime<Utc>| tz.offset_from_utc_datetime(&t.naive_utc());
    let mut transitions = Vec::new();
    for day in 1..=366 {
        let (before, after) = (start + Duration::days(day - 1), start + Duration::days(day));
        if offset_at(before).fix() == offset_at(after).fix() {
            continue;
        }
        // Narrow down to the second the offset changes.
        let (mut lo, mut hi) = (before, after);
        while hi - lo > Duration::seconds(1) {
            let mid = lo + (hi - lo) / 2;
            if offset_at(mid).fix() == offset_at(lo).fix() { lo = mid } else { hi = mid }
        }
        transitions.push((offset_at(lo), offset_at(hi), hi));
    }
    if transitions.is_empty() {
        let off = offset_at(start);
        let mut std = Component::new("STANDARD");
        std.push(Property::new("DTSTART", "19700101T000000"));
        std.push(Property::new("TZOFFSETFROM", &fmt_offset(off.fix().local_minus_utc())));
        std.push(Property::new("TZOFFSETTO", &fmt_offset(off.fix().local_minus_utc())));
        if let Some(abbr) = off.abbreviation() {
            std.push(Property::text("TZNAME", abbr));
        }
        comp.children.push(crate::content::Node::Comp(std));
        return comp;
    }
    for (from, to, at) in transitions {
        let kind = if to.dst_offset().is_zero() { "STANDARD" } else { "DAYLIGHT" };
        let onset = at.naive_utc() + Duration::seconds(i64::from(from.fix().local_minus_utc()));
        let mut sub = Component::new(kind);
        sub.push(Property::new("DTSTART", &onset.format(DATE_TIME).to_string()));
        sub.push(Property::new("TZOFFSETFROM", &fmt_offset(from.fix().local_minus_utc())));
        sub.push(Property::new("TZOFFSETTO", &fmt_offset(to.fix().local_minus_utc())));
        if let Some(abbr) = to.abbreviation() {
            sub.push(Property::text("TZNAME", abbr));
        }
        let date = onset.date();
        let ordinal = if date.day() + 7 > days_in_month(date) { -1 } else { (date.day() as i32 - 1) / 7 + 1 };
        let weekday = &format!("{:?}", date.weekday()).to_uppercase()[..2];
        sub.push(Property::new("RRULE", &format!("FREQ=YEARLY;BYMONTH={};BYDAY={ordinal}{weekday}", date.month())));
        comp.children.push(crate::content::Node::Comp(sub));
    }
    comp
}

fn days_in_month(date: NaiveDate) -> u32 {
    let (y, m) = if date.month() == 12 { (date.year() + 1, 1) } else { (date.year(), date.month() + 1) };
    NaiveDate::from_ymd_opt(y, m, 1).and_then(|d| d.pred_opt()).map_or(31, |d| d.day())
}

fn fmt_offset(secs: i32) -> String {
    let sign = if secs < 0 { '-' } else { '+' };
    let secs = secs.abs();
    format!("{sign}{:02}{:02}", secs / 3600, secs % 3600 / 60)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_kinds() {
        let d = When::parse(&Property::new("DUE", "20250102").with_param("VALUE", "DATE")).unwrap();
        assert!(d.is_date());
        let z = When::parse(&Property::new("DUE", "20250102T100000Z")).unwrap();
        assert_eq!(z.instant(Tz::Europe__Berlin).to_rfc3339(), "2025-01-02T10:00:00+00:00");
        let p = Property::new("DTSTART", "20250102T100000").with_param("TZID", "/mozilla.org/20050126_1/Europe/Berlin");
        let b = When::parse(&p).unwrap();
        assert_eq!(b.zone(), Some(Tz::Europe__Berlin));
        assert_eq!(b.instant(Tz::UTC).to_rfc3339(), "2025-01-02T09:00:00+00:00");
        assert_eq!(b.to_prop("DTSTART").param("TZID"), Some("Europe/Berlin"));
    }

    #[test]
    fn durations() {
        assert_eq!(parse_duration("PT1H30M"), Some(Duration::minutes(90)));
        assert_eq!(parse_duration("-P1W2D"), Some(-Duration::days(9)));
        assert_eq!(parse_duration("1H"), None);
    }

    #[test]
    fn vtimezone_rules() {
        let text = crate::content::Document::new(vtimezone(Tz::Europe__Berlin, 2025)).serialize();
        assert!(
            text.contains("BEGIN:DAYLIGHT\r\nDTSTART:20250330T020000\r\nTZOFFSETFROM:+0100\r\nTZOFFSETTO:+0200"),
            "{text}"
        );
        assert!(text.contains("RRULE:FREQ=YEARLY;BYMONTH=10;BYDAY=-1SU"), "{text}");
        let fixed = crate::content::Document::new(vtimezone(Tz::Asia__Tokyo, 2025)).serialize();
        assert!(fixed.contains("TZOFFSETTO:+0900"));
    }
}
