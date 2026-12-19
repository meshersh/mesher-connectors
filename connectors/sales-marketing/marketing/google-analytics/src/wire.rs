// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! Requests and answers every tool shares: sending, following pages of a
//! list, copying fields out of an answer, and finding the account or
//! property a call names among the account summaries.
//!
//! Both APIs refuse with a `google.rpc.Status`
//! (`{"error": {"code", "message", "status"}}`): tool errors quote its
//! message, as the kit does.

use mesher_connectors_kit::{Failure, Transport, fetch as kit_fetch, with_query};
use mesher_sdk::ToolResponse;
use mesher_sdk::http::Request;
use serde_json::{Map, Value};

use crate::tools::invalid;
use crate::{Api, PROVIDER, get};

/// The most items a list page holds (the Admin API's maximum).
const PAGE_SIZE: &str = "200";

/// The most pages a list follows.
pub const MAX_PAGES: usize = 25;

/// The most choices an error lists when a name matches several.
const MAX_CHOICES: usize = 20;

/// Sends `request` and reads its JSON answer; a refusal stops the tool
/// with a tool error.
pub fn fetch(transport: &mut impl Transport, request: Request) -> Result<Value, Failure> {
    kit_fetch(transport, PROVIDER, request)
}

/// Sends `request`: its JSON answer, or what a refusal says, for a tool
/// that reports each change on its own.
pub fn attempt(
    transport: &mut impl Transport,
    request: Request,
) -> Result<Result<Value, String>, Failure> {
    match fetch(transport, request) {
        Ok(value) => Ok(Ok(value)),
        Err(Failure::Api(refusal)) => Ok(Err(text_of(&refusal))),
        Err(other) => Err(other),
    }
}

/// The text of a tool error.
pub fn text_of(response: &ToolResponse) -> String {
    let blocks: Value = serde_json::from_str(&response.content).unwrap_or_default();
    blocks
        .pointer("/0/text")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned()
}

