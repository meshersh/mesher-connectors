// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use super::*;

/// 2026-12-19 in days since the epoch (Python:
/// `calendar.timegm((2026,12,19,0,0,0)) // 86400`).
const DEC_19_2026: i64 = 20_806;

#[test]
fn times_parse_as_unix_seconds_or_iso_8601() {
    let good = [
        ("1796083200", 1_796_083_200),
        ("2026-12-01", 1_796_083_200),
        ("2024-02-29", 1_709_164_800),
        ("1969-12-31", -86_400),
        ("2000-03-01", 951_868_800),
        ("2026-12-01T09:30", 1_796_117_400),
        ("2026-12-01t09:30:15Z", 1_796_117_415),
        ("2026-12-01 09:30:15.250z", 1_796_117_415),
        ("2026-12-01T10:30:15+01:00", 1_796_117_415),
        ("2026-12-01T04:00:15-0530", 1_796_117_415),
    ];
    for (text, seconds) in good {
        assert_eq!(parse_time(text), Some(seconds), "{text}");
    }
    let bad = [
        "",
        "2026-12",
        "2026-13-01",
        "2026-00-01",
        "2026-02-29",
        "2026-04-31",
        "2026-12-32",
        "2026-12-1x",
        "2026-1x-01",
        "2026/12/01",
        "2026-12-01X09:30",
        "2026-12-01T9:30",
        "2026-12-01T09",
        "2026-12-01T09:3x",
        "2026-12-01T24:00",
        "2026-12-01T09:60",
        "2026-12-01T09:30:61",
        "2026-12-01T09:30:5",
        "2026-12-01T09:30:15:00",
        "2026-12-01T09:30:15.x",
        "2026-12-01T09:30+1",
        "2026-12-01T09:30+01:6",
        "2026-12-01T09:30+24:00",
        "2026-12-01T09:30+01:60",
        "99999999999999999999",
    ];
    for text in bad {
        assert_eq!(parse_time(text), None, "{text}");
    }
}

#[test]
fn today_is_the_pacific_day() {
    // 2026-12-19T06:00:00Z is still 18 December in Pacific Time.
    assert_eq!(pacific_today(1_797_660_000), DEC_19_2026 - 1);
    // 2026-12-19T09:00:00Z is 19 December there.
    assert_eq!(pacific_today(1_797_670_800), DEC_19_2026);
}

#[test]
fn days_are_read_from_dates_and_relative_words() {
    assert_eq!(relative_day("2026-12-19", 0), Some(DEC_19_2026));
    assert_eq!(relative_day(" today ", DEC_19_2026), Some(DEC_19_2026));
    assert_eq!(
        relative_day("yesterday", DEC_19_2026),
        Some(DEC_19_2026 - 1)
    );
    assert_eq!(
        relative_day("28daysAgo", DEC_19_2026),
        Some(DEC_19_2026 - 28)
    );
    for bad in [
        "daysAgo",
        "-1daysAgo",
        "99999999999999999999daysAgo",
        "2026-12-19T00:00",
        "2026-13-01",
        "1798156800",
        "last week",
    ] {
        assert_eq!(relative_day(bad, DEC_19_2026), None, "{bad}");
    }
}

#[test]
fn days_are_formatted_and_split_into_dates() {
    assert_eq!(format_day(DEC_19_2026), "2026-12-19");
    assert_eq!(format_day(0), "1970-01-01");
    assert_eq!(format_day(-1), "1969-12-31");
    for date in ["2024-02-29", "2000-03-01", "1900-03-01", "2025-01-31"] {
        let days = relative_day(date, 0).unwrap();
        assert_eq!(format_day(days), date);
        let (year, month, day) = civil_from_days(days);
        assert_eq!(days_from_civil(year, month, day), days);
    }
}
