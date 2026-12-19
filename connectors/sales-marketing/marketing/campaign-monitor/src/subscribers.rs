// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! Subscribers: found (one in a list with its history, one across a
//! client's lists, or a page of a list or segment by state), added or
//! updated with their custom fields and consent, unsubscribed or deleted.

use mesher_connectors_kit::{Failure, Transport, encode, structured, with_query};
use mesher_sdk::ToolResponse;
use mesher_sdk::http::Method;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::Api;
use crate::cm::{
    answer, client_id, code, date, decode, email, fetch, invalid, paged, paging, refusal, required,
    set, tool_error,
};

/// The states a list's subscribers are listed by.
const STATES: [&str; 5] = [
    "active",
    "unconfirmed",
    "unsubscribed",
    "bounced",
    "deleted",
];

/// The fields a listing is ordered by.
const ORDERS: [&str; 3] = ["email", "name", "date"];

/// Campaign Monitor's code for an address that is not in the list.
const NOT_IN_LIST: i64 = 203;

/// The longest custom field value Campaign Monitor keeps.
const MAX_FIELD_VALUE: usize = 250;

/// The input of `findSubscribers`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct FindSubscribers {
    list_id: Option<String>,
    segment_id: Option<String>,
    client_id: Option<String>,
    email: Option<String>,
    #[serde(default)]
    history: bool,
    state: Option<String>,
    since: Option<String>,
    order_by: Option<String>,
    #[serde(default)]
    descending: bool,
    page: Option<u32>,
    page_size: Option<u32>,
}

impl FindSubscribers {
    /// Whether any paging option is given.
    fn pages(&self) -> bool {
        self.state.is_some()
            || self.since.is_some()
            || self.order_by.is_some()
            || self.descending
            || self.page.is_some()
            || self.page_size.is_some()
    }
}

/// `findSubscribers`: one subscriber of a list by email (with its history),
/// the lists of a client an email is on, or a page of a list's or a
/// segment's subscribers.
pub fn find_subscribers(
    api: &Api,
    transport: &mut impl Transport,
    input: &FindSubscribers,
) -> Result<ToolResponse, Failure> {
    let list = set(input.list_id.as_ref());
    let segment = set(input.segment_id.as_ref());
    let address = set(input.email.as_ref())
        .map(|text| email(text, "email"))
        .transpose()?;
    if list.is_some() && segment.is_some() {
        return Err(invalid("give listId or segmentId, not both"));
    }
    if input.history && (address.is_none() || list.is_none()) {
        return Err(invalid("history needs an email and its listId"));
    }
    if input.client_id.is_some() && (address.is_none() || list.is_some()) {
        return Err(invalid(
            "clientId is only for finding an email across a client's lists (no listId)",
        ));
    }
    if let Some(address) = address {
        if segment.is_some() {
            return Err(invalid(
                "an email is looked up in a list (listId) or across a client's lists, not in \
                 a segment",
            ));
        }
        if input.pages() {
            return Err(invalid(
                "state, since, orderBy, descending, page and pageSize page through a list: \
                 leave them out with an email",
            ));
        }
        return match list {
            Some(list) => in_list(api, transport, list, address, input.history),
            None => everywhere(api, transport, input.client_id.as_ref(), address),
        };
    }
    let path = match (list, segment) {
        (Some(list), _) => {
            let state = input
                .state
                .as_deref()
                .unwrap_or("active")
                .trim()
                .to_ascii_lowercase();
            if !STATES.contains(&state.as_str()) {
                return Err(invalid(format!(
                    "state must be one of {}, not {state:?}",
                    STATES.join(", ")
                )));
            }
            format!("/lists/{}/{state}.json", encode(list))
        }
        (None, Some(segment)) => {
            if input
                .state
                .as_deref()
                .is_some_and(|state| !state.trim().eq_ignore_ascii_case("active"))
            {
                return Err(invalid("a segment lists only its active subscribers"));
            }
            format!("/segments/{}/active.json", encode(segment))
        }
        (None, None) => return Err(invalid("give listId, segmentId or email")),
    };
    let order = input
        .order_by
        .as_deref()
        .unwrap_or("date")
        .trim()
        .to_ascii_lowercase();
    if !ORDERS.contains(&order.as_str()) {
        return Err(invalid(format!(
            "orderBy must be one of {}, not {order:?}",
            ORDERS.join(", ")
        )));
    }
    let since = set(input.since.as_ref())
        .map(|since| date(since, "since"))
        .transpose()?;
    let (page, size) = paging(input.page, input.page_size)?;
    let url = with_query(
        &path,
        [
            ("date", since.map(str::to_owned)),
            ("page", Some(page.to_string())),
            ("pagesize", Some(size.to_string())),
            ("orderfield", Some(order)),
            (
                "orderdirection",
                Some(if input.descending { "desc" } else { "asc" }.to_owned()),
            ),
            ("includetrackingpreference", Some("true".to_owned())),
        ],
    );
    let (results, info) = paged(fetch(transport, api.get(&url))?)?;
    let mut out = Map::new();
    out.insert("subscribers".into(), Value::Array(results));
    out.extend(info);
    structured(&out)
}

