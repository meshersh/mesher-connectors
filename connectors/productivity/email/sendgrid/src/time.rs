// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! Dates: Mail Send and the suppression lists take Unix seconds, Single
//! Sends take ISO 8601 in UTC (`2026-12-22T17:00:00Z`) and the stats take
//! `YYYY-MM-DD`. Agents may give either form; they are converted here.

use mesher_connectors_kit::Failure;
use serde_json::Value;

use crate::sendgrid::invalid;

/// `value` as Unix seconds: a number as it is, an ISO 8601 date (midnight
/// UTC) or date-time (with `Z` or an offset), or a string of digits.
///
/// # Errors
///
/// [`Failure::Connector`] naming `field` when it is neither.
pub fn seconds(field: &str, value: &Value) -> Result<i64, Failure> {
    let parsed = match value {
        Value::Number(number) => number.as_i64(),
        Value::String(text) => parse(text.trim()),
        _ => None,
    };
    parsed.ok_or_else(|| {
        invalid(format!(
            "{field} must be Unix seconds or an ISO 8601 date-time such as \
             2026-12-22T17:00:00Z, not {value}"
        ))
    })
}

/// Unix seconds as ISO 8601 in UTC: `2026-12-22T17:00:00Z`.
pub fn iso(seconds: i64) -> String {
    let days = seconds.div_euclid(86_400);
    let clock = seconds.rem_euclid(86_400);
    let (year, month, day) = civil(days);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        clock / 3600,
        clock % 3600 / 60,
        clock % 60
    )
}

/// `text` when it is a calendar date `YYYY-MM-DD`.
///
/// # Errors
///
/// [`Failure::Connector`] naming `field` when it is not.
pub fn date(field: &str, text: &str) -> Result<String, Failure> {
    let text = text.trim();
    days(text)
        .map(|_| text.to_owned())
        .ok_or_else(|| invalid(format!("{field} must be a date YYYY-MM-DD, not {text:?}")))
}

/// Unix seconds of an ISO 8601 date or date-time, or of digits.
fn parse(text: &str) -> Option<i64> {
    if !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit()) {
        return text.parse().ok();
    }
    let (date, rest) = text.split_at_checked(10)?;
    let days = days(date)?;
    let clock = match rest.as_bytes().first() {
        None => 0,
        Some(b'T' | b't' | b' ') => clock(&rest[1..])?,
        Some(_) => return None,
    };
    Some(days * 86_400 + clock)
}

/// Days from 1970-01-01 to `YYYY-MM-DD`.
fn days(date: &str) -> Option<i64> {
    let bytes = date.as_bytes();
    if bytes.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-' {
        return None;
    }
    let year: i64 = number(&date[..4])?;
    let month: i64 = number(&date[5..7])?;
    let day: i64 = number(&date[8..10])?;
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let length = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        2 => 28,
        _ => return None,
    };
    if day == 0 || day > length {
        return None;
    }
    // Howard Hinnant's days_from_civil.
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (month + 9) % 12;
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    Some(era * 146_097 + doe - 719_468)
}

