// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! Dates: Copper takes Unix timestamps in seconds; agents may give those
//! or ISO 8601 (`2026-12-22`, `2026-12-22T17:00:00Z`,
//! `2026-12-22T09:00:00-08:00`), which become seconds here.

use mesher_connectors_kit::Failure;
use serde_json::{Map, Value};

use crate::copper::invalid;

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
            "{field} must be Unix seconds or an ISO 8601 date such as 2026-12-22 or \
             2026-12-22T17:00:00Z, not {value}"
        ))
    })
}

/// Every key of `fields` that is a date Copper keeps in seconds, as
/// seconds: a key ending in `_date` (`due_date`, `minimum_created_date`…)
/// but `close_date`, which Copper keeps as text in the account's format.
///
/// # Errors
///
/// As [`seconds`], for the first date that is not one.
pub fn dates(fields: &mut Map<String, Value>) -> Result<(), Failure> {
    for (key, value) in fields.iter_mut() {
        if key.ends_with("_date") && key != "close_date" && !value.is_null() {
            *value = Value::from(seconds(key, value)?);
        }
    }
    Ok(())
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
        for (text, want) in [
            ("1970-01-01", 0),
            ("2026-12-22", 1_797_897_600),
            ("2026-12-22T17:00:00Z", 1_797_958_800),
            ("2026-12-22t17:00z", 1_797_958_800),
            ("2026-12-22 17:00:00.250Z", 1_797_958_800),
            ("2026-12-22T09:00:00-08:00", 1_797_958_800),
            ("2026-12-23T01:00:00+08:00", 1_797_958_800),
            ("2024-02-29", 1_709_164_800),
            ("2000-03-01", 951_868_800),
            ("1797958800", 1_797_958_800),
        ] {
            assert_eq!(parse(text), Some(want), "{text}");
        }
    }

    #[test]
    fn anything_else_is_not_a_date() {
        for text in [
            "",
            "tomorrow",
            "2026-12-2",
            "2026/12/22",
            "2026-13-01",
            "2026-00-10",
            "2026-02-29",
            "2026-04-31",
            "2026-12-00",
            "2026-12-22X",
            "2026-12-22T17:00",
            "2026-12-22T24:00Z",
            "2026-12-22T17:60Z",
            "2026-12-22T17:00:61Z",
            "2026-12-22T17:00:00:00Z",
            "2026-12-22T17Z",
            "2026-12-22T17:00+0800",
            "2026-12-22T17:00+24:00",
            "2026-12-22T17:00+08:60",
            "2026-12-22T1:00Z",
            "20a6-12-22",
            "2026-1a-22",
            "2026-12-2a",
            "2026-12-22Ta7:00Z",
            "2026-12-22T17:a0Z",
            "2026-12-22T17:00:a0Z",
            "2026-12-22T17:00+a8:00",
            "2026-12-22T17:00+08:a0",
            "２０２６-12-22",
        ] {
            assert_eq!(parse(text), None, "{text}");
        }
    }

    #[test]
    fn numbers_pass_and_other_values_are_refused_by_name() {
        assert_eq!(
            seconds("due_date", &json!(1_797_958_800)).ok(),
            Some(1_797_958_800)
        );
        assert_eq!(
            seconds("due_date", &json!("2026-12-22")).ok(),
            Some(1_797_897_600)
        );
        for value in [json!(1.5), json!(true), json!("soon")] {
            let err = seconds("due_date", &value).expect_err("not a date");
            assert!(
                format!("{err:?}").contains("due_date must be Unix seconds"),
                "{err:?}"
            );
        }
    }

    #[test]
    fn only_date_keys_but_close_date_are_converted() {
        let mut fields = json!({
            "due_date": "2026-12-22",
            "reminder_date": null,
            "close_date": "12/31/2026",
            "name": "2026-12-22",
            "minimum_created_date": 5
        });
        dates(fields.as_object_mut().unwrap()).unwrap();
        assert_eq!(
            fields,
            json!({
                "due_date": 1_797_897_600,
                "reminder_date": null,
                "close_date": "12/31/2026",
                "name": "2026-12-22",
                "minimum_created_date": 5
            })
        );
        let mut bad = json!({ "due_date": "soon" });
        assert!(dates(bad.as_object_mut().unwrap()).is_err());
    }
}