/// One subscriber of `list` by email, with its history when asked.
fn in_list(
    api: &Api,
    transport: &mut impl Transport,
    list: &str,
    address: &str,
    history: bool,
) -> Result<ToolResponse, Failure> {
    let path = format!("/subscribers/{}.json", encode(list));
    let url = with_query(
        &path,
        [
            ("email", Some(address.to_owned())),
            ("includetrackingpreference", Some("true".to_owned())),
        ],
    );
    let response = transport.send(api.get(&url))?;
    if response.status == 400 && code(&response) == Some(NOT_IN_LIST) {
        return structured(&json!({ "found": false, "subscribers": [], "listId": list }));
    }
    if !(200..300).contains(&response.status) {
        return Err(tool_error(refusal(&response)));
    }
    let subscriber: Value = decode(&response.body)?;
    let mut out = json!({ "found": true, "subscribers": [subscriber], "listId": list });
    if history {
        let path = format!("/subscribers/{}/history.json", encode(list));
        let url = with_query(&path, [("email", Some(address.to_owned()))]);
        let history: Value = fetch(transport, api.get(&url))?;
        out["history"] = history;
    }
    structured(&out)
}

/// The lists of a client that an email is on, with its state in each.
fn everywhere(
    api: &Api,
    transport: &mut impl Transport,
    client: Option<&String>,
    address: &str,
) -> Result<ToolResponse, Failure> {
    let client = client_id(api, transport, client)?;
    let path = format!("/clients/{}/listsforemail.json", encode(&client));
    let url = with_query(&path, [("email", Some(address.to_owned()))]);
    let lists: Vec<Value> = fetch(transport, api.get(&url))?;
    structured(&json!({
        "found": !lists.is_empty(),
        "subscribers": [],
        "clientId": client,
        "lists": lists,
    }))
}

/// A consent answer, as Campaign Monitor takes it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
pub enum Consent {
    /// Consent given.
    Yes,
    /// Consent refused.
    No,
    /// Leave it as it is (a new address counts as consenting).
    Unchanged,
}

/// The input of `saveSubscriber`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct SaveSubscriber {
    list_id: String,
    email: String,
    new_email: Option<String>,
    name: Option<String>,
    mobile_number: Option<String>,
    custom_fields: Option<Map<String, Value>>,
    #[serde(default)]
    resubscribe: bool,
    #[serde(default)]
    restart_autoresponders: bool,
    consent_to_track: Consent,
    consent_to_send_sms: Option<Consent>,
}

