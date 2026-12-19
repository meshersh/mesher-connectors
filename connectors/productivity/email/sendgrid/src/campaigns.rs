// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! Marketing Campaigns Single Sends: created (and sent or scheduled) with
//! lists, segments, sender and unsubscribe group by name, scheduled or
//! unscheduled, and listed with their stats.

use mesher_connectors_kit::{Failure, Transport, encode, structured, with_query};
use mesher_sdk::ToolResponse;
use mesher_sdk::http::Method;
use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::Api;
use crate::mail::check_categories;
use crate::sendgrid::{
    Lookup, NameOrId, error_text, fetch, id_text, invalid, items, joined, next_token, not_found,
    plain, str_of,
};
use crate::time::{iso, seconds};

/// The most lists and segments one Single Send goes to.
const MAX_LISTS: usize = 50;
const MAX_SEGMENTS: usize = 10;

/// The most Single Sends one page lists (the stats take 25 ids at most).
const MAX_PAGE: u32 = 25;

/// The input of `createSingleSend`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct CreateSingleSend {
    name: String,
    subject: Option<String>,
    html: Option<String>,
    text: Option<String>,
    design_id: Option<String>,
    sender: Option<NameOrId>,
    #[serde(default)]
    lists: Vec<NameOrId>,
    #[serde(default)]
    segments: Vec<NameOrId>,
    #[serde(default)]
    all_contacts: bool,
    unsubscribe_group: Option<NameOrId>,
    custom_unsubscribe_url: Option<String>,
    #[serde(default)]
    categories: Vec<String>,
    send_at: Option<Value>,
}

/// Text that is set and not blank, trimmed.
fn set(text: Option<&String>) -> Option<&str> {
    text.map(|t| t.trim()).filter(|t| !t.is_empty())
}

/// `createSingleSend`: a draft Single Send; with `sendAt` also sent now or
/// scheduled.
pub fn create_single_send(
    api: &Api,
    transport: &mut impl Transport,
    input: &CreateSingleSend,
) -> Result<ToolResponse, Failure> {
    let send_at = input.send_at.as_ref().map(when).transpose()?;
    check(input, send_at.is_some())?;
    let sender = match &input.sender {
        Some(sender) => Some(
            Lookup::Senders
                .resolve(api, transport, std::slice::from_ref(sender))?
                .remove(0),
        ),
        None => None,
    };
    let lists = Lookup::Lists.resolve(api, transport, &input.lists)?;
    let segments = Lookup::Segments.resolve(api, transport, &input.segments)?;
    let group = match &input.unsubscribe_group {
        Some(group) => Some(
            Lookup::Groups
                .resolve(api, transport, std::slice::from_ref(group))?
                .remove(0),
        ),
        None => None,
    };
    let mut config = Map::new();
    if let Some(design) = set(input.design_id.as_ref()) {
        config.insert("design_id".into(), json!(design));
    } else {
        if let Some(subject) = set(input.subject.as_ref()) {
            config.insert("subject".into(), json!(subject));
        }
        if let Some(html) = set(input.html.as_ref()) {
            config.insert("html_content".into(), json!(html));
        }
        if let Some(text) = set(input.text.as_ref()) {
            config.insert("plain_content".into(), json!(text));
            config.insert("generate_plain_content".into(), json!(false));
        }
        config.insert("editor".into(), json!("code"));
    }
    if let Some(sender) = &sender {
        config.insert("sender_id".into(), sender["id"].clone());
    }
    if let Some(group) = &group {
        config.insert("suppression_group_id".into(), group["id"].clone());
    }
    if let Some(url) = set(input.custom_unsubscribe_url.as_ref()) {
        config.insert("custom_unsubscribe_url".into(), json!(url));
    }
    let ids = |found: &[Value]| found.iter().map(id_text).collect::<Vec<_>>();
    let mut body = json!({
        "name": input.name.trim(),
        "send_to": {
            "list_ids": ids(&lists),
            "segment_ids": ids(&segments),
            "all": input.all_contacts,
        },
        "email_config": config,
    });
    if !input.categories.is_empty() {
        body["categories"] = json!(input.categories);
    }
    let created: Value = fetch(
        transport,
        api.send(Method::Post, "/v3/marketing/singlesends", &body),
    )?;
    let mut created = plain(created);
    let Some(at) = send_at else {
        return structured(&json!({ "singleSend": created, "scheduled": false }));
    };
    let id = id_text(&created);
    let path = format!("/v3/marketing/singlesends/{}/schedule", encode(&id));
    let scheduled: Value = fetch(
        transport,
        api.send(Method::Put, &path, &json!({ "send_at": at })),
    )
    .map_err(|failure| match failure {
        Failure::Api(refused) => not_found(format!(
            "created the draft Single Send {id}, but scheduling it failed: {}; fix that and \
             call scheduleSingleSend with this id",
            error_text(&refused)
        )),
        other @ Failure::Connector(_) => other,
    })?;
    created["status"] = scheduled.get("status").cloned().unwrap_or(Value::Null);
    created["send_at"] = scheduled.get("send_at").cloned().unwrap_or(Value::Null);
    structured(&json!({ "singleSend": created, "scheduled": true }))
}

