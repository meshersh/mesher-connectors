// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! Search Console dates: `YYYY-MM-DD` in Pacific Time, which agents may
//! also write as `today`, `yesterday` or `NdaysAgo`. Dates are counted as
//! days since 1970-01-01.

use mesher_connectors_kit::time::parse_time;

/// Seconds Pacific (Standard) Time is behind UTC: the day Search Console
/// reports in.
const PACIFIC_OFFSET: i64 = 8 * 3600;

/// Seconds in a day.
const DAY: i64 = 86_400;

/// Today in Pacific Time at Unix time `now`, in days since the epoch.
pub fn today(now: i64) -> i64 {
    (now - PACIFIC_OFFSET).div_euclid(DAY)
}

/// The day `text` names (`2026-12-01`, `today`, `yesterday`,
/// `28daysAgo`), in days since the epoch; `None` when it names none.
pub fn day(text: &str, today: i64) -> Option<i64> {
    let text = text.trim();
    match text {
        "today" => return Some(today),
        "yesterday" => return Some(today - 1),
        _ => {}
    }
    if let Some(count) = text.strip_suffix("daysAgo") {
        if count.is_empty() || !count.bytes().all(|b| b.is_ascii_digit()) {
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
pub fn format(days: i64) -> String {
    let (year, month, day) = civil(days);
    format!("{year:04}-{month:02}-{day:02}")
}

/// The same date a year before `days` (28 February for 29 February).
pub fn year_before(days: i64) -> i64 {
    let (year, month, day) = civil(days);
    let day = if month == 2 && day == 29 { 28 } else { day };
    from_civil(year - 1, month, day)
}

/// The year, month and day of `days` since the epoch (Howard Hinnant's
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

/// The days since the epoch of a year, month and day (Howard Hinnant's
/// `days_from_civil`).
fn from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let yoe = year - era * 400;
    let mp = if month > 2 { month - 3 } else { month + 9 };
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 2026-12-19 in days since the epoch (Python:
    /// `calendar.timegm((2026,12,19,0,0,0)) // 86400`).
    const DEC_19_2026: i64 = 20_806;

    #[test]
    fn today_is_the_pacific_day() {
        // 2026-12-19T06:00:00Z is still 18 December in Pacific Time.
        assert_eq!(today(1_797_660_000), DEC_19_2026 - 1);
        // 2026-12-19T09:00:00Z is 19 December there.
        assert_eq!(today(1_797_670_800), DEC_19_2026);
    }

    #[test]
    fn days_are_read_from_dates_and_relative_words() {
        assert_eq!(day("2026-12-19", 0), Some(DEC_19_2026));
        assert_eq!(day(" today ", DEC_19_2026), Some(DEC_19_2026));
        assert_eq!(day("yesterday", DEC_19_2026), Some(DEC_19_2026 - 1));
        assert_eq!(day("28daysAgo", DEC_19_2026), Some(DEC_19_2026 - 28));
        for bad in [
            "daysAgo",
            "-1daysAgo",
            "99999999999999999999daysAgo",
            "2026-12-19T00:00",
            "2026-13-01",
            "1798156800",
            "last week",
        ] {
            assert_eq!(day(bad, DEC_19_2026), None, "{bad}");
        }
    }

    #[test]
    fn dates_are_formatted_and_moved_back_a_year() {
        assert_eq!(format(DEC_19_2026), "2026-12-19");
        assert_eq!(format(0), "1970-01-01");
        assert_eq!(format(day("2024-02-29", 0).unwrap()), "2024-02-29");
        assert_eq!(format(day("2000-03-01", 0).unwrap()), "2000-03-01");
        assert_eq!(format(year_before(DEC_19_2026)), "2025-12-19");
        assert_eq!(
            format(year_before(day("2024-02-29", 0).unwrap())),
            "2023-02-28"
        );
        assert_eq!(
            format(year_before(day("2025-01-31", 0).unwrap())),
            "2024-01-31"
        );
    }
}
