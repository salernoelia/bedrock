//! Templates and daily-note names. Formats use Obsidian's (moment.js) tokens.

use chrono::{Datelike, NaiveDate, NaiveDateTime, Timelike};

const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];
const DAYS: [&str; 7] = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"];

/// Formats with the moment.js tokens people use in Obsidian; `[text]` is literal.
pub fn format_date(dt: &NaiveDateTime, fmt: &str) -> String {
    const TOKENS: [&str; 20] = [
        "YYYY", "YY", "MMMM", "MMM", "MM", "M", "DDDD", "DD", "D", "dddd", "ddd", "HH", "H", "hh", "h", "mm", "ss",
        "A", "a", "ww",
    ];
    let mut out = String::new();
    let mut rest = fmt;
    while !rest.is_empty() {
        if let Some(stripped) = rest.strip_prefix('[') {
            let end = stripped.find(']').unwrap_or(stripped.len());
            out.push_str(&stripped[..end]);
            rest = stripped.get(end + 1..).unwrap_or("");
            continue;
        }
        let Some(tok) = TOKENS.iter().find(|t| rest.starts_with(**t)) else {
            let c = rest.chars().next().unwrap_or_default();
            out.push(c);
            rest = &rest[c.len_utf8()..];
            continue;
        };
        let h12 = match dt.hour() % 12 {
            0 => 12,
            h => h,
        };
        let s = match *tok {
            "YYYY" => format!("{:04}", dt.year()),
            "YY" => format!("{:02}", dt.year() % 100),
            "MMMM" => MONTHS[dt.month0() as usize].to_owned(),
            "MMM" => MONTHS[dt.month0() as usize][..3].to_owned(),
            "MM" => format!("{:02}", dt.month()),
            "M" => dt.month().to_string(),
            "DDDD" => format!("{:03}", dt.ordinal()),
            "DD" => format!("{:02}", dt.day()),
            "D" => dt.day().to_string(),
            "dddd" => DAYS[dt.weekday().num_days_from_monday() as usize].to_owned(),
            "ddd" => DAYS[dt.weekday().num_days_from_monday() as usize][..3].to_owned(),
            "HH" => format!("{:02}", dt.hour()),
            "H" => dt.hour().to_string(),
            "hh" => format!("{h12:02}"),
            "h" => h12.to_string(),
            "mm" => format!("{:02}", dt.minute()),
            "ss" => format!("{:02}", dt.second()),
            "A" => (if dt.hour() < 12 { "AM" } else { "PM" }).to_owned(),
            "a" => (if dt.hour() < 12 { "am" } else { "pm" }).to_owned(),
            _ => format!("{:02}", dt.iso_week().week()),
        };
        out.push_str(&s);
        rest = &rest[tok.len()..];
    }
    out
}

/// The date a name was made from with `format_date` and `fmt`, the inverse used to recognize daily
/// notes. Only an exact round trip counts, so names that merely look like dates are not taken.
pub fn parse_date(name: &str, fmt: &str) -> Option<NaiveDate> {
    const TOKENS: [(&str, &str); 11] = [
        ("YYYY", "%Y"),
        ("YY", "%y"),
        ("MMMM", "%B"),
        ("MMM", "%b"),
        ("MM", "%m"),
        ("M", "%m"),
        ("DDDD", "%j"),
        ("DD", "%d"),
        ("D", "%d"),
        ("dddd", "%A"),
        ("ddd", "%a"),
    ];
    // A time of day or a week number alone does not name a day.
    const UNDATED: [&str; 10] = ["HH", "H", "hh", "h", "mm", "ss", "A", "a", "ww", "w"];
    let mut chrono_fmt = String::new();
    let mut rest = fmt;
    while !rest.is_empty() {
        if let Some(stripped) = rest.strip_prefix('[') {
            let end = stripped.find(']').unwrap_or(stripped.len());
            chrono_fmt.push_str(&stripped[..end].replace('%', "%%"));
            rest = stripped.get(end + 1..).unwrap_or("");
            continue;
        }
        if let Some((tok, spec)) = TOKENS.iter().find(|(t, _)| rest.starts_with(*t)) {
            chrono_fmt.push_str(spec);
            rest = &rest[tok.len()..];
            continue;
        }
        if UNDATED.iter().any(|t| rest.starts_with(t)) {
            return None;
        }
        let c = rest.chars().next().unwrap_or_default();
        if c == '%' {
            chrono_fmt.push_str("%%");
        } else {
            chrono_fmt.push(c);
        }
        rest = &rest[c.len_utf8()..];
    }
    let date = NaiveDate::parse_from_str(name, &chrono_fmt).ok()?;
    (format_date(&date.and_hms_opt(0, 0, 0)?, fmt) == name).then_some(date)
}

