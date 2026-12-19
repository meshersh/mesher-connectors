// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! Reading Matomo's JSON, whose numbers and flags come as numbers or as
//! strings depending on the version and the database driver.

use serde_json::{Map, Value};

/// `value` as text: a string as is, a number written out, else empty.
pub(crate) fn text(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Number(number) => number.to_string(),
        Value::Bool(flag) => flag.to_string(),
        _ => String::new(),
    }
}

/// `value` as a whole number, from a number or a string of one.
pub(crate) fn int(value: &Value) -> Option<i64> {
    match value {
        Value::Number(number) => number.as_i64(),
        Value::String(text) => text.trim().parse().ok(),
        _ => None,
    }
}

/// `value` as a number, from a number or a string of one (a trailing `%`
/// read as a fraction: `"66%"` is 0.66).
pub(crate) fn float(value: &Value) -> Option<f64> {
    match value {
        Value::Number(number) => number.as_f64(),
        Value::String(text) => {
            let text = text.trim();
            match text.strip_suffix('%') {
                Some(percent) => percent.trim().parse::<f64>().ok().map(|n| n / 100.0),
                None => text.parse().ok(),
            }
        }
        _ => None,
    }
}

/// `value` as a flag: `true`, `1` or `"1"`.
pub(crate) fn flag(value: &Value) -> bool {
    match value {
        Value::Bool(flag) => *flag,
        other => int(other).is_some_and(|n| n != 0),
    }
}

/// The items of a list, or the values of an object (Matomo answers some
/// lists keyed by id); nothing for anything else.
pub(crate) fn list(value: &Value) -> Vec<Value> {
    match value {
        Value::Array(items) => items.clone(),
        Value::Object(map) => map.values().cloned().collect(),
        _ => Vec::new(),
    }
}

/// A comma-separated setting as a list, blanks left out.
pub(crate) fn comma_list(value: &Value) -> Vec<String> {
    match value {
        Value::Array(items) => items.iter().map(text).filter(|s| !s.is_empty()).collect(),
        other => text(other)
            .split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .collect(),
    }
}

/// An object of `fields` read from `source`: `(from, to, kind)`, each read
/// as `kind` and left out when missing (or, as text, blank or a flag).
pub(crate) fn pick(source: &Value, fields: &[(&str, &str, Kind)]) -> Value {
    Value::Object(pick_map(source, fields))
}

/// [`pick`] as a map, to merge with others.
pub(crate) fn pick_map(source: &Value, fields: &[(&str, &str, Kind)]) -> Map<String, Value> {
    let mut out = Map::new();
    for (from, to, kind) in fields {
        let Some(found) = source.get(*from).filter(|found| !found.is_null()) else {
            continue;
        };
        let read = match kind {
            Kind::Text => match found {
                Value::String(_) | Value::Number(_) => Some(text(found))
                    .filter(|t| !t.is_empty())
                    .map_or(Value::Null, Value::String),
                _ => Value::Null,
            },
            Kind::Int => int(found).map_or(Value::Null, Value::from),
            Kind::Float => float(found).map_or(Value::Null, Value::from),
            Kind::Flag => Value::Bool(flag(found)),
            Kind::Raw => found.clone(),
        };
        if !read.is_null() {
            out.insert((*to).to_owned(), read);
        }
    }
    out
}

/// How [`pick`] reads a field.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    Text,
    Int,
    Float,
    Flag,
    Raw,
}
