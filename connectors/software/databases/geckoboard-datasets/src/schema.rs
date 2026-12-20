// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! Dataset ids, field definitions and the rows they take, checked before
//! anything is sent (the API cannot read a dataset's fields back).

use std::fmt::Write as _;

use mesher_connectors_kit::time::parse_time;
use mesher_connectors_kit::{Failure, cut};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::invalid;

/// The most fields a dataset has.
pub(crate) const MAX_FIELDS: usize = 80;

/// The most characters a string value has.
pub(crate) const MAX_STRING: usize = 256;

/// The most problems one refusal lists.
const MAX_PROBLEMS: usize = 10;

/// The time units a duration field counts in.
const TIME_UNITS: [&str; 4] = ["milliseconds", "seconds", "minutes", "hours"];

/// A field's type.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Kind {
    Date,
    Datetime,
    Duration,
    Money,
    Number,
    Percentage,
    String,
}

impl Kind {
    /// What a value of this type looks like, for a refusal.
    fn expects(self) -> &'static str {
        match self {
            Self::Date => "a date as YYYY-MM-DD (2026-12-20)",
            Self::Datetime => "an ISO 8601 date-time (2026-12-20T09:30:00Z)",
            Self::Duration => "a number of the field's time unit",
            Self::Money => "an integer in the currency's smallest unit (cents: 1000 is 10.00)",
            Self::Number => "a number",
            Self::Percentage => "a number (0.35 is 35%)",
            Self::String => "text of at most 256 characters",
        }
    }

    /// Whether `value` (not null) fits this type.
    fn fits(self, value: &Value) -> bool {
        match self {
            Self::Date => value
                .as_str()
                .is_some_and(|text| text.len() == 10 && parse_time(text).is_some()),
            Self::Datetime => value.as_str().is_some_and(|text| {
                text.as_bytes().get(10) == Some(&b'T') && parse_time(text).is_some()
            }),
            Self::Money => value.is_i64() || value.is_u64(),
            Self::String => value
                .as_str()
                .is_some_and(|text| text.chars().count() <= MAX_STRING),
            Self::Duration | Self::Number | Self::Percentage => value.is_number(),
        }
    }
}

/// A field as agents define it.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Spec {
    #[serde(rename = "type")]
    kind: Kind,
    name: Option<String>,
    #[serde(default)]
    optional: bool,
    currency_code: Option<String>,
    time_unit: Option<String>,
}

/// A checked field.
#[derive(Debug)]
pub(crate) struct Field {
    key: String,
    kind: Kind,
    optional: bool,
    /// The definition as the API takes it.
    body: Map<String, Value>,
}

impl Field {
    /// What is wrong with `value` in this field, if anything.
    fn problem(&self, value: Option<&Value>) -> Option<String> {
        match value {
            None | Some(Value::Null) => {
                (!self.optional).then(|| "missing, and the field is not optional".to_owned())
            }
            Some(value) => (!self.kind.fits(value)).then(|| {
                format!(
                    "{} is not {}",
                    cut(&value.to_string(), 40),
                    self.kind.expects()
                )
            }),
        }
    }
}

/// A dataset's checked definition.
#[derive(Debug)]
pub(crate) struct Schema {
    fields: Vec<Field>,
    unique_by: Vec<String>,
}

/// The dataset id, trimmed, when Geckoboard takes it: at least 3
/// characters of lowercase letters, digits, dots, hyphens and underscores,
/// starting and ending with a letter or digit (`sales.by_day`).
///
/// # Errors
///
/// [`Failure::Connector`] when it is not such an id.
pub(crate) fn dataset_id(given: &str) -> Result<&str, Failure> {
    let id = given.trim();
    let edge = |byte: u8| byte.is_ascii_lowercase() || byte.is_ascii_digit();
    let bytes = id.as_bytes();
    let valid = bytes.len() >= 3
        && edge(bytes[0])
        && edge(bytes[bytes.len() - 1])
        && bytes
            .iter()
            .all(|byte| edge(*byte) || matches!(byte, b'.' | b'-' | b'_'));
    if valid {
        Ok(id)
    } else {
        Err(invalid(format!(
            "dataset {given:?} is not a dataset id: use at least 3 lowercase letters, digits, \
             dots, hyphens or underscores, starting and ending with a letter or digit, such as \
             sales.by_day"
        )))
    }
}

/// The definition `fields` and `unique_by` make.
///
/// # Errors
///
/// [`Failure::Connector`] listing every problem: no fields or too many, a
/// field the API would refuse, or a unique key that is not a string, date
/// or datetime field.
pub(crate) fn schema(fields: &Map<String, Value>, unique_by: &[String]) -> Result<Schema, Failure> {
    let mut problems = Vec::new();
    if fields.is_empty() || fields.len() > MAX_FIELDS {
        problems.push(format!(
            "fields takes 1 to {MAX_FIELDS} fields, not {}",
            fields.len()
        ));
    }
    let mut checked = Vec::new();
    for (key, value) in fields {
        match field(key, value) {
            Ok(field) => checked.push(field),
            Err(problem) => problems.push(problem),
        }
    }
    for key in unique_by {
        match checked.iter().find(|field| field.key == *key) {
            Some(field) if matches!(field.kind, Kind::String | Kind::Date | Kind::Datetime) => {}
            Some(field) => problems.push(format!(
                "uniqueBy {key:?} is a {} field: only string, date and datetime fields can be \
                 unique keys",
                json!(field.kind)
            )),
            None if fields.contains_key(key) => {}
            None => problems.push(format!("uniqueBy {key:?} is not one of the fields")),
        }
    }
    refuse(&problems)?;
    Ok(Schema {
        fields: checked,
        unique_by: unique_by.to_vec(),
    })
}

