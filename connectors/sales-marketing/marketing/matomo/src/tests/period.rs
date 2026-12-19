// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use mesher_connectors_kit::Failure;

use crate::period::{Period, When};

/// 2026-12-19, in days since the epoch.
const TODAY: i64 = 20_806;

fn when(period: Period, date: &str) -> When {
    When::new(Some(period), Some(date)).unwrap()
}

fn window(period: Period, date: &str) -> (String, String) {
    let (current, previous) = when(period, date).window(TODAY).unwrap();
    assert_eq!(current.period, period);
    (current.date, previous.date)
}

fn refusal(failure: &Failure) -> String {
    format!("{failure:?}")
}

#[test]
fn defaults_are_yesterday_by_day() {
    let default = When::new(None, None).unwrap();
    assert_eq!(
        (default.period, default.date.as_str()),
        (Period::Day, "yesterday")
    );
    assert!(default.is_relative());
    assert!(!when(Period::Range, "2026-11-01,2026-11-30").is_relative());
    assert!(when(Period::Range, "2026-11-01,today").is_relative());
    for (period, name) in [
        (Period::Day, "day"),
        (Period::Week, "week"),
        (Period::Month, "month"),
        (Period::Year, "year"),
        (Period::Range, "range"),
    ] {
        assert_eq!(period.as_str(), name);
    }
}

#[test]
fn dates_hold_only_what_matomo_reads() {
    for date in ["", "  ", "2026-12-01;DROP", &"1".repeat(65), "2026/12/01"] {
        let failure = When::new(None, Some(date)).unwrap_err();
        assert!(refusal(&failure).contains("is not a Matomo date"), "{date}");
    }
}

#[test]
fn the_period_before_one_day_week_month_or_year() {
    assert_eq!(
        window(Period::Day, "today"),
        ("2026-12-19".into(), "2026-12-18".into())
    );
    assert_eq!(
        window(Period::Day, "yesterday"),
        ("2026-12-18".into(), "2026-12-17".into())
    );
    assert_eq!(
        window(Period::Day, "2026-03-01"),
        ("2026-03-01".into(), "2026-02-28".into())
    );
    assert_eq!(
        window(Period::Week, "2026-12-16"),
        ("2026-12-16".into(), "2026-12-09".into())
    );
    assert_eq!(
        window(Period::Month, "2026-03-31"),
        ("2026-03-31".into(), "2026-02-01".into())
    );
    assert_eq!(
        window(Period::Month, "2026-01-15"),
        ("2026-01-15".into(), "2025-12-01".into())
    );
    assert_eq!(
        window(Period::Year, "2026-06-01"),
        ("2026-06-01".into(), "2025-01-01".into())
    );
}

#[test]
fn the_days_before_a_range() {
    assert_eq!(
        window(Period::Range, "last7"),
        (
            "2026-12-13,2026-12-19".into(),
            "2026-12-06,2026-12-12".into()
        )
    );
    assert_eq!(
        window(Period::Range, "previous30"),
        (
            "2026-11-19,2026-12-18".into(),
            "2026-10-20,2026-11-18".into()
        )
    );
    assert_eq!(
        window(Period::Range, "2026-11-01,2026-11-30"),
        (
            "2026-11-01,2026-11-30".into(),
            "2026-10-02,2026-10-31".into()
        )
    );
    assert_eq!(
        window(Period::Range, "2026-12-01,yesterday"),
        (
            "2026-12-01,2026-12-18".into(),
            "2026-11-13,2026-11-30".into()
        )
    );
}

#[test]
fn series_and_dates_that_name_no_day_are_refused() {
    for (period, date, part) in [
        (Period::Day, "last7", "names several days"),
        (Period::Month, "previous3", "names several months"),
        (Period::Week, "2026-11-01,2026-11-30", "names several weeks"),
        (Period::Day, "tomorrow", "is not a day"),
        (Period::Day, "2026-13-01", "is not a day"),
        (Period::Range, "last0", "N must be 1 to 3650"),
        (Period::Range, "lastx", "N must be 1 to 3650"),
        (Period::Range, "previous9999", "N must be 1 to 3650"),
        (Period::Range, "2026-11-01", "is not a range"),
        (
            Period::Range,
            "2026-11-30,2026-11-01",
            "ends before it starts",
        ),
        (Period::Range, "2026-11-01,soon", "is not a day"),
        (Period::Range, "soon,2026-11-01", "is not a day"),
    ] {
        let failure = when(period, date).window(TODAY).unwrap_err();
        assert!(refusal(&failure).contains(part), "{date}: {part}");
    }
    assert!(when(Period::Range, "last7").single().is_ok());
}
