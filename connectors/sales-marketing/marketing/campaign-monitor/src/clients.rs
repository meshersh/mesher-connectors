// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! Clients with their lists, segments and templates; a list with its
//! stats, custom fields and segments; lists and segments created.

use mesher_connectors_kit::{Failure, Transport, encode, structured};
use mesher_sdk::ToolResponse;
use mesher_sdk::http::Method;
use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::Api;
use crate::cm::{after, client_id, clients, fetch, invalid, named, required, set, str_of};

/// The input of `getClient`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct GetClient {
    client_id: Option<String>,
}

/// `getClient`: the account's clients, and the one named (or the only one)
/// with its details, lists (each with its segments) and templates.
pub fn get_client(
    api: &Api,
    transport: &mut impl Transport,
    input: &GetClient,
) -> Result<ToolResponse, Failure> {
    let (listed, id) = if let Some(id) = set(input.client_id.as_ref()) {
        (Value::Null, id.to_owned())
    } else {
        let all = clients(api, transport)?;
        if let [only] = all.as_slice() {
            let id = str_of(only, "ClientID").to_owned();
            (Value::Array(all), id)
        } else {
            let note = if all.is_empty() {
                "the account has no clients".to_owned()
            } else {
                format!(
                    "an agency account with {} clients: call again with one's clientId ({})",
                    all.len(),
                    named(&all)
                )
            };
            return structured(&json!({ "clients": all, "client": null, "note": note }));
        }
    };
    let base = format!("/clients/{}", encode(&id));
    let details: Value = fetch(transport, api.get(&format!("{base}.json")))?;
    let lists: Vec<Value> = fetch(transport, api.get(&format!("{base}/lists.json")))?;
    let segments: Vec<Value> = fetch(transport, api.get(&format!("{base}/segments.json")))?;
    let templates: Vec<Value> = fetch(transport, api.get(&format!("{base}/templates.json")))?;
    let lists: Vec<Value> = lists
        .into_iter()
        .map(|mut list| {
            let list_id = str_of(&list, "ListID");
            let own: Vec<Value> = segments
                .iter()
                .filter(|segment| str_of(segment, "ListID") == list_id)
                .map(|segment| {
                    json!({
                        "SegmentID": segment.get("SegmentID"),
                        "Title": segment.get("Title"),
                    })
                })
                .collect();
            list["Segments"] = Value::Array(own);
            list
        })
        .collect();
    // The client's own API key stays out of the answer.
    let mut client = details
        .get("BasicDetails")
        .cloned()
        .unwrap_or_else(|| json!({ "ClientID": id }));
    client["Lists"] = Value::Array(lists);
    client["Templates"] = Value::Array(templates);
    structured(&json!({ "clients": listed, "client": client }))
}

/// The input of `getList`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct GetList {
    list_id: String,
}

/// `getList`: a list's settings, subscriber stats, custom fields and
/// segments.
pub fn get_list(
    api: &Api,
    transport: &mut impl Transport,
    input: &GetList,
) -> Result<ToolResponse, Failure> {
    let id = encode(required(&input.list_id, "listId")?);
    let list: Value = fetch(transport, api.get(&format!("/lists/{id}.json")))?;
    let stats: Value = fetch(transport, api.get(&format!("/lists/{id}/stats.json")))?;
    let fields: Value = fetch(
        transport,
        api.get(&format!("/lists/{id}/customfields.json")),
    )?;
    let segments: Value = fetch(transport, api.get(&format!("/lists/{id}/segments.json")))?;
    structured(&json!({
        "list": list,
        "stats": stats,
        "customFields": fields,
        "segments": segments,
    }))
}

/// The custom field data types Campaign Monitor knows.
const DATA_TYPES: [&str; 7] = [
    "Text",
    "Number",
    "MultiSelectOne",
    "MultiSelectMany",
    "Date",
    "Country",
    "USState",
];

/// A custom field to create on a new list.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct NewField {
    name: String,
    data_type: String,
    #[serde(default)]
    options: Vec<String>,
    visible_in_preference_center: Option<bool>,
}

