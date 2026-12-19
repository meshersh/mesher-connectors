// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! Dates as feeds write them: RFC 822 in RSS 2.0 (`Sat, 07 Sep 2002
//! 00:00:01 GMT`, with a two- or four-digit year), ISO 8601 / RFC 3339 in
//! Atom, JSON Feed and Dublin Core. Real feeds bend both (no weekday, a
//! weekday that is wrong, full month names, `EST`, `+01:00` in RFC 822,
//! month before day), so both parsers are lenient. Every date comes out as
//! Unix seconds and is shown as RFC 3339 in UTC.

use mesher_connectors_kit::time::{DAY, civil_from_days, days_from_civil, parse_time};

/// English month names, by their first three letters.
const MONTHS: [&str; 12] = [
    "jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec",
];

/// Zone names RFC 822 allows, and some feeds use beyond it, in hours east
/// of UTC.
const ZONES: [(&str, i64); 18] = [
    ("UT", 0),
    ("UTC", 0),
    ("GMT", 0),
    ("Z", 0),
    ("EST", -5),
    ("EDT", -4),
    ("CST", -6),
    ("CDT", -5),
    ("MST", -7),
    ("MDT", -6),
    ("PST", -8),
    ("PDT", -7),
    ("BST", 1),
    ("CET", 1),
    ("CEST", 2),
    ("EET", 2),
    ("EEST", 3),
    ("JST", 9),
];

/// The Unix time a feed's date stands for; `None` when it is no date.
pub(crate) fn parse(text: &str) -> Option<i64> {
    let text = text.trim();
    if text.as_bytes().get(4) == Some(&b'-') {
        return parse_time(text);
    }
    rfc822(text)
}

/// An RFC 822 date, leniently: the weekday is ignored, the month may come
/// before the day, the time and zone may be missing.
fn rfc822(text: &str) -> Option<i64> {
    let words: Vec<&str> = text
        .split(|c: char| c.is_whitespace() || c == ',')
        .filter(|word| !word.is_empty())
        .collect();
    let (at, month) = words
        .iter()
        .enumerate()
        .find_map(|(at, word)| month(word).map(|month| (at, month)))?;
    let (day, year_at) = match words.get(at.wrapping_sub(1)).and_then(|word| number(word)) {
        Some(day) => (day, at + 1),
        None => (number(words.get(at + 1)?)?, at + 2),
    };
    let year = match words.get(year_at)? {
        year if year.len() == 2 => {
            number(year).map(|year| year + if year < 50 { 2000 } else { 1900 })
        }
        year => number(year),
    }?;
    if !(1..=31).contains(&day) {
        return None;
    }
    let mut rest = words[year_at + 1..].iter();
    let clock = match rest.next() {
        Some(clock) => time_of_day(clock)?,
        None => 0,
    };
    let zone = rest.next().map_or(Some(0), |zone| offset(zone))?;
    Some(days_from_civil(year, month, day) * DAY + clock - zone)
}

/// The month `word` names (1 to 12), by its first three letters.
fn month(word: &str) -> Option<i64> {
    let prefix = word.get(..3)?.to_ascii_lowercase();
    let at = MONTHS.iter().position(|month| *month == prefix)?;
    Some(i64::try_from(at).unwrap_or_default() + 1)
}

/// `word` as a number when it is only digits.
fn number(word: &str) -> Option<i64> {
    if word.is_empty() || !word.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    word.parse().ok()
}

/// Seconds since midnight of `hh:mm` or `hh:mm:ss`.
fn time_of_day(clock: &str) -> Option<i64> {
    let mut parts = clock.split(':');
    let hour = number(parts.next().unwrap_or_default())?;
    let minute = number(parts.next()?)?;
    let second = parts.next().map_or(Some(0), number)?;
    (hour < 24 && minute < 60 && second <= 60).then_some(hour * 3600 + minute * 60 + second)
}

/// Seconds east of UTC of a zone: `+hhmm`, `-hh:mm` or a name; an unknown
/// name counts as UTC.
fn offset(zone: &str) -> Option<i64> {
    let sign = match zone.as_bytes().first() {
        Some(b'+') => 1,
        Some(b'-') => -1,
        _ => {
            let hours = ZONES
                .iter()
                .find(|(name, _)| name.eq_ignore_ascii_case(zone))
                .map_or(0, |(_, hours)| *hours);
            return Some(hours * 3600);
        }
    };
    let digits = zone[1..].replace(':', "");
    if digits.len() != 4 {
        return None;
    }
    let hours = number(&digits[..2])?;
    let minutes = number(&digits[2..])?;
    Some(sign * (hours * 3600 + minutes * 60))
}

/// `seconds` since the epoch as RFC 3339 in UTC: `2026-12-18T09:30:00Z`.
pub(crate) fn format(seconds: i64) -> String {
    let (year, month, day) = civil_from_days(seconds.div_euclid(DAY));
    let clock = seconds.rem_euclid(DAY);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        clock / 3600,
        clock % 3600 / 60,
        clock % 60
    )
}

/// A moment as an agent writes it for `since` or `until`: Unix seconds, an
/// ISO 8601 date or date-time, `today`, `yesterday`, `NdaysAgo` (midnight
/// UTC of that day) or `NhoursAgo`, at Unix time `now`.
pub(crate) fn moment(text: &str, now: i64) -> Option<i64> {
    let text = text.trim();
    if let Some(hours) = text.strip_suffix("hoursAgo") {
        return number(hours).map(|hours| now - hours * 3600);
    }
    let today = now.div_euclid(DAY);
    mesher_connectors_kit::time::relative_day(text, today)
        .map(|day| day * DAY)
        .or_else(|| parse_time(text))
}
