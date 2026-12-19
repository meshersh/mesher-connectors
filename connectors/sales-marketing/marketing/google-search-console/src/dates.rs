// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! Search Console dates: `YYYY-MM-DD` in Pacific Time, which agents may
//! also write as `today`, `yesterday` or `NdaysAgo` (the kit's `time`
//! reads and writes them). Dates are counted as days since 1970-01-01.

use mesher_connectors_kit::time::{civil_from_days, days_from_civil};
pub use mesher_connectors_kit::time::{
    format_day as format, pacific_today as today, relative_day as day,
};

/// The same date a year before `days` (28 February for 29 February).
pub fn year_before(days: i64) -> i64 {
    let (year, month, day) = civil_from_days(days);
    let day = if month == 2 && day == 29 { 28 } else { day };
    days_from_civil(year - 1, month, day)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 2026-12-19 in days since the epoch (Python:
    /// `calendar.timegm((2026,12,19,0,0,0)) // 86400`).
    const DEC_19_2026: i64 = 20_806;

    #[test]
    fn dates_are_moved_back_a_year() {
        assert_eq!(format(year_before(DEC_19_2026)), "2025-12-19");
        assert_eq!(
            format(year_before(day("2024-02-29", 0).unwrap())),
            "2023-02-28"
        );
        assert_eq!(
            format(year_before(day("2025-01-31", 0).unwrap())),
            "2024-01-31"
        );
        assert_eq!(today(1_797_670_800), DEC_19_2026);
    }
}