/// Expands `{{title}}`, `{{date}}`, `{{time}}` and `{{date:FORMAT}}` / `{{time:FORMAT}}`.
pub fn render(template: &str, title: &str, now: &NaiveDateTime) -> String {
    let mut out = String::with_capacity(template.len());
    let mut rest = template;
    while let Some(start) = rest.find("{{") {
        out.push_str(&rest[..start]);
        let after = &rest[start + 2..];
        let Some(end) = after.find("}}") else {
            out.push_str(&rest[start..]);
            return out;
        };
        let inner = after[..end].trim();
        let (name, fmt) = inner.split_once(':').map_or((inner, None), |(n, f)| (n.trim(), Some(f.trim())));
        let value = match name.to_ascii_lowercase().as_str() {
            "title" => Some(title.to_owned()),
            "date" => Some(format_date(now, fmt.unwrap_or("YYYY-MM-DD"))),
            "time" => Some(format_date(now, fmt.unwrap_or("HH:mm"))),
            _ => None,
        };
        match value {
            Some(v) => out.push_str(&v),
            None => out.push_str(&rest[start..start + 2 + end + 2]),
        }
        rest = &after[end + 2..];
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn daily_names_parse_back_to_their_date() {
        let d = |y, m, day| chrono::NaiveDate::from_ymd_opt(y, m, day);
        assert_eq!(parse_date("2026-12-17", "YYYY-MM-DD"), d(2026, 12, 17));
        assert_eq!(parse_date("17. December 2026", "D. MMMM YYYY"), d(2026, 12, 17));
        assert_eq!(parse_date("Thursday, 2026-12-17", "dddd, YYYY-MM-DD"), d(2026, 12, 17));
        assert_eq!(parse_date("Log 2026-12-17", "[Log] YYYY-MM-DD"), d(2026, 12, 17));
        assert_eq!(parse_date("2026-12-7", "YYYY-MM-DD"), None, "not what the format would write");
        assert_eq!(parse_date("Meeting notes", "YYYY-MM-DD"), None);
        assert_eq!(parse_date("2026-12-17 09", "YYYY-MM-DD HH"), None);
    }

    use super::*;

    fn dt() -> NaiveDateTime {
        chrono::NaiveDate::from_ymd_opt(2026, 3, 7).unwrap().and_hms_opt(14, 5, 9).unwrap()
    }

    #[test]
    fn formats() {
        assert_eq!(format_date(&dt(), "YYYY-MM-DD"), "2026-03-07");
        assert_eq!(format_date(&dt(), "dddd, D MMMM YY [at] h:mm A"), "Saturday, 7 March 26 at 2:05 PM");
        assert_eq!(format_date(&dt(), "[Week] ww"), "Week 10");
    }

    #[test]
    fn renders_variables() {
        let t = "# {{title}}\n{{date}} {{time}} {{date:DD.MM.YYYY}} {{unknown}} {{";
        assert_eq!(render(t, "Note", &dt()), "# Note\n2026-03-07 14:05 07.03.2026 {{unknown}} {{");
    }
}
