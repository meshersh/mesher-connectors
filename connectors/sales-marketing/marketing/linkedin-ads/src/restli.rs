// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! Rest.li 2.0 query values: `List(a,b)` and `(key:value,…)` keep their
//! structure as it is, while every value inside (URNs, names, enums) is
//! percent-encoded, so its `:`, `(`, `)` and `,` cannot break it.

use mesher_connectors_kit::encode;

/// `List(a,b,…)` of `values`, each encoded.
pub(crate) fn list(values: &[String]) -> String {
    let items: Vec<String> = values.iter().map(|value| encode(value)).collect();
    format!("List({})", items.join(","))
}

/// A search finder's criteria, `(field:(values:List(…)),…,test:true)`:
/// the fields that have values, then `test` when given; `None` when there
/// is nothing to search by.
pub(crate) fn search(fields: &[(&str, Vec<String>)], test: Option<bool>) -> Option<String> {
    let mut parts: Vec<String> = fields
        .iter()
        .filter(|(_, values)| !values.is_empty())
        .map(|(field, values)| format!("{field}:(values:{})", list(values)))
        .collect();
    if let Some(test) = test {
        parts.push(format!("test:{test}"));
    }
    (!parts.is_empty()).then(|| format!("({})", parts.join(",")))
}

/// A date as Rest.li's `(year:2027,month:1,day:5)`.
pub(crate) fn date((year, month, day): (i64, i64, i64)) -> String {
    format!("(year:{year},month:{month},day:{day})")
}
