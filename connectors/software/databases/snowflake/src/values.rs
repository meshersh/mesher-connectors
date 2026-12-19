// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! A result's columns and its values typed. The SQL API sends every value
//! as a string (`"42"`, `"true"`, a date as days since 1970, a timestamp as
//! seconds since 1970, a `VARIANT` as JSON text); rows are answered as
//! objects keyed by column with numbers, booleans, ISO 8601 dates and times
//! and parsed JSON in their place.

use mesher_connectors_kit::time::{DAY, civil_from_days, format_day};
use serde_json::{Map, Number, Value, json};

use super::list;

/// The most significant digits a decimal keeps as a JSON number; longer
/// ones stay text, so no digit is lost.
const EXACT_DIGITS: usize = 15;

/// How a column's values are typed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    /// `NUMBER` with scale 0.
    Integer,
    /// `NUMBER` with a scale, or `DECFLOAT`.
    Decimal,
    /// `FLOAT`.
    Float,
    /// `BOOLEAN`.
    Boolean,
    /// `DATE`: days since 1970-01-01.
    Date,
    /// `TIME`: seconds since midnight.
    Time,
    /// `TIMESTAMP_NTZ`: wall-clock time, no zone.
    Wall,
    /// `TIMESTAMP_LTZ`: an instant, answered in UTC.
    Instant,
    /// `TIMESTAMP_TZ`: an instant with its offset.
    Zoned,
    /// `VARIANT`, `OBJECT`, `ARRAY`, vectors and geography: JSON text.
    Json,
    /// Everything else, kept as text.
    Text,
}

/// A result column.
#[derive(Debug, Clone)]
pub(crate) struct Column {
    /// The key of its values in the row objects: its name, with `_2`, `_3`…
    /// after a name an earlier column has.
    pub(crate) key: String,
    kind: Kind,
    /// What the answer's `columns` shows of it.
    pub(crate) shown: Value,
}

/// The columns of a result, from its `resultSetMetaData.rowType`.
pub(crate) fn columns_of(result: &Value) -> Vec<Column> {
    let mut out: Vec<Column> = Vec::new();
    for column in list(&result["resultSetMetaData"]["rowType"]) {
        let name = column["name"].as_str().unwrap_or_default();
        let mut key = name.to_owned();
        let mut n = 1;
        while out.iter().any(|earlier| earlier.key == key) {
            n += 1;
            key = format!("{name}_{n}");
        }
        let raw = column["type"]
            .as_str()
            .unwrap_or_default()
            .to_ascii_lowercase();
        let scale = column["scale"].as_i64().unwrap_or_default();
        let kind = match raw.as_str() {
            "fixed" if scale == 0 => Kind::Integer,
            "fixed" | "decfloat" => Kind::Decimal,
            "real" => Kind::Float,
            "boolean" => Kind::Boolean,
            "date" => Kind::Date,
            "time" => Kind::Time,
            "timestamp_ntz" => Kind::Wall,
            "timestamp_ltz" => Kind::Instant,
            "timestamp_tz" => Kind::Zoned,
            "variant" | "object" | "array" | "map" | "vector" | "geography" | "geometry" => {
                Kind::Json
            }
            _ => Kind::Text,
        };
        let shown_type = match (raw.as_str(), column["precision"].as_i64()) {
            ("fixed", Some(precision)) => format!("NUMBER({precision},{scale})"),
            ("fixed", None) => "NUMBER".to_owned(),
            ("real", _) => "FLOAT".to_owned(),
            ("text", _) => "VARCHAR".to_owned(),
            _ => raw.to_ascii_uppercase(),
        };
        let mut shown = Map::new();
        shown.insert("name".into(), json!(key));
        shown.insert("type".into(), json!(shown_type));
        if let Some(nullable) = column["nullable"].as_bool() {
            shown.insert("nullable".into(), json!(nullable));
        }
        out.push(Column {
            key,
            kind,
            shown: Value::Object(shown),
        });
    }
    out
}

/// The row `raw` (a list of values in column order) as an object of typed
/// values.
pub(crate) fn row_of(columns: &[Column], raw: &Value) -> Map<String, Value> {
    columns
        .iter()
        .zip(list(raw))
        .map(|(column, value)| (column.key.clone(), typed(column.kind, value)))
        .collect()
}

