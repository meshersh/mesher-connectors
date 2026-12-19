// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! Periods and dates as Matomo takes them, and the period before one.

use mesher_connectors_kit::Failure;
use mesher_connectors_kit::time::{civil_from_days, days_from_civil, format_day, relative_day};
use serde::Deserialize;

use crate::{Params, invalid};

/// The longest window, in days, a `lastN` or `previousN` may span.
const MAX_DAYS: i64 = 3650;

/// What one row of a report covers.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Period {
    #[default]
    Day,
    Week,
    Month,
    Year,
    Range,
}

impl Period {
    /// The name Matomo gives it.
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Day => "day",
            Self::Week => "week",
            Self::Month => "month",
            Self::Year => "year",
            Self::Range => "range",
        }
    }
}

/// A checked period and date.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct When {
    pub(crate) period: Period,
    pub(crate) date: String,
}

impl When {
    /// `period` (default `day`) and `date` (default `yesterday`), the date
    /// checked to hold only what Matomo's dates hold.
    ///
    /// # Errors
    ///
    /// [`Failure::Connector`] for a date Matomo could not read.
    pub(crate) fn new(period: Option<Period>, date: Option<&str>) -> Result<Self, Failure> {
        let date = date.map_or("yesterday", str::trim);
        let valid = !date.is_empty()
            && date.len() <= 64
            && date
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b',' | b'-'));
        if !valid {
            return Err(invalid(format!(
                "date {date:?} is not a Matomo date: use YYYY-MM-DD, today, yesterday, lastN, \
                 previousN or YYYY-MM-DD,YYYY-MM-DD"
            )));
        }
        Ok(Self {
            period: period.unwrap_or_default(),
            date: date.to_owned(),
        })
    }

    /// The `period` and `date` parameters.
    pub(crate) fn params(&self) -> Params {
        vec![
            ("period".to_owned(), self.period.as_str().to_owned()),
            ("date".to_owned(), self.date.clone()),
        ]
    }

    /// Whether the date names a day relative to today, which only the
    /// site's own clock can say.
    pub(crate) fn is_relative(&self) -> bool {
        !self.date.split(',').all(is_iso_day)
    }

    /// This period and the one before it, as explicit dates, `today` being
    /// the site's today (unused when the date is explicit).
    ///
    /// # Errors
    ///
    /// [`Failure::Connector`] for a series (`last7` of days) or a date that
    /// names no day.
    pub(crate) fn window(&self, today: i64) -> Result<(Self, Self), Failure> {
        let (current, previous) = if self.period == Period::Range {
            let (start, end) = self.range(today)?;
            let days = end - start + 1;
            (
                format!("{},{}", format_day(start), format_day(end)),
                format!("{},{}", format_day(start - days), format_day(start - 1)),
            )
        } else {
            self.single()?;
            let day = day(&self.date, today)?;
            (format_day(day), format_day(self.before(day)))
        };
        Ok((
            Self {
                period: self.period,
                date: current,
            },
            Self {
                period: self.period,
                date: previous,
            },
        ))
    }

    /// Checks that the date names one period, not a series (`last7` of
    /// days).
    ///
    /// # Errors
    ///
    /// [`Failure::Connector`] for a series.
    pub(crate) fn single(&self) -> Result<(), Failure> {
        if self.period != Period::Range
            && (self.date.contains(',')
                || self.date.starts_with("last")
                || self.date.starts_with("previous"))
        {
            return Err(invalid(format!(
                "date {:?} names several {}s: this tool takes one period (or period range \
                 with lastN or YYYY-MM-DD,YYYY-MM-DD); getReport gives a series",
                self.date,
                self.period.as_str()
            )));
        }
        Ok(())
    }

    /// The first and last day of a range.
    fn range(&self, today: i64) -> Result<(i64, i64), Failure> {
        let count = |text: &str| {
            text.parse::<i64>()
                .ok()
                .filter(|n| (1..=MAX_DAYS).contains(n))
                .ok_or_else(|| {
                    invalid(format!(
                        "date {:?}: N must be 1 to {MAX_DAYS} days",
                        self.date
                    ))
                })
        };
        let (start, end) = if let Some(n) = self.date.strip_prefix("last") {
            let n = count(n)?;
            (today - n + 1, today)
        } else if let Some(n) = self.date.strip_prefix("previous") {
            let n = count(n)?;
            (today - n, today - 1)
        } else if let Some((from, to)) = self.date.split_once(',') {
            (day(from, today)?, day(to, today)?)
        } else {
            return Err(invalid(format!(
                "date {:?} is not a range: use lastN, previousN or YYYY-MM-DD,YYYY-MM-DD",
                self.date
            )));
        };
        if start > end {
            return Err(invalid(format!(
                "date {:?} ends before it starts",
                self.date
            )));
        }
        Ok((start, end))
    }

    /// A day in the period before the one holding `day`.
    fn before(&self, day: i64) -> i64 {
        let (year, month, _) = civil_from_days(day);
        match self.period {
            Period::Week => day - 7,
            Period::Month if month == 1 => days_from_civil(year - 1, 12, 1),
            Period::Month => days_from_civil(year, month - 1, 1),
            Period::Year => days_from_civil(year - 1, 1, 1),
            Period::Day | Period::Range => day - 1,
        }
    }
}

/// Whether `text` is a `YYYY-MM-DD` date.
fn is_iso_day(text: &str) -> bool {
    iso_day(text).is_some()
}

/// The day a `YYYY-MM-DD` date names, in days since the epoch.
pub(crate) fn iso_day(text: &str) -> Option<i64> {
    (text.len() == 10 && text.as_bytes()[4] == b'-')
        .then(|| relative_day(text, 0))
        .flatten()
}

/// The day `text` names, in days since the epoch.
fn day(text: &str, today: i64) -> Result<i64, Failure> {
    match text {
        "today" => Ok(today),
        "yesterday" => Ok(today - 1),
        other => iso_day(other).ok_or_else(|| {
            invalid(format!(
                "{other:?} is not a day: use YYYY-MM-DD, today or yesterday"
            ))
        }),
    }
}
