// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! Calls: `findCalls`, `getCall` (with conversation intelligence),
//! `annotateCall` (a comment and tags) and `startCall`.

use mesher_connectors_kit::{Failure, structured};
use mesher_sdk::ToolResponse;
use mesher_sdk::http::Method;
use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::{
    Api, Moment, Ref, after, e164, id_of, invalid, list, moment, next_page, paging, person, pick,
    tag_ids, time_of, user_id,
};

/// Which calls come first.
#[derive(Debug, Clone, Copy, Default, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Order {
    #[default]
    Newest,
    Oldest,
}

/// A call's direction.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Direction {
    Inbound,
    Outbound,
}

impl Direction {
    fn as_str(self) -> &'static str {
        match self {
            Self::Inbound => "inbound",
            Self::Outbound => "outbound",
        }
    }
}

/// `findCalls` input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct Find {
    from: Option<Moment>,
    to: Option<Moment>,
    direction: Option<Direction>,
    user: Option<Ref>,
    phone_number: Option<String>,
    tags: Option<Vec<Ref>>,
    missed: Option<bool>,
    #[serde(default)]
    order: Order,
    limit: Option<u64>,
    page: Option<u64>,
}

/// The checked parts of a `findCalls` input, before anything is sent.
struct Filters {
    query: Vec<(&'static str, String)>,
    searched: bool,
    limit: u64,
    page: u64,
}

/// Checks `input` and builds the query parts that need no lookup.
fn filters(input: &Find, now: i64) -> Result<Filters, Failure> {
    let (limit, page) = paging("calls", input.limit, input.page)?;
    let from = input
        .from
        .as_ref()
        .map(|from| moment("from", from, false, now))
        .transpose()?;
    let to = input
        .to
        .as_ref()
        .map(|to| moment("to", to, true, now))
        .transpose()?;
    if let (Some(from), Some(to)) = (from, to)
        && from > to
    {
        return Err(invalid("from is after to"));
    }
    if input.tags.as_ref().is_some_and(Vec::is_empty) {
        return Err(invalid(
            "tags is empty: give tag ids or names, or leave it out",
        ));
    }
    let mut query = Vec::new();
    if let Some(from) = from {
        query.push(("from", from.to_string()));
    }
    if let Some(to) = to {
        query.push(("to", to.to_string()));
    }
    let order = match input.order {
        Order::Newest => "desc",
        Order::Oldest => "asc",
    };
    query.push(("order", order.to_owned()));
    if let Some(direction) = input.direction {
        query.push(("direction", direction.as_str().to_owned()));
    }
    if let Some(number) = &input.phone_number {
        query.push((
            "phone_number",
            mesher_connectors_kit::encode(&e164("phoneNumber", number)?),
        ));
    }
    let searched = input.direction.is_some()
        || input.user.is_some()
        || input.phone_number.is_some()
        || input.tags.is_some();
    Ok(Filters {
        query,
        searched,
        limit,
        page,
    })
}

/// `findCalls`: a page of calls, newest first unless asked otherwise,
/// filtered by time, direction, user, phone number and tags (by Aircall),
/// and by missed or not (on the page read).
pub(crate) fn find(api: &mut Api<'_>, input: &Find, now: i64) -> Result<ToolResponse, Failure> {
    let Filters {
        mut query,
        searched,
        limit,
        page,
    } = filters(input, now)?;
    if let Some(user) = &input.user {
        query.push(("user_id", user_id(api, user)?.to_string()));
    }
    if let Some(tags) = &input.tags {
        for id in tag_ids(api, tags)? {
            query.push(("tags[]", id.to_string()));
        }
    }
    query.push(("fetch_contact", "true".to_owned()));
    query.push(("page", page.to_string()));
    query.push(("per_page", limit.to_string()));
    let path = if searched {
        "/v1/calls/search"
    } else {
        "/v1/calls"
    };
    let joined: Vec<String> = query
        .iter()
        .map(|(key, value)| format!("{key}={value}"))
        .collect();
    let answer = api.get(&format!("{path}?{}", joined.join("&")))?;
    let calls: Vec<Value> = list(answer.get("calls"))
        .iter()
        .map(row)
        .filter(|call| input.missed.is_none_or(|missed| call["missed"] == missed))
        .map(Value::Object)
        .collect();
    structured(&json!({
        "count": calls.len(),
        "total": answer["meta"]["total"],
        "page": page,
        "nextPage": next_page(&answer, page),
        "calls": calls,
    }))
}

/// Whether `call` was missed: Aircall gave a reason, or an inbound call
/// ended unanswered.
fn missed(call: &Value) -> bool {
    !call["missed_call_reason"].is_null()
        || (call["direction"] == "inbound"
            && call["answered_at"].is_null()
            && call["status"] == "done")
}

/// A call as lists show it.
fn row(call: &Value) -> Map<String, Value> {
    let mut out = pick(call, &["id", "direction", "status"]);
    for (field, name) in [
        ("started_at", "startedAt"),
        ("answered_at", "answeredAt"),
        ("ended_at", "endedAt"),
    ] {
        out.insert(name.into(), time_of(&call[field]));
    }
    out.insert("duration".into(), call["duration"].clone());
    let talk = match (call["answered_at"].as_i64(), call["ended_at"].as_i64()) {
        (Some(answered), Some(ended)) => Value::from(ended.saturating_sub(answered).max(0)),
        _ => Value::Null,
    };
    out.insert("talkSeconds".into(), talk);
    out.insert("missed".into(), Value::Bool(missed(call)));
    out.insert("missedReason".into(), call["missed_call_reason"].clone());
    out.insert("externalNumber".into(), call["raw_digits"].clone());
    out.insert("contact".into(), contact(&call["contact"]));
    out.insert("number".into(), number(&call["number"]));
    out.insert("user".into(), person(&call["user"]));
    let tags: Vec<Value> = list(call.get("tags"))
        .iter()
        .map(|tag| tag["name"].clone())
        .collect();
    out.insert("tags".into(), Value::Array(tags));
    out.insert(
        "commentCount".into(),
        Value::from(list(call.get("comments")).len()),
    );
    out.insert(
        "hasRecording".into(),
        Value::Bool(!call["recording"].is_null() || !call["recording_short_url"].is_null()),
    );
    out.insert(
        "hasVoicemail".into(),
        Value::Bool(!call["voicemail"].is_null() || !call["voicemail_short_url"].is_null()),
    );
    out.insert("archived".into(), call["archived"].clone());
    out
}

/// A call's contact: `{id, name, company}`, or null.
fn contact(contact: &Value) -> Value {
    if !contact.is_object() {
        return Value::Null;
    }
    json!({
        "id": contact["id"],
        "name": crate::contacts::name_of(contact),
        "company": contact["company_name"],
    })
}

/// A call's Aircall number: `{id, name, digits}`, or null.
fn number(number: &Value) -> Value {
    if number.is_object() {
        json!({ "id": number["id"], "name": number["name"], "digits": number["digits"] })
    } else {
        Value::Null
    }
}

/// A call as `getCall` shows it: the row, with its comments, tags, teams,
/// transfers and recording links in full.
fn detail(call: &Value) -> Map<String, Value> {
    let mut out = row(call);
    let tags: Vec<Value> = list(call.get("tags"))
        .iter()
        .map(|tag| json!({ "id": tag["id"], "name": tag["name"], "taggedBy": tag["tagged_by"]["name"] }))
        .collect();
    out.insert("tags".into(), Value::Array(tags));
    out.shift_remove("commentCount");
    let comments: Vec<Value> = list(call.get("comments"))
        .iter()
        .map(|comment| {
            json!({
                "id": comment["id"],
                "content": comment["content"],
                "postedAt": time_of(&comment["posted_at"]),
                "postedBy": comment["posted_by"]["name"],
            })
        })
        .collect();
    out.insert("comments".into(), Value::Array(comments));
    out.insert("assignedTo".into(), person(&call["assigned_to"]));
    out.insert("transferredBy".into(), person(&call["transferred_by"]));
    out.insert("transferredTo".into(), person(&call["transferred_to"]));
    let teams: Vec<Value> = list(call.get("teams"))
        .iter()
        .map(|team| json!({ "id": team["id"], "name": team["name"] }))
        .collect();
    out.insert("teams".into(), Value::Array(teams));
    let participants = call
        .get("participants")
        .or_else(|| call.get("conference_participants"))
        .cloned()
        .unwrap_or_else(|| json!([]));
    out.insert("participants".into(), participants);
    for (field, short, name) in [
        ("recording", "recording_short_url", "recording"),
        ("voicemail", "voicemail_short_url", "voicemail"),
    ] {
        let link = if call[short].is_null() {
            &call[field]
        } else {
            &call[short]
        };
        out.insert(name.into(), link.clone());
    }
    out.insert("asset".into(), call["asset"].clone());
    out
}

/// A conversation intelligence section of a call.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
enum Section {
    Summary,
    Topics,
    Sentiments,
    ActionItems,
    Transcription,
}

impl Section {
    /// The sections `getCall` reads when `include` is left out.
    const DEFAULT: [Self; 4] = [
        Self::Summary,
        Self::Topics,
        Self::Sentiments,
        Self::ActionItems,
    ];