/// The field `key` that `value` defines.
fn field(key: &str, value: &Value) -> Result<Field, String> {
    if key.trim().is_empty() {
        return Err("a field's key is blank".to_owned());
    }
    let spec: Spec =
        serde_json::from_value(value.clone()).map_err(|err| format!("fields.{key}: {err}"))?;
    let name = spec
        .name
        .map(|name| name.trim().to_owned())
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| key.to_owned());
    let mut body = Map::new();
    body.insert("type".into(), json!(spec.kind));
    body.insert("name".into(), Value::from(name));
    body.insert("optional".into(), Value::from(spec.optional));
    let money = spec.kind == Kind::Money;
    match spec.currency_code {
        Some(code) if money && code.len() == 3 && code.bytes().all(|b| b.is_ascii_alphabetic()) => {
            body.insert(
                "currency_code".into(),
                Value::from(code.to_ascii_uppercase()),
            );
        }
        Some(_) if !money => {
            return Err(format!(
                "fields.{key}: currencyCode goes with money fields only"
            ));
        }
        None if !money => {}
        _ => {
            return Err(format!(
                "fields.{key}: a money field needs currencyCode, an ISO 4217 code such as USD"
            ));
        }
    }
    let duration = spec.kind == Kind::Duration;
    match spec.time_unit {
        Some(unit) if duration && TIME_UNITS.contains(&unit.as_str()) => {
            body.insert("time_unit".into(), Value::from(unit));
        }
        Some(_) if !duration => {
            return Err(format!(
                "fields.{key}: timeUnit goes with duration fields only"
            ));
        }
        None if !duration => {}
        _ => {
            return Err(format!(
                "fields.{key}: a duration field needs timeUnit: milliseconds, seconds, minutes \
                 or hours"
            ));
        }
    }
    Ok(Field {
        key: key.to_owned(),
        kind: spec.kind,
        optional: spec.optional,
        body,
    })
}

/// Refuses with `problems` joined, the first [`MAX_PROBLEMS`] of them.
fn refuse(problems: &[String]) -> Result<(), Failure> {
    if problems.is_empty() {
        return Ok(());
    }
    let mut text = problems
        .iter()
        .take(MAX_PROBLEMS)
        .cloned()
        .collect::<Vec<_>>()
        .join("; ");
    if problems.len() > MAX_PROBLEMS {
        let _ = write!(text, "; and {} more", problems.len() - MAX_PROBLEMS);
    }
    Err(invalid(text))
}

impl Schema {
    /// The definition as `PUT /datasets/{id}` takes it.
    pub(crate) fn body(&self) -> Value {
        let fields: Map<String, Value> = self
            .fields
            .iter()
            .map(|field| (field.key.clone(), Value::Object(field.body.clone())))
            .collect();
        let mut body = Map::new();
        body.insert("fields".into(), Value::Object(fields));
        if !self.unique_by.is_empty() {
            body.insert("unique_by".into(), json!(self.unique_by));
        }
        Value::Object(body)
    }

    /// Checks that `delete_by` names a date or datetime field.
    ///
    /// # Errors
    ///
    /// [`Failure::Connector`] when it names another field or none.
    pub(crate) fn check_delete_by(&self, delete_by: &str) -> Result<(), Failure> {
        match self.fields.iter().find(|field| field.key == delete_by) {
            Some(field) if matches!(field.kind, Kind::Date | Kind::Datetime) => Ok(()),
            _ => Err(invalid(format!(
                "deleteBy {delete_by:?} must name a date or datetime field"
            ))),
        }
    }

    /// Checks every row against the fields: no other keys, a value of the
    /// field's type in each, null or missing only in optional fields.
    ///
    /// # Errors
    ///
    /// [`Failure::Connector`] listing the problems, by row number (from 0).
    pub(crate) fn check_rows(&self, rows: &[Map<String, Value>]) -> Result<(), Failure> {
        let mut problems = Vec::new();
        for (at, row) in rows.iter().enumerate() {
            for key in row.keys() {
                if !self.fields.iter().any(|field| field.key == *key) {
                    problems.push(format!("rows[{at}] has {key:?}, which is not a field"));
                }
            }
            for field in &self.fields {
                if let Some(problem) = field.problem(row.get(&field.key)) {
                    problems.push(format!("rows[{at}].{}: {problem}", field.key));
                }
            }
        }
        refuse(&problems)
    }
}

/// A dataset as Geckoboard answers it (`{id, fields, unique_by}`), with
/// camelCase names (`currencyCode`, `timeUnit`, `uniqueBy`).
pub(crate) fn describe(answer: &Value, id: &str) -> Map<String, Value> {
    let fields: Map<String, Value> = answer["fields"]
        .as_object()
        .into_iter()
        .flatten()
        .map(|(key, field)| {
            let field: Map<String, Value> = field
                .as_object()
                .into_iter()
                .flatten()
                .map(|(name, value)| (camel(name), value.clone()))
                .collect();
            (key.clone(), Value::Object(field))
        })
        .collect();
    let unique_by = answer["unique_by"]
        .as_array()
        .map_or(&[][..], Vec::as_slice);
    let mut out = Map::new();
    out.insert(
        "dataset".into(),
        Value::from(answer["id"].as_str().unwrap_or(id)),
    );
    out.insert("fields".into(), Value::Object(fields));
    out.insert("uniqueBy".into(), json!(unique_by));
    out
}

/// `name` in camelCase (`currency_code` as `currencyCode`).
fn camel(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    let mut upper = false;
    for ch in name.chars() {
        if ch == '_' {
            upper = true;
        } else if upper {
            out.push(ch.to_ascii_uppercase());
            upper = false;
        } else {
            out.push(ch);
        }
    }
    out
}