/// Every item under `key` of the list at `url`, following pages.
pub fn all(transport: &mut impl Transport, url: &str, key: &str) -> Result<Vec<Value>, Failure> {
    let mut items = Vec::new();
    let mut token: Option<String> = None;
    for _ in 0..MAX_PAGES {
        let page_url = with_query(
            url,
            [
                ("pageSize", Some(PAGE_SIZE.to_owned())),
                ("pageToken", token.take()),
            ],
        );
        let page = fetch(transport, get(page_url))?;
        items.extend(array(&page, key).iter().cloned());
        match page.get("nextPageToken").and_then(Value::as_str) {
            Some(next) if !next.is_empty() => token = Some(next.to_owned()),
            _ => return Ok(items),
        }
    }
    Ok(items)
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

/// The last segment of a resource name: `2` in `properties/1/dataStreams/2`.
pub fn last(name: &str) -> String {
    name.rsplit('/').next().unwrap_or_default().to_owned()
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

/// A property the user reaches, from the account summaries.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reached {
    pub property_id: String,
    pub display_name: String,
    pub account_id: String,
    pub account_name: String,
}

impl Reached {
    fn choice(&self) -> String {
        format!(
            "{} ({}, account {})",
            self.property_id, self.display_name, self.account_name
        )
    }
}

/// Every account summary the user reaches.
pub fn summaries(api: &Api, transport: &mut impl Transport) -> Result<Vec<Value>, Failure> {
    all(
        transport,
        &api.admin("accountSummaries"),
        "accountSummaries",
    )
}

/// Every property in `summaries`.
pub fn reached(summaries: &[Value]) -> Vec<Reached> {
    summaries
        .iter()
        .flat_map(|account| {
            array(account, "propertySummaries")
                .iter()
                .map(|property| Reached {
                    property_id: last(text(property, "/property")),
                    display_name: text(property, "/displayName").to_owned(),
                    account_id: last(text(account, "/account")),
                    account_name: text(account, "/displayName").to_owned(),
                })
        })
        .collect()
}

/// The id in `raw` when it is one: digits, or `<prefix><digits>`.
pub fn id_in(raw: &str, prefix: &str) -> Option<String> {
    let trimmed = raw.trim();
    let bare = trimmed.strip_prefix(prefix).unwrap_or(trimmed);
    (!bare.is_empty() && bare.bytes().all(|b| b.is_ascii_digit())).then(|| bare.to_owned())
}

/// The id of the property a call names (an id, `properties/<id>` or a
/// display name), else of the `property` input, else of the user's only
/// property.
pub fn property_id(
    api: &Api,
    transport: &mut impl Transport,
    given: Option<&str>,
) -> Result<String, Failure> {
    let given = given
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .or(api.property.as_deref());
    if let Some(id) = given.and_then(|text| id_in(text, "properties/")) {
        return Ok(id);
    }
    let properties = reached(&summaries(api, transport)?);
    let found = match given {
        Some(name) => by_name(&properties, name, |p| p.display_name.as_str()),
        None => properties.iter().collect(),
    };
    match found.as_slice() {
        [one] => Ok(one.property_id.clone()),
        [] if properties.is_empty() => Err(invalid(
            "this Google account reaches no Google Analytics 4 property",
        )),
        [] => Err(invalid(format!(
            "no property is named {:?}: you reach {}",
            given.unwrap_or_default(),
            choices(&properties.iter().collect::<Vec<_>>())
        ))),
        several => Err(invalid(format!(
            "pass property, an id or a name: {} match: {}",
            several.len(),
            choices(several)
        ))),
    }
}

/// The id of the account a call names (an id, `accounts/<id>` or a
/// display name), else of the user's only account.
pub fn account_id(
    api: &Api,
    transport: &mut impl Transport,
    given: Option<&str>,
) -> Result<String, Failure> {
    if let Some(id) = given.and_then(|text| id_in(text, "accounts/")) {
        return Ok(id);
    }
    let accounts: Vec<Reached> = summaries(api, transport)?
        .iter()
        .map(|account| Reached {
            property_id: String::new(),
            display_name: String::new(),
            account_id: last(text(account, "/account")),
            account_name: text(account, "/displayName").to_owned(),
        })
        .collect();
    let found = match given {
        Some(name) => by_name(&accounts, name, |a| a.account_name.as_str()),
        None => accounts.iter().collect(),
    };
    match found.as_slice() {
        [one] => Ok(one.account_id.clone()),
        [] if accounts.is_empty() => Err(invalid(
            "this Google account reaches no Google Analytics account",
        )),
        several => {
            let pool: Vec<&Reached> = if several.is_empty() {
                accounts.iter().collect()
            } else {
                several.to_vec()
            };
            let listed: Vec<String> = pool
                .iter()
                .take(MAX_CHOICES)
                .map(|a| format!("{} ({})", a.account_id, a.account_name))
                .collect();
            Err(invalid(format!(
                "pass account, an id or a name: you reach {}",
                listed.join(", ")
            )))
        }
    }
}

/// The items named `name`, ignoring case; else those whose name contains
/// it.
fn by_name<'a>(
    items: &'a [Reached],
    name: &str,
    name_of: fn(&Reached) -> &str,
) -> Vec<&'a Reached> {
    let wanted = name.to_lowercase();
    let exact: Vec<&Reached> = items
        .iter()
        .filter(|item| name_of(item).to_lowercase() == wanted)
        .collect();
    if !exact.is_empty() {
        return exact;
    }
    items
        .iter()
        .filter(|item| name_of(item).to_lowercase().contains(&wanted))
        .collect()
}

/// Properties to pick from, for an error.
fn choices(properties: &[&Reached]) -> String {
    let mut listed: Vec<String> = properties
        .iter()
        .take(MAX_CHOICES)
        .map(|p| p.choice())
        .collect();
    if properties.len() > MAX_CHOICES {
        listed.push(format!("and {} more", properties.len() - MAX_CHOICES));
    }
    listed.join(", ")
}