    /// The section's name in the answer.
    fn name(self) -> &'static str {
        match self {
            Self::Summary => "summary",
            Self::Topics => "topics",
            Self::Sentiments => "sentiments",
            Self::ActionItems => "actionItems",
            Self::Transcription => "transcription",
        }
    }

    /// The section's path under the call.
    fn path(self) -> &'static str {
        match self {
            Self::Summary => "summary",
            Self::Topics => "topics",
            Self::Sentiments => "sentiments",
            Self::ActionItems => "action_items",
            Self::Transcription => "transcription",
        }
    }
}

/// `getCall` input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Get {
    id: Ref,
    include: Option<Vec<Section>>,
}

/// `getCall`: the call with its comments and tags, and the conversation
/// intelligence `include` names, each read on its own: a section Aircall
/// has none of is null, a refused one is under `errors`.
pub(crate) fn get(api: &mut Api<'_>, input: &Get) -> Result<ToolResponse, Failure> {
    let id = id_of("id", &input.id)?;
    let sections = input
        .include
        .clone()
        .unwrap_or_else(|| Section::DEFAULT.to_vec());
    let answer = api.get(&format!("/v1/calls/{id}?fetch_contact=true"))?;
    let call = &answer["call"];
    let mut out = Map::new();
    out.insert("call".into(), Value::Object(detail(call)));
    let mut errors = Map::new();
    let recorded = !call["answered_at"].is_null() || !call["voicemail"].is_null();
    let skipped = if call["status"] != "done" {
        Some("the call has not ended: Aircall makes its insights after the call")
    } else if recorded {
        None
    } else {
        Some("the call was not answered and left no voicemail")
    };
    if let Some(reason) = skipped.filter(|_| !sections.is_empty()) {
        out.insert("insightsSkipped".into(), Value::from(reason));
    } else {
        for section in sections {
            let refused = match api.try_get(&format!("/v1/calls/{id}/{}", section.path()))? {
                Ok(found) => {
                    out.insert(section.name().into(), insight(section, &found, call));
                    continue;
                }
                Err(refused) => refused,
            };
            if refused.status == 404 {
                out.insert(section.name().into(), Value::Null);
            } else if refused.status == 403 {
                errors.insert(
                    "insights".into(),
                    Value::from(format!(
                        "{} (conversation intelligence needs Aircall's AI Assist package)",
                        refused.text
                    )),
                );
                break;
            } else {
                errors.insert(section.name().into(), Value::from(refused.text));
            }
        }
    }
    if !errors.is_empty() {
        out.insert("errors".into(), Value::Object(errors));
    }
    structured(&out)
}