impl NewField {
    /// The body that creates it.
    fn body(&self) -> Result<Value, Failure> {
        let name = required(&self.name, "customFields[].name")?;
        let kind = self.data_type.trim();
        if !DATA_TYPES.contains(&kind) {
            return Err(invalid(format!(
                "customFields[].dataType must be one of {}, not {kind:?}",
                DATA_TYPES.join(", ")
            )));
        }
        let multi = kind.starts_with("MultiSelect");
        if multi && self.options.is_empty() {
            return Err(invalid(format!("the {kind} field {name:?} needs options")));
        }
        let mut body = json!({
            "FieldName": name,
            "DataType": kind,
            "VisibleInPreferenceCenter": self.visible_in_preference_center.unwrap_or(true),
        });
        if multi {
            body["Options"] = json!(self.options);
        }
        Ok(body)
    }
}

/// The input of `createList`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct CreateList {
    client_id: Option<String>,
    title: String,
    #[serde(default)]
    confirmed_opt_in: bool,
    unsubscribe_page: Option<String>,
    confirmation_success_page: Option<String>,
    unsubscribe_setting: Option<String>,
    #[serde(default)]
    custom_fields: Vec<NewField>,
}

/// `createList`: a subscriber list, with its custom fields.
pub fn create_list(
    api: &Api,
    transport: &mut impl Transport,
    input: &CreateList,
) -> Result<ToolResponse, Failure> {
    let title = required(&input.title, "title")?;
    let setting = set(input.unsubscribe_setting.as_ref()).unwrap_or("AllClientLists");
    if !matches!(setting, "AllClientLists" | "OnlyThisList") {
        return Err(invalid(format!(
            "unsubscribeSetting must be AllClientLists or OnlyThisList, not {setting:?}"
        )));
    }
    let fields = input
        .custom_fields
        .iter()
        .map(NewField::body)
        .collect::<Result<Vec<_>, _>>()?;
    let client = client_id(api, transport, input.client_id.as_ref())?;
    let mut body = Map::new();
    body.insert("Title".into(), json!(title));
    if let Some(page) = set(input.unsubscribe_page.as_ref()) {
        body.insert("UnsubscribePage".into(), json!(page));
    }
    body.insert("UnsubscribeSetting".into(), json!(setting));
    body.insert("ConfirmedOptIn".into(), json!(input.confirmed_opt_in));
    if let Some(page) = set(input.confirmation_success_page.as_ref()) {
        body.insert("ConfirmationSuccessPage".into(), json!(page));
    }
    let list: String = fetch(
        transport,
        api.send(
            Method::Post,
            &format!("/lists/{}.json", encode(&client)),
            &body,
        ),
    )?;
    let path = format!("/lists/{}/customfields.json", encode(&list));
    let mut created = Vec::new();
    for field in fields {
        let name = field["FieldName"].clone();
        let key: String =
            fetch(transport, api.send(Method::Post, &path, &field)).map_err(|failure| {
                after(
                    &format!(
                        "created the list {list} and {} of its custom fields",
                        created.len()
                    ),
                    failure,
                )
            })?;
        created.push(json!({ "name": name, "key": key }));
    }
    structured(&json!({
        "listId": list,
        "clientId": client,
        "title": title,
        "customFields": created,
    }))
}

/// One rule of a segment.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Rule {
    rule_type: String,
    clause: String,
}

/// Rules that must all hold.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct RuleGroup {
    rules: Vec<Rule>,
}

/// The input of `createSegment`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct CreateSegment {
    list_id: String,
    title: String,
    #[serde(default)]
    rule_groups: Vec<RuleGroup>,
}

/// `createSegment`: a segment of a list, from rule groups.
pub fn create_segment(
    api: &Api,
    transport: &mut impl Transport,
    input: &CreateSegment,
) -> Result<ToolResponse, Failure> {
    let list = required(&input.list_id, "listId")?;
    let title = required(&input.title, "title")?;
    let mut groups = Vec::new();
    for group in &input.rule_groups {
        if group.rules.is_empty() {
            return Err(invalid("every rule group needs at least one rule"));
        }
        let mut rules = Vec::new();
        for rule in &group.rules {
            rules.push(json!({
                "RuleType": required(&rule.rule_type, "ruleType")?,
                "Clause": required(&rule.clause, "clause")?,
            }));
        }
        groups.push(json!({ "Rules": rules }));
    }
    let mut body = json!({ "Title": title });
    if !groups.is_empty() {
        body["RuleGroups"] = Value::Array(groups);
    }
    let path = format!("/segments/{}.json", encode(list));
    let segment: String = fetch(transport, api.send(Method::Post, &path, &body))?;
    structured(&json!({ "segmentId": segment, "listId": list, "title": title }))
}
