// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! The tools: their inputs, the requests they make and the answers they
//! give. Field names follow the manifest's schemas.

use mesher_connectors_kit::Failure;
use mesher_sdk::ConnectorError;
use serde::Deserialize;
use serde_json::Value;

pub mod accounts;
pub mod campaigns;
pub mod create;
pub mod ideas;
pub mod keywords;
pub mod mutate;
pub mod query;
pub mod report;

/// The most a money amount may be, in currency units: far above any
/// budget or bid, and well inside what micros hold.
const MAX_AMOUNT: f64 = 1e9;

/// Input the API would refuse, refused before anything is sent.
pub fn invalid(message: impl Into<String>) -> Failure {
    Failure::Connector(ConnectorError::InvalidInput(message.into()))
}

/// A customer id as the API takes it: digits only. Takes `123-456-7890`,
/// `1234567890` or `customers/1234567890`.
pub fn customer_id(raw: &str, field: &str) -> Result<String, Failure> {
    let trimmed = raw.trim();
    let bare = trimmed.strip_prefix("customers/").unwrap_or(trimmed);
    let digits: String = bare.chars().filter(|c| !matches!(c, '-' | ' ')).collect();
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return Err(invalid(format!(
            "{field} {raw:?} is not a customer id: give its digits, such as 1234567890 or 123-456-7890"
        )));
    }
    Ok(digits)
}

/// An id such as a campaign's or an ad group's: digits only.
pub fn id(raw: &str, field: &str) -> Result<String, Failure> {
    if raw.is_empty() || !raw.bytes().all(|b| b.is_ascii_digit()) {
        return Err(invalid(format!(
            "{field} {raw:?} is not an id: digits only"
        )));
    }
    Ok(raw.to_owned())
}

/// Every id in `raw`, checked as [`id`] does.
pub fn ids(raw: &[String], field: &str) -> Result<Vec<String>, Failure> {
    raw.iter().map(|value| id(value, field)).collect()
}

/// `amount` currency units in micros, the API's unit for money.
pub fn micros(amount: f64, field: &str) -> Result<i64, Failure> {
    if !amount.is_finite() || amount <= 0.0 || amount > MAX_AMOUNT {
        return Err(invalid(format!(
            "{field} must be a positive amount in the account's currency, such as 25 or 0.75"
        )));
    }
    #[expect(
        clippy::cast_possible_truncation,
        reason = "checked above: a positive amount of at most 1e15 micros"
    )]
    Ok((amount * 1_000_000.0).round() as i64)
}

/// `micros` in currency units.
pub fn units(micros: f64) -> f64 {
    micros.round() / 1_000_000.0
}

/// An int64 the API sends as a string (or, rarely, a number), as a float;
/// absent is zero.
pub fn number(value: Option<&Value>) -> f64 {
    match value {
        Some(Value::String(text)) => text.parse().unwrap_or_default(),
        Some(value) => value.as_f64().unwrap_or_default(),
        None => 0.0,
    }
}

/// An int64 the API sends as a string, as an integer; absent is zero.
pub fn count(value: Option<&Value>) -> u64 {
    match value {
        Some(Value::String(text)) => text.parse().unwrap_or_default(),
        Some(value) => value.as_u64().unwrap_or_default(),
        None => 0,
    }
}

/// The last segment of a resource name: the id in
/// `customers/1/campaigns/2`, or the part after `~` in
/// `customers/1/adGroupCriteria/2~3`.
pub fn last_id(resource_name: &str) -> String {
    let tail = resource_name.rsplit('/').next().unwrap_or_default();
    tail.rsplit('~').next().unwrap_or_default().to_owned()
}

/// A date as `YYYY-MM-DD`.
pub fn date(raw: &str, field: &str) -> Result<String, Failure> {
    let bytes = raw.as_bytes();
    let shaped = bytes.len() == 10
        && bytes.iter().enumerate().all(|(at, b)| match at {
            4 | 7 => *b == b'-',
            _ => b.is_ascii_digit(),
        });
    if !shaped {
        return Err(invalid(format!(
            "{field} {raw:?} is not a date: use YYYY-MM-DD"
        )));
    }
    Ok(raw.to_owned())
}

/// A keyword's match type.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum MatchType {
    Exact,
    Phrase,
    Broad,
}

impl MatchType {
    /// The API's name.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Exact => "EXACT",
            Self::Phrase => "PHRASE",
            Self::Broad => "BROAD",
        }
    }
}

/// A keyword's text, checked against the API's limits: at most 80
/// characters and 10 words.
pub fn keyword_text(text: &str) -> Result<String, Failure> {
    let text = text.trim();
    if text.is_empty() || text.chars().count() > 80 || text.split_whitespace().count() > 10 {
        return Err(invalid(format!(
            "keyword {text:?}: give 1 to 80 characters and at most 10 words"
        )));
    }
    Ok(text.to_owned())
}