/// What a section's answer holds, as `getCall` shows it.
fn insight(section: Section, found: &Value, call: &Value) -> Value {
    match section {
        Section::Summary => found["summary"]["content"].clone(),
        Section::Topics => found["topic"]["content"].clone(),
        Section::Sentiments => Value::Array(
            list(found["sentiment"].get("participants"))
                .iter()
                .map(|part| json!({ "speaker": speaker(part, call), "value": part["value"] }))
                .collect(),
        ),
        Section::ActionItems => Value::Array(
            list(found.get("action_items"))
                .iter()
                .map(|item| {
                    json!({
                        "content": item["content"],
                        "aiGenerated": item["ai_generated"],
                        "createdAt": item["created_at"],
                    })
                })
                .collect(),
        ),
        Section::Transcription => {
            let transcription = &found["transcription"];
            let content = &transcription["content"];
            let utterances: Vec<Value> = list(content.get("utterances"))
                .iter()
                .map(|said| {
                    json!({
                        "start": said["start_time"],
                        "speaker": speaker(said, call),
                        "text": said["text"],
                    })
                })
                .collect();
            json!({
                "type": transcription["type"],
                "language": content["language"],
                "utterances": utterances,
            })
        }
    }
}

/// Who a participant of a transcription or sentiment is: an agent by
/// name (`user <id>` when the call does not name them), the caller by
/// contact name and number, else the number.
fn speaker(part: &Value, call: &Value) -> String {
    let internal = part["participant_type"] == "internal" || part["type"] == "internal";
    if internal {
        let id = &part["user_id"];
        let named = std::iter::once(&call["user"])
            .chain(list(call.get("participants")).iter())
            .chain(list(call.get("conference_participants")).iter())
            .find(|user| !id.is_null() && &user["id"] == id && user["type"] != "contact")
            .and_then(|user| user["name"].as_str());
        return named.map_or_else(|| format!("user {id}"), str::to_owned);
    }
    let number = part["phone_number"].as_str().unwrap_or("caller");
    let name = crate::contacts::name_of(&call["contact"]);
    match name.as_str() {
        Some(name) => format!("{name} ({number})"),
        None => number.to_owned(),
    }
}

