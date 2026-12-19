// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! Requests and answers every tool shares: sending, reading every page of
//! a list, copying fields out of an answer, and finding the account a
//! call names among the user's.
//!
//! The API refuses with a `google.rpc.Status`
//! (`{"error": {"code", "message", "status"}}`): tool errors quote its
//! message, as the kit does.

use mesher_connectors_kit::{Failure, Transport, fetch as kit_fetch, with_query};
use mesher_sdk::http::Request;
use serde_json::{Map, Value};

use crate::tools::invalid;
use crate::{Api, PROVIDER, get};

/// The most choices an error lists when a name matches several.
const MAX_CHOICES: usize = 20;

/// Sends `request` and reads its JSON answer; a refusal stops the tool
/// with a tool error.
pub fn fetch(transport: &mut impl Transport, request: Request) -> Result<Value, Failure> {
    kit_fetch(transport, PROVIDER, request)
}

/// Every item under `key` of the list at `url`, page after page.
pub fn collect(
    transport: &mut impl Transport,
    url: &str,
    key: &str,
) -> Result<Vec<Value>, Failure> {
    let mut items = Vec::new();
    let mut token: Option<String> = None;
    loop {
        let answer = fetch(transport, get(with_query(url, [("pageToken", token)])))?;
        items.extend(array(&answer, key).iter().cloned());
        token = answer
            .get("nextPageToken")
            .and_then(Value::as_str)
            .filter(|next| !next.is_empty())
            .map(str::to_owned);
        if token.is_none() {
            return Ok(items);
        }
    }
}

/// The array under `key`, or none.
pub fn array<'a>(value: &'a Value, key: &str) -> &'a [Value] {
    value
        .get(key)
        .and_then(Value::as_array)
        .map_or_default(Vec::as_slice)
}

/// The string at `pointer`, or empty.
pub fn text<'a>(value: &'a Value, pointer: &str) -> &'a str {
    value
        .pointer(pointer)
        .and_then(Value::as_str)
        .unwrap_or_default()
}

/// An object of the fields of `value` at each `(name, pointer)` that it
/// has.
pub fn pick(value: &Value, fields: &[(&str, &str)]) -> Map<String, Value> {
    let mut out = Map::new();
    for (name, pointer) in fields {
        if let Some(found) = value.pointer(pointer) {
            out.insert((*name).to_owned(), found.clone());
        }
    }
    out
}

/// A number the API sends as text (an int64, or a report cell), as a
/// number; text that is not one stays text.
pub fn number(value: &Value) -> Value {
    let Value::String(digits) = value else {
        return value.clone();
    };
    if let Ok(whole) = digits.parse::<i64>() {
        return Value::from(whole);
    }
    digits
        .parse::<f64>()
        .ok()
        .and_then(serde_json::Number::from_f64)
        .map_or_else(|| value.clone(), Value::Number)
}

/// A `google.type.Date` (`{year, month, day}`) as `YYYY-MM-DD`, when it is
/// a whole date.
pub fn date(value: &Value) -> Option<String> {
    let part = |key: &str| value.get(key).and_then(Value::as_i64).unwrap_or_default();
    let (year, month, day) = (part("year"), part("month"), part("day"));
    (year > 0 && month > 0 && day > 0).then(|| format!("{year:04}-{month:02}-{day:02}"))
}

/// Copies the date at `pointer` of `value` into `out` as `name`, written
/// `YYYY-MM-DD`.
pub fn put_date(out: &mut Map<String, Value>, name: &str, value: &Value, pointer: &str) {
    if let Some(found) = value.pointer(pointer).and_then(date) {
        out.insert(name.into(), Value::String(found));
    }
}

/// The publisher ID `name` writes (`pub-123`, `accounts/pub-123` or the
/// ad client `ca-pub-123`), lower-cased.
pub fn publisher_id(name: &str) -> Option<String> {
    let lower = name.trim().to_lowercase();
    let rest = lower.strip_prefix("accounts/").unwrap_or(&lower);
    let rest = rest.strip_prefix("ca-").unwrap_or(rest);
    let digits = rest.strip_prefix("pub-")?;
    (!digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit())).then(|| rest.to_owned())
}