/// Refuses what `SendGrid` would: a missing name or content, too many
/// lists or segments, both kinds of unsubscribe, or (to send) no
/// recipients, sender or unsubscribe.
fn check(input: &CreateSingleSend, sending: bool) -> Result<(), Failure> {
    let name = input.name.trim().chars().count();
    if name == 0 || name > 100 {
        return Err(invalid("name is 1 to 100 characters"));
    }
    let design = set(input.design_id.as_ref()).is_some();
    let content = set(input.html.as_ref()).is_some() || set(input.text.as_ref()).is_some();
    let subject = set(input.subject.as_ref()).is_some();
    if design && (content || subject) {
        return Err(invalid(
            "a designId brings its own subject and content: leave out subject, html and text",
        ));
    }
    if input.lists.len() > MAX_LISTS || input.segments.len() > MAX_SEGMENTS {
        return Err(invalid(format!(
            "a Single Send goes to at most {MAX_LISTS} lists and {MAX_SEGMENTS} segments"
        )));
    }
    let to_some = !input.lists.is_empty() || !input.segments.is_empty();
    if input.all_contacts && to_some {
        return Err(invalid(
            "allContacts sends to everyone: leave out lists and segments",
        ));
    }
    let group = input.unsubscribe_group.is_some();
    let url = set(input.custom_unsubscribe_url.as_ref()).is_some();
    if group && url {
        return Err(invalid(
            "give unsubscribeGroup or customUnsubscribeUrl, not both",
        ));
    }
    check_categories(&input.categories)?;
    if sending {
        let mut missing = Vec::new();
        if !(design || subject && content) {
            missing.push("subject with html or text (or a designId)");
        }
        if !(input.all_contacts || to_some) {
            missing.push("lists, segments or allContacts");
        }
        if input.sender.is_none() {
            missing.push("sender");
        }
        if !(group || url) {
            missing.push("unsubscribeGroup or customUnsubscribeUrl");
        }
        if !missing.is_empty() {
            return Err(invalid(format!(
                "to send it, also give: {} (or leave out sendAt to save a draft)",
                missing.join("; ")
            )));
        }
    }
    Ok(())
}

/// A send time as `SendGrid` takes it: `now`, or ISO 8601 in UTC.
fn when(value: &Value) -> Result<String, Failure> {
    if value
        .as_str()
        .is_some_and(|t| t.trim().eq_ignore_ascii_case("now"))
    {
        return Ok("now".into());
    }
    Ok(iso(seconds("sendAt", value)?))
}

/// The input of `scheduleSingleSend`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct ScheduleSingleSend {
    id: String,
    send_at: Option<Value>,
    #[serde(default)]
    cancel: bool,
}

/// `scheduleSingleSend`: sends a Single Send now, schedules it, or with
/// `cancel` takes it back to a draft.
pub fn schedule_single_send(
    api: &Api,
    transport: &mut impl Transport,
    input: &ScheduleSingleSend,
) -> Result<ToolResponse, Failure> {
    let id = input.id.trim();
    if id.is_empty() {
        return Err(invalid("id is the Single Send's id"));
    }
    let path = format!("/v3/marketing/singlesends/{}/schedule", encode(id));
    let answer: Value = match (&input.send_at, input.cancel) {
        (Some(at), false) => fetch(
            transport,
            api.send(Method::Put, &path, &json!({ "send_at": when(at)? })),
        )?,
        (None, true) => fetch(transport, api.delete(&path))?,
        _ => return Err(invalid("give sendAt (\"now\" or a time) or cancel: true")),
    };
    structured(&json!({
        "id": id,
        "status": answer.get("status"),
        "sendAt": answer.get("send_at"),
    }))
}

/// The input of `listSingleSends`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct ListSingleSends {
    page_size: Option<u32>,
    page_token: Option<String>,
    stats: Option<bool>,
}

/// `listSingleSends`: a page of Single Sends, newest first as `SendGrid`
/// gives them, each with its stats (delivered, opens, clicks…) once sent.
pub fn list_single_sends(
    api: &Api,
    transport: &mut impl Transport,
    input: &ListSingleSends,
) -> Result<ToolResponse, Failure> {
    let size = input.page_size.unwrap_or(MAX_PAGE);
    if !(1..=MAX_PAGE).contains(&size) {
        return Err(invalid(format!("pageSize must be 1 to {MAX_PAGE}")));
    }
    let url = with_query(
        "/v3/marketing/singlesends",
        [
            ("page_size", Some(size.to_string())),
            ("page_token", input.page_token.clone()),
        ],
    );
    let page: Value = fetch(transport, api.get(&url))?;
    let next = next_token(&page);
    let mut sends = items(page, "result")?;
    if input.stats.unwrap_or(true) && !sends.is_empty() {
        let ids: Vec<String> = sends.iter().map(id_text).collect();
        let path = format!(
            "/v3/marketing/stats/singlesends?singlesend_ids={}&page_size=50",
            joined(&ids)
        );
        let rows = items(fetch(transport, api.get(&path))?, "results")?;
        for send in &mut sends {
            let id = id_text(send);
            let mine: Vec<&Value> = rows.iter().filter(|r| str_of(r, "id") == id).collect();
            let row = mine
                .iter()
                .find(|r| str_of(r, "ab_phase") == "all")
                .or_else(|| mine.first());
            send["stats"] = row
                .and_then(|r| r.get("stats"))
                .cloned()
                .unwrap_or(Value::Null);
        }
    }
    structured(&json!({ "singleSends": sends, "nextPageToken": next }))
}