/// `annotateCall` input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Annotate {
    id: Ref,
    comment: Option<String>,
    tags: Option<Vec<Ref>>,
}

/// `annotateCall`: adds a comment and tags to a call, then reads it back.
pub(crate) fn annotate(api: &mut Api<'_>, input: &Annotate) -> Result<ToolResponse, Failure> {
    let id = id_of("id", &input.id)?;
    let comment = input.comment.as_deref().map(str::trim);
    if comment.is_some_and(str::is_empty) {
        return Err(invalid("comment is blank"));
    }
    if input.tags.as_ref().is_some_and(Vec::is_empty) {
        return Err(invalid(
            "tags is empty: give tag ids or names, or leave it out",
        ));
    }
    if comment.is_none() && input.tags.is_none() {
        return Err(invalid("give a comment, tags or both"));
    }
    let tags = match &input.tags {
        Some(tags) => tag_ids(api, tags)?,
        None => Vec::new(),
    };
    let mut done: Vec<String> = Vec::new();
    if let Some(comment) = comment {
        api.send(
            Method::Post,
            &format!("/v1/calls/{id}/comments"),
            Some(&json!({ "content": comment })),
        )??;
        done.push("the comment was added".to_owned());
    }
    if !tags.is_empty() {
        let tagged = api.send(
            Method::Post,
            &format!("/v1/calls/{id}/tags"),
            Some(&json!({ "tags": tags })),
        )?;
        if let Err(refused) = tagged {
            return Err(after(&done, &refused.text));
        }
        done.push("the tags were added".to_owned());
    }
    let answer = match api.try_get(&format!("/v1/calls/{id}"))? {
        Ok(answer) => answer,
        Err(refused) => {
            return Err(after(
                &done,
                &format!("reading the call back was refused: {}", refused.text),
            ));
        }
    };
    let call = detail(&answer["call"]);
    structured(&json!({
        "id": id,
        "commented": comment.is_some(),
        "tagsAdded": tags,
        "comments": call["comments"],
        "tags": call["tags"],
    }))
}

/// `startCall` input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct Start {
    user: Ref,
    to: String,
    number_id: Option<u64>,
}

/// `startCall`: with a number, starts the call from the user's Aircall
/// Workspace; without one, puts the number in their dialer for them to
/// call from the line they pick.
pub(crate) fn start(api: &mut Api<'_>, input: &Start) -> Result<ToolResponse, Failure> {
    let to = e164("to", &input.to)?;
    let user = user_id(api, &input.user)?;
    let (path, body, mode) = match input.number_id {
        Some(number) => (
            format!("/v1/users/{user}/calls"),
            json!({ "number_id": number, "to": to }),
            "call",
        ),
        None => (
            format!("/v1/users/{user}/dial"),
            json!({ "to": to }),
            "dial",
        ),
    };
    api.send(Method::Post, &path, Some(&body))??;
    structured(&json!({
        "userId": user,
        "to": to,
        "numberId": input.number_id,
        "mode": mode,
    }))
}