/// The date of `days` from 1970-01-01 (Howard Hinnant's
/// `civil_from_days`).
fn civil(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

/// Seconds into the UTC day of `HH:MM[:SS[.fff]](Z|±HH:MM)`.
fn clock(text: &str) -> Option<i64> {
    let zone_at = text.find(['Z', 'z', '+', '-'])?;
    let (time, zone) = text.split_at(zone_at);
    let mut parts = time.split(':');
    let hours: i64 = number(parts.next().unwrap_or_default())?;
    let minutes: i64 = number(parts.next()?)?;
    let seconds: i64 = match parts.next() {
        Some(seconds) => number(seconds.split_once('.').map_or(seconds, |(whole, _)| whole))?,
        None => 0,
    };
    if parts.next().is_some() || hours > 23 || minutes > 59 || seconds > 60 {
        return None;
    }
    let offset = match zone {
        "Z" | "z" => 0,
        _ => {
            let sign = if zone.starts_with('-') { -1 } else { 1 };
            let (h, m) = zone[1..].split_once(':')?;
            let (h, m): (i64, i64) = (number(h)?, number(m)?);
            if h > 23 || m > 59 {
                return None;
            }
            sign * (h * 3600 + m * 60)
        }
    };
    Some(hours * 3600 + minutes * 60 + seconds - offset)
}

/// `text` as a number when it is two to four ASCII digits.
fn number(text: &str) -> Option<i64> {
    if (2..=4).contains(&text.len()) && text.bytes().all(|b| b.is_ascii_digit()) {
        text.parse().ok()
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn iso_dates_and_times_become_unix_seconds() {
        for (value, expected) in [
            (json!(1_766_422_800), 1_766_422_800),
            (json!("1766422800"), 1_766_422_800),
            (json!("2025-12-22"), 1_766_361_600),
            (json!("2025-12-22T17:00:00Z"), 1_766_422_800),
            (json!("2025-12-22t17:00z"), 1_766_422_800),
            (json!("2025-12-22 09:00:00.250-08:00"), 1_766_422_800),
            (json!("2025-12-23T02:30:00+09:30"), 1_766_422_800),
            (json!("2024-02-29T00:00:00Z"), 1_709_164_800),
            (json!("2000-02-29"), 951_782_400),
            (json!("1969-12-31T23:59:59Z"), -1),
        ] {
            assert_eq!(seconds("at", &value).ok(), Some(expected), "{value}");
        }
    }

    #[test]
    fn anything_else_is_refused_naming_the_field() {
        for value in [
            json!(""),
            json!("tomorrow"),
            json!("2025-13-01"),
            json!("2025-02-29"),
            json!("2025-04-31"),
            json!("2025-12-00"),
            json!("2025/12/22"),
            json!("2025-12-22X"),
            json!("2025-12-22T17"),
            json!("2025-12-22T17:00"),
            json!("2025-12-22T24:00:00Z"),
            json!("2025-12-22T17:60:00Z"),
            json!("2025-12-22T17:00:61Z"),
            json!("2025-12-22T17:00:00:00Z"),
            json!("2025-12-22T17:00:00+0800"),
            json!("2025-12-22T17:00:00+24:00"),
            json!("2025-12-22T17:00:00+08:60"),
            json!("2025-12-22T1:00:00Z"),
            json!("20x5-12-22"),
            json!("2025-1x-22"),
            json!("2025-12-22T17Z"),
            json!("2025-12-2x"),
            json!("2025-12-22T17:0xZ"),
            json!("2025-12-22T17:00:0xZ"),
            json!("2025-12-22T17:00:00+0x:00"),
            json!("2025-12-22T17:00:00+08:0x"),
            json!("1900-02-29"),
            json!(1.5),
            json!(true),
        ] {
            let err = seconds("sendAt", &value).expect_err("refused");
            assert!(
                format!("{err:?}").contains("sendAt must be Unix seconds"),
                "{value}: {err:?}"
            );
        }
    }

    #[test]
    fn seconds_become_iso_in_utc() {
        assert_eq!(iso(1_766_422_800), "2025-12-22T17:00:00Z");
        assert_eq!(iso(1_709_164_800), "2024-02-29T00:00:00Z");
        assert_eq!(iso(951_782_400), "2000-02-29T00:00:00Z");
        assert_eq!(iso(-1), "1969-12-31T23:59:59Z");
        assert_eq!(iso(0), "1970-01-01T00:00:00Z");
    }

    #[test]
    fn dates_are_checked() {
        assert_eq!(
            date("startDate", " 2025-12-01 ").ok().as_deref(),
            Some("2025-12-01")
        );
        let err = date("startDate", "12/01/2025").expect_err("refused");
        assert!(
            format!("{err:?}").contains("startDate must be a date YYYY-MM-DD"),
            "{err:?}"
        );
    }
}