/// The account a call names (a publisher ID, or a display name), else the
/// `account` input, else the user's only account: its resource name,
/// `accounts/pub-…`.
pub fn account(
    api: &Api,
    transport: &mut impl Transport,
    given: Option<&str>,
) -> Result<String, Failure> {
    let given = given
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .or(api.account.as_deref());
    if let Some(id) = given.and_then(publisher_id) {
        return Ok(format!("accounts/{id}"));
    }
    let accounts = collect(transport, &api.url("accounts"), "accounts")?;
    let found = match given {
        Some(name) => matching(&accounts, name, "/displayName"),
        None => accounts.iter().collect(),
    };
    match found.as_slice() {
        [one] => Ok(text(one, "/name").to_owned()),
        [] if accounts.is_empty() => Err(invalid(
            "this Google account has no AdSense account: sign in with the Google account that owns one",
        )),
        [] => Err(invalid(format!(
            "no AdSense account matches {:?}: you have {}",
            given.unwrap_or_default(),
            choices(&accounts.iter().collect::<Vec<_>>(), "/displayName")
        ))),
        several => Err(invalid(format!(
            "pass account (a publisher ID): {} accounts match: {}",
            several.len(),
            choices(several, "/displayName")
        ))),
    }
}

/// The items whose `name`, last name segment or the field at `label` is
/// `wanted` (case ignored), else those whose label contains it.
pub fn matching<'a>(items: &'a [Value], wanted: &str, label: &str) -> Vec<&'a Value> {
    let wanted = wanted.trim().to_lowercase();
    let exact: Vec<&Value> = items
        .iter()
        .filter(|item| {
            let name = text(item, "/name").to_lowercase();
            let last = name.rsplit('/').next().unwrap_or_default().to_owned();
            name == wanted || last == wanted || text(item, label).to_lowercase() == wanted
        })
        .collect();
    if !exact.is_empty() {
        return exact;
    }
    items
        .iter()
        .filter(|item| text(item, label).to_lowercase().contains(&wanted))
        .collect()
}

/// Items to pick from, for an error: each name and its label.
pub fn choices(items: &[&Value], label: &str) -> String {
    let mut listed: Vec<String> = items
        .iter()
        .take(MAX_CHOICES)
        .map(|item| format!("{} ({})", text(item, "/name"), text(item, label)))
        .collect();
    if items.len() > MAX_CHOICES {
        listed.push(format!("and {} more", items.len() - MAX_CHOICES));
    }
    listed.join(", ")
}

/// Every ad client of `account`.
pub fn ad_clients(
    api: &Api,
    transport: &mut impl Transport,
    account: &str,
) -> Result<Vec<Value>, Failure> {
    collect(
        transport,
        &api.url(&format!("{account}/adclients")),
        "adClients",
    )
}

/// The ad clients a call works on: the one `given` names (its ID such as
/// `ca-pub-123`, or its resource name), else those `keep` keeps.
pub fn pick_clients<'a>(
    clients: &'a [Value],
    given: Option<&str>,
    keep: fn(&Value) -> bool,
) -> Result<Vec<&'a Value>, Failure> {
    let Some(wanted) = given.map(str::trim).filter(|text| !text.is_empty()) else {
        return Ok(clients.iter().filter(|client| keep(client)).collect());
    };
    let found = matching(clients, wanted, "/reportingDimensionId");
    if found.is_empty() {
        return Err(invalid(format!(
            "no ad client matches {wanted:?}: the account has {}",
            choices(&clients.iter().collect::<Vec<_>>(), "/productCode")
        )));
    }
    Ok(found)
}

/// Whether `client` is an `AdSense` for Content client, the only kind with
/// ad units.
pub fn is_content(client: &Value) -> bool {
    text(client, "/productCode") == "AFC"
}

/// Whether `name` is a resource name the API could serve: segments of
/// letters, digits, `-`, `_` and `.` (not dots alone) joined by `/`.
pub fn is_resource_name(name: &str) -> bool {
    !name.is_empty()
        && name.split('/').all(|segment| {
            segment.bytes().any(|b| b != b'.')
                && segment
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
        })
}
