// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! Moments as agents write them (Unix seconds, or an ISO 8601 date or
//! date-time) turned into the Unix seconds APIs take, and the days of
//! reporting APIs that take only `YYYY-MM-DD` (which agents also write as
//! `today`, `yesterday` or `NdaysAgo`), counted as days since 1970-01-01.

/// Seconds in a day.
pub const DAY: i64 = 86_400;

/// Seconds Pacific (Standard) Time is behind UTC: the day Google's
/// reporting APIs (Search Console, YouTube Analytics) count in.
pub const PACIFIC_OFFSET: i64 = 8 * 3600;

/// Today in Pacific Time at Unix time `now`, in days since the epoch.
#[must_use]
pub fn pacific_today(now: i64) -> i64 {
    (now - PACIFIC_OFFSET).div_euclid(DAY)
}

/// The day `text` names (`2026-12-01`, `today`, `yesterday`,
/// `28daysAgo`), in days since the epoch, `today` being the day it is now;
/// `None` when it names none.
#[must_use]
pub fn relative_day(text: &str, today: i64) -> Option<i64> {
    let text = text.trim();
    match text {
        "today" => return Some(today),
        "yesterday" => return Some(today - 1),
        _ => {}
    }
    if let Some(count) = text.strip_suffix("daysAgo") {
        if !is_number(count) {
            return None;
        }
        return count.parse::<i64>().ok().map(|count| today - count);
    }
    if text.len() != 10 || !text.contains('-') {
        return None;
    }
    parse_time(text).map(|seconds| seconds.div_euclid(DAY))
}

/// The `YYYY-MM-DD` of `days` since the epoch.
#[must_use]
pub fn format_day(days: i64) -> String {
    let (year, month, day) = civil_from_days(days);
    format!("{year:04}-{month:02}-{day:02}")
}

/// Unix seconds, or an ISO 8601 date (`2026-12-01`) or date-time
/// (`2026-12-01T09:30`, `…:15`, `….250`, with `Z` or `±hh:mm`; UTC
/// without one), in seconds since the Unix epoch; `None` when `text` is
/// none of them.
#[must_use]
pub fn parse_time(text: &str) -> Option<i64> {
    if is_number(text) {
        return text.parse().ok();
    }
    let (date, rest) = text.split_at_checked(10)?;
    let mut parts = date.split('-');
    let year = digits(parts.next(), 4)?;
    let month = digits(parts.next(), 2)?;
    let day = digits(parts.next(), 2)?;
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let days_in_month = match month {
        2 if leap => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    };
    if !(1..=12).contains(&month) || !(1..=days_in_month).contains(&day) {
        return None;
    }
    let midnight = days_from_civil(year, month, day) * DAY;
    if rest.is_empty() {
        return Some(midnight);
    }
    let rest = rest.strip_prefix(['T', 't', ' '])?;
    let zone_at = rest.find(['Z', 'z', '+', '-']).unwrap_or(rest.len());
    let (clock, zone) = rest.split_at(zone_at);
    let (clock, fraction) = clock.split_once('.').unwrap_or((clock, "0"));
    let mut units = clock.split(':');
    let hour = digits(units.next(), 2)?;
    let minute = digits(units.next(), 2)?;
    let second = units
        .next()
        .map_or(Some(0), |second| digits(Some(second), 2))?;
    if units.next().is_some() || !is_number(fraction) || hour > 23 || minute > 59 || second > 60 {
        return None;
    }
    Some(midnight + hour * 3600 + minute * 60 + second - offset(zone)?)
}

fn is_number(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit())
}

/// The seconds east of UTC a zone (`""`, `Z`, `±hh:mm`, `±hhmm`) names.
fn offset(zone: &str) -> Option<i64> {
    if zone.is_empty() || zone.eq_ignore_ascii_case("z") {
        return Some(0);
    }
    let sign = if zone.starts_with('-') { -1 } else { 1 };
    let rest = zone[1..].replace(':', "");
    let hours = digits(rest.get(..2), 2)?;
    let minutes = digits(rest.get(2..), 2)?;
    (hours <= 23 && minutes <= 59).then_some(sign * (hours * 3600 + minutes * 60))
}

/// `part` as a number when it has exactly `len` digits.
fn digits(part: Option<&str>, len: usize) -> Option<i64> {
    part.filter(|part| part.len() == len && is_number(part))?
        .parse()
        .ok()
}

/// The year, month and day of `days` since 1970-01-01 (Howard Hinnant's
/// `civil_from_days`).
#[must_use]
pub fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let day_of_era = z - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_index = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_index + 2) / 5 + 1;
    let month = if month_index < 10 {
        month_index + 3
    } else {
        month_index - 9
    };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

/// Days since 1970-01-01 of a proleptic Gregorian date (Howard Hinnant's
/// `days_from_civil`).
#[must_use]
pub fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let year_of_era = year - era * 400;
    let month_index = (month + 9) % 12;
    let day_of_year = (153 * month_index + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

#[cfg(test)]
mod tests;