/// `value` typed as `kind` says; a value that does not read as its kind
/// stays as sent.
fn typed(kind: Kind, value: &Value) -> Value {
    let Some(text) = value.as_str() else {
        return value.clone();
    };
    let converted =
        match kind {
            Kind::Integer => text.parse::<i64>().ok().map(Value::from),
            Kind::Decimal => decimal(text),
            Kind::Float => text
                .parse::<f64>()
                .ok()
                .and_then(Number::from_f64)
                .map(Value::Number),
            Kind::Boolean => match text.to_ascii_lowercase().as_str() {
                "true" => Some(Value::Bool(true)),
                "false" => Some(Value::Bool(false)),
                _ => None,
            },
            Kind::Date => text.parse::<i64>().ok().map(|days| json!(format_day(days))),
            Kind::Time => epoch(text)
                .map(|(seconds, fraction)| json!(clock(seconds.rem_euclid(DAY), &fraction))),
            Kind::Wall => epoch(text).map(|(seconds, fraction)| json!(moment(seconds, &fraction))),
            Kind::Instant => epoch(text)
                .map(|(seconds, fraction)| json!(format!("{}Z", moment(seconds, &fraction)))),
            Kind::Zoned => zoned(text),
            Kind::Json => serde_json::from_str(text).ok(),
            Kind::Text => None,
        };
    converted.unwrap_or_else(|| value.clone())
}

/// A decimal as a JSON number when it has at most [`EXACT_DIGITS`]
/// significant digits.
fn decimal(text: &str) -> Option<Value> {
    let digits = text
        .bytes()
        .filter(u8::is_ascii_digit)
        .skip_while(|digit| *digit == b'0')
        .count();
    if digits > EXACT_DIGITS || text.contains(['e', 'E']) {
        return None;
    }
    let number = text.parse::<f64>().ok()?;
    Number::from_f64(number).map(Value::Number)
}

/// Seconds since 1970 as the SQL API writes them (`-12.500000000`): whole
/// seconds (rounded down) and the digits of the fraction after them,
/// trailing zeros left out.
fn epoch(text: &str) -> Option<(i64, String)> {
    let (negative, rest) = match text.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, text),
    };
    let (whole, fraction) = rest.split_once('.').unwrap_or((rest, ""));
    let digits = |part: &str| part.bytes().all(|byte| byte.is_ascii_digit());
    if whole.is_empty() || !digits(whole) || !digits(fraction) || fraction.len() > 9 {
        return None;
    }
    let whole: i64 = whole.parse().ok()?;
    let parts: u64 = format!("{fraction:0<9}").parse().unwrap_or_default();
    let (seconds, parts) = match (negative, parts) {
        (false, _) => (whole, parts),
        (true, 0) => (-whole, 0),
        (true, _) => (-whole - 1, 1_000_000_000 - parts),
    };
    let fraction = format!("{parts:09}").trim_end_matches('0').to_owned();
    Some((seconds, fraction))
}

/// `HH:MM:SS` of `seconds` since midnight, with `.fraction` when it has one.
fn clock(seconds: i64, fraction: &str) -> String {
    let mut out = format!(
        "{:02}:{:02}:{:02}",
        seconds / 3600,
        seconds % 3600 / 60,
        seconds % 60
    );
    if !fraction.is_empty() {
        out.push('.');
        out.push_str(fraction);
    }
    out
}

/// `YYYY-MM-DDTHH:MM:SS[.fraction]` of `seconds` since 1970.
fn moment(seconds: i64, fraction: &str) -> String {
    let (year, month, day) = civil_from_days(seconds.div_euclid(DAY));
    format!(
        "{year:04}-{month:02}-{day:02}T{}",
        clock(seconds.rem_euclid(DAY), fraction)
    )
}

/// A `TIMESTAMP_TZ` value (`1616173619.000000000 1500`: seconds since 1970
/// and the offset in minutes plus 1440) in its own offset:
/// `2021-03-19T18:06:59+01:00`.
fn zoned(text: &str) -> Option<Value> {
    let (instant, offset) = text.split_once(' ')?;
    let (seconds, fraction) = epoch(instant)?;
    let minutes = offset.parse::<i64>().ok()? - 1440;
    if minutes.abs() > 24 * 60 {
        return None;
    }
    let sign = if minutes < 0 { '-' } else { '+' };
    let local = moment(seconds + minutes * 60, &fraction);
    Some(json!(format!(
        "{local}{sign}{:02}:{:02}",
        minutes.abs() / 60,
        minutes.abs() % 60
    )))
}