/// `saveSubscriber`: adds a subscriber to a list or updates the one there
/// (its email too, with `newEmail`).
pub fn save_subscriber(
    api: &Api,
    transport: &mut impl Transport,
    input: &SaveSubscriber,
) -> Result<ToolResponse, Failure> {
    let list = required(&input.list_id, "listId")?;
    let address = email(&input.email, "email")?;
    let new = set(input.new_email.as_ref())
        .map(|text| email(text, "newEmail"))
        .transpose()?;
    let fields = input
        .custom_fields
        .as_ref()
        .map(custom_fields)
        .transpose()?;
    let mut body = Map::new();
    body.insert("EmailAddress".into(), json!(new.unwrap_or(address)));
    if let Some(name) = &input.name {
        body.insert("Name".into(), json!(name.trim()));
    }
    if let Some(mobile) = &input.mobile_number {
        body.insert("MobileNumber".into(), json!(mobile.trim()));
    }
    if let Some(fields) = fields {
        body.insert("CustomFields".into(), Value::Array(fields));
    }
    body.insert("Resubscribe".into(), json!(input.resubscribe));
    body.insert(
        "RestartSubscriptionBasedAutoresponders".into(),
        json!(input.restart_autoresponders),
    );
    body.insert("ConsentToTrack".into(), json!(input.consent_to_track));
    if let Some(sms) = input.consent_to_send_sms {
        body.insert("ConsentToSendSms".into(), json!(sms));
    }
    let path = format!("/subscribers/{}.json", encode(list));
    let request = match new {
        Some(_) => {
            let url = with_query(&path, [("email", Some(address.to_owned()))]);
            api.send(Method::Put, &url, &body)
        }
        None => api.send(Method::Post, &path, &body),
    };
    answer(transport, request)?;
    structured(&json!({
        "listId": list,
        "email": new.unwrap_or(address),
        "previousEmail": new.map(|_| address),
    }))
}

/// Custom fields given as `{key: value}` in Campaign Monitor's
/// `[{Key, Value, Clear?}]`: a list is a multi-select's options, and
/// `null` or `[]` clears the field.
fn custom_fields(given: &Map<String, Value>) -> Result<Vec<Value>, Failure> {
    let mut out = Vec::new();
    for (key, value) in given {
        let key = key
            .trim()
            .trim_start_matches('[')
            .trim_end_matches(']')
            .trim();
        if key.is_empty() {
            return Err(invalid("customFields keys must not be empty"));
        }
        let values = match value {
            Value::Null => Vec::new(),
            Value::Array(items) => items.iter().collect(),
            one => vec![one],
        };
        if values.is_empty() {
            out.push(json!({ "Key": key, "Value": "", "Clear": true }));
        }
        for value in values {
            let text = match value {
                Value::String(text) => text.clone(),
                Value::Number(number) => number.to_string(),
                Value::Bool(flag) => flag.to_string(),
                _ => {
                    return Err(invalid(format!(
                        "customFields.{key} takes text, a number, a list of them or null"
                    )));
                }
            };
            if text.chars().count() > MAX_FIELD_VALUE {
                return Err(invalid(format!(
                    "customFields.{key} is longer than {MAX_FIELD_VALUE} characters"
                )));
            }
            out.push(json!({ "Key": key, "Value": text }));
        }
    }
    Ok(out)
}

/// The input of `removeSubscriber`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct RemoveSubscriber {
    list_id: String,
    email: String,
    #[serde(default)]
    delete: bool,
}

/// `removeSubscriber`: unsubscribes a subscriber from a list, or deletes
/// it from the list.
pub fn remove_subscriber(
    api: &Api,
    transport: &mut impl Transport,
    input: &RemoveSubscriber,
) -> Result<ToolResponse, Failure> {
    let list = encode(required(&input.list_id, "listId")?);
    let address = email(&input.email, "email")?;
    let (request, state) = if input.delete {
        let url = with_query(
            &format!("/subscribers/{list}.json"),
            [("email", Some(address.to_owned()))],
        );
        (api.delete(&url), "Deleted")
    } else {
        let path = format!("/subscribers/{list}/unsubscribe.json");
        let body = json!({ "EmailAddress": address });
        (api.send(Method::Post, &path, &body), "Unsubscribed")
    };
    answer(transport, request)?;
    structured(&json!({
        "listId": input.list_id.trim(),
        "email": address,
        "state": state,
    }))
}
