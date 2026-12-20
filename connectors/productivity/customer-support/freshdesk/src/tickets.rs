// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! Tickets: found by filter search or by list, read with their
//! conversation, created, and updated (fields, tags, a reply and a note)
//! in one call.

use mesher_connectors_kit::structured;
use mesher_sdk::ToolResponse;
use mesher_sdk::http::Method;
use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::people::{agent, company, group, requester};
use crate::{
    Api, Code, Failure, Query, Ref, code, day, filter_search, html, invalid, list, named,
    next_page, paging, pick, quoted, search_page, text_of, tool_error,
};

/// Ticket statuses Freshdesk fixes; accounts add custom ones from 6 up.
pub(crate) const STATUSES: [(u64, &str); 4] =
    [(2, "open"), (3, "pending"), (4, "resolved"), (5, "closed")];

/// The first number custom statuses take.
const CUSTOM_STATUSES: u64 = 6;

/// Ticket priorities.
const PRIORITIES: [(u64, &str); 4] = [(1, "low"), (2, "medium"), (3, "high"), (4, "urgent")];

/// The channels a ticket can come from.
const SOURCES: [(u64, &str); 9] = [
    (1, "email"),
    (2, "portal"),
    (3, "phone"),
    (4, "forum"),
    (5, "twitter"),
    (6, "facebook"),
    (7, "chat"),
    (9, "feedback_widget"),
    (10, "outbound_email"),
];

/// The channels createTicket can say a ticket came from.
const NEW_SOURCES: [(u64, &str); 5] = [
    (1, "email"),
    (2, "portal"),
    (3, "phone"),
    (7, "chat"),
    (9, "feedback_widget"),
];

/// What a conversation entry is, by its `source`.
const KINDS: [(u64, &str); 8] = [
    (0, "reply"),
    (2, "note"),
    (5, "tweet"),
    (6, "survey"),
    (7, "facebook"),
    (8, "forward"),
    (9, "phone"),
    (11, "ecommerce"),
];

/// The ticket list's predefined filters.
const VIEWS: [&str; 4] = ["new_and_my_open", "watching", "spam", "deleted"];

/// findTickets' `sortBy` values and the list's `order_by` each means.
const SORTS: [(&str, &str); 4] = [
    ("createdAt", "created_at"),
    ("updatedAt", "updated_at"),
    ("dueBy", "due_by"),
    ("status", "status"),
];

/// The `updated_since` a requester's or company's list starts from, so
/// it is not cut to the past 30 days.
const ALL_TIME: &str = "2000-01-01";

/// The conversation pages getTicket reads, 100 entries each.
const CONVERSATION_PAGES: u64 = 3;

/// findTickets' input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct Find {
    status: Option<Code>,
    priority: Option<Code>,
    agent: Option<Ref>,
    group: Option<Ref>,
    #[serde(default)]
    tags: Vec<String>,
    #[serde(rename = "type")]
    kind: Option<String>,
    created_since: Option<String>,
    updated_since: Option<String>,
    due_before: Option<String>,
    query: Option<String>,
    requester: Option<Ref>,
    company: Option<Ref>,
    view: Option<String>,
    sort_by: Option<String>,
    limit: Option<u64>,
    page: Option<u64>,
}

/// Finds tickets: a filter search when the input filters by ticket
/// fields, else the ticket list.
///
/// # Errors
///
/// [`Failure`] when the input is refused or a step fails.
pub(crate) fn find(api: &mut Api<'_>, input: &Find, today: i64) -> Result<ToolResponse, Failure> {
    let filtered = input.status.is_some()
        || input.priority.is_some()
        || input.agent.is_some()
        || input.group.is_some()
        || !input.tags.is_empty()
        || input.kind.is_some()
        || input.created_since.is_some()
        || input.due_before.is_some()
        || input.query.is_some();
    let listed = input.requester.is_some()
        || input.company.is_some()
        || input.view.is_some()
        || input.sort_by.is_some();
    if filtered && listed {
        return Err(invalid(
            "requester, company, view and sortBy read the ticket list, which cannot also \
             filter by status, priority, agent, group, tags, type, createdSince, dueBefore or \
             query: ask for the requester's or company's tickets alone (each shows its status \
             and priority), or filter without them",
        ));
    }
    if filtered {
        search(api, input, today)
    } else {
        listing(api, input, today)
    }
}

/// findTickets by filter search: `/search/tickets?query="…"`.
fn search(api: &mut Api<'_>, input: &Find, today: i64) -> Result<ToolResponse, Failure> {
    let page = search_page("tickets", input.limit, input.page)?;
    let mut terms = Vec::new();
    match &input.status {
        Some(Code::Text(text)) if text.trim().eq_ignore_ascii_case("unresolved") => {
            terms.push("(status:2 OR status:3 OR status:>6)".to_owned());
        }
        Some(status) => terms.push(format!(
            "status:{}",
            code("status", status, &STATUSES, Some(CUSTOM_STATUSES))?
        )),
        None => {}
    }
    if let Some(priority) = &input.priority {
        terms.push(format!(
            "priority:{}",
            code("priority", priority, &PRIORITIES, None)?
        ));
    }
    if let Some(kind) = &input.kind {
        terms.push(format!("type:{}", quoted(kind)));
    }
    match input.tags.as_slice() {
        [] => {}
        [tag] => terms.push(format!("tag:{}", quoted(tag))),
        tags => terms.push(format!(
            "({})",
            tags.iter()
                .map(|tag| format!("tag:{}", quoted(tag)))
                .collect::<Vec<_>>()
                .join(" OR ")
        )),
    }
    for (field, operator, value, name) in [
        ("created_at", ">", &input.created_since, "createdSince"),
        ("updated_at", ">", &input.updated_since, "updatedSince"),
        ("due_by", "<", &input.due_before, "dueBefore"),
    ] {
        if let Some(value) = value {
            terms.push(format!("{field}:{operator}'{}'", day(name, value, today)?));
        }
    }
    if let Some(query) = &input.query {
        terms.push(format!("({})", query.trim()));
    }
    if let Some(who) = &input.agent {
        terms.insert(0, format!("agent_id:{}", agent(api, who)?));
    }
    if let Some(team) = &input.group {
        terms.insert(0, format!("group_id:{}", group(api, team)?));
    }
    let (answer, next) = filter_search(api, "tickets", &terms, page)?;
    let tickets: Vec<Value> = list(answer.get("results"))
        .iter()
        .map(|ticket| Value::Object(summary(api, ticket)))
        .collect();
    structured(&json!({
        "total": answer["total"],
        "tickets": tickets,
        "nextPage": next,
    }))
}

/// findTickets by the ticket list: `/tickets` with its filters.
fn listing(api: &mut Api<'_>, input: &Find, today: i64) -> Result<ToolResponse, Failure> {
    let (limit, page) = paging(input.limit, input.page, 30, 100)?;
    if let Some(view) = &input.view
        && !VIEWS.contains(&view.as_str())
    {
        return Err(invalid(format!(
            "view {view:?} is not one of {}",
            VIEWS.join(", ")
        )));
    }
    let order = match &input.sort_by {
        Some(sort) => match SORTS.iter().find(|(name, _)| name == sort) {
            Some((_, order)) => Some(*order),
            None => {
                return Err(invalid(format!(
                    "sortBy {sort:?} is not one of createdAt, updatedAt, dueBy, status"
                )));
            }
        },
        None => None,
    };
    let since = match &input.updated_since {
        Some(value) => Some(day("updatedSince", value, today)?),
        None if input.requester.is_some() || input.company.is_some() => Some(ALL_TIME.to_owned()),
        None => None,
    };
    let (requester_id, email) = match &input.requester {
        Some(who) => requester(api, who)?,
        None => (None, None),
    };
    let company_id = match &input.company {
        Some(which) => Some(company(api, which)?),
        None => None,
    };
    let path = Query::default()
        .raw("filter", input.view.clone())
        .raw("requester_id", requester_id.map(|id| id.to_string()))
        .text("email", email.as_deref())
        .raw("company_id", company_id.map(|id| id.to_string()))
        .raw("updated_since", since)
        .raw("order_by", order.map(str::to_owned))
        .raw("order_type", order.map(|_| "desc".to_owned()))
        .raw("include", Some("requester".to_owned()))
        .raw("per_page", Some(limit.to_string()))
        .raw("page", Some(page.to_string()))
        .on("/tickets");
    let (answer, more) = api.get_page(&path)?;
    let tickets: Vec<Value> = list(Some(&answer))
        .iter()
        .map(|ticket| Value::Object(summary(api, ticket)))
        .collect();
    structured(&json!({
        "total": Value::Null,
        "tickets": tickets,
        "nextPage": next_page(more, page),
    }))
}

/// A ticket as tools show it: names for its codes, its requester, ids
/// for its agent, group and company, and its address.
pub(crate) fn summary(api: &Api<'_>, ticket: &Value) -> Map<String, Value> {
    let mut out = Map::new();
    out.insert("id".into(), ticket["id"].clone());
    out.insert("subject".into(), ticket["subject"].clone());
    out.insert("status".into(), named(&STATUSES, &ticket["status"]));
    out.insert("priority".into(), named(&PRIORITIES, &ticket["priority"]));
    out.insert("type".into(), ticket["type"].clone());
    out.insert("source".into(), named(&SOURCES, &ticket["source"]));
    out.insert("requester".into(), person(ticket, &["name", "email"]));
    out.insert("agentId".into(), ticket["responder_id"].clone());
    out.insert("groupId".into(), ticket["group_id"].clone());
    out.insert("companyId".into(), ticket["company_id"].clone());
    if let Some(tags) = ticket.get("tags") {
        out.insert("tags".into(), tags.clone());
    }
    out.extend(pick(ticket, &["created_at", "updated_at", "due_by"]));
    out.insert("url".into(), api.agent_url("tickets", &ticket["id"]).into());
    out
}

/// A ticket's requester: its id, and the `fields` of the embedded
/// requester when Freshdesk sent one.
fn person(ticket: &Value, fields: &[&str]) -> Value {
    let mut out = Map::new();
    out.insert("id".into(), ticket["requester_id"].clone());
    if let Some(Value::Object(requester)) = ticket.get("requester") {
        for key in fields {
            out.insert((*key).into(), requester[*key].clone());
        }
    }
    Value::Object(out)
}

/// The text of `object`'s `text` field, else of its `html` field.
pub(crate) fn plain(object: &Value, text: &str, html_key: &str) -> Value {
    match object[text].as_str() {
        Some(text) => text.into(),
        None => object[html_key]
            .as_str()
            .map_or(Value::Null, |html| text_of(html).into()),
    }
}

/// Attachments as tools show them: name, type, size and address.
fn attachments(value: &Value) -> Value {
    list(Some(value))
        .iter()
        .map(|file| {
            let size = if file["size"].is_null() {
                file["file_size"].clone()
            } else {
                file["size"].clone()
            };
            json!({
                "name": file["name"],
                "contentType": file["content_type"],
                "size": size,
                "url": file["attachment_url"],
            })
        })
        .collect()
}

/// A conversation entry as tools show it.
fn conversation(entry: &Value) -> Map<String, Value> {
    let mut out = Map::new();
    out.insert("id".into(), entry["id"].clone());
    out.insert("kind".into(), named(&KINDS, &entry["source"]));
    out.insert("incoming".into(), entry["incoming"].clone());
    out.insert("private".into(), entry["private"].clone());
    out.insert("from".into(), entry["from_email"].clone());
    out.insert("to".into(), entry["to_emails"].clone());
    out.insert("cc".into(), entry["cc_emails"].clone());
    out.insert("userId".into(), entry["user_id"].clone());
    out.insert("body".into(), plain(entry, "body_text", "body"));
    out.insert("createdAt".into(), entry["created_at"].clone());
    out.insert("attachments".into(), attachments(&entry["attachments"]));
    out
}

/// getTicket's input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct Get {
    id: u64,
    conversations: Option<bool>,
}

/// Reads a ticket with its requester, company, timing and conversation.
///
/// # Errors
///
/// [`Failure`] when a step fails.
pub(crate) fn get(api: &mut Api<'_>, input: &Get) -> Result<ToolResponse, Failure> {
    let id = input.id;
    let ticket = api.get(&format!("/tickets/{id}?include=requester,company,stats"))?;
    let mut out = summary(api, &ticket);
    out.insert(
        "requester".into(),
        person(&ticket, &["name", "email", "phone", "mobile"]),
    );
    out.insert(
        "description".into(),
        plain(&ticket, "description_text", "description"),
    );
    let company = match &ticket["company"] {
        Value::Object(company) => json!({ "id": company["id"], "name": company["name"] }),
        _ => Value::Null,
    };
    out.insert("company".into(), company);
    out.extend(pick(&ticket, &["cc_emails", "fr_due_by", "is_escalated"]));
    out.insert(
        "stats".into(),
        Value::Object(pick(
            &ticket["stats"],
            &["first_responded_at", "resolved_at", "closed_at"],
        )),
    );
    out.insert("customFields".into(), ticket["custom_fields"].clone());
    out.insert("attachments".into(), attachments(&ticket["attachments"]));
    if input.conversations.unwrap_or(true) {
        let mut entries = Vec::new();
        let mut more = false;
        for page in 1..=CONVERSATION_PAGES {
            let (answer, next) = api.get_page(&format!(
                "/tickets/{id}/conversations?per_page=100&page={page}"
            ))?;
            entries.extend(
                list(Some(&answer))
                    .iter()
                    .map(|entry| Value::Object(conversation(entry))),
            );
            more = next;
            if !next {
                break;
            }
        }
        out.insert("conversations".into(), Value::Array(entries));
        out.insert("moreConversations".into(), Value::Bool(more));
    }
    structured(&Value::Object(out))
}

/// createTicket's input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct Create {
    subject: String,
    description: String,
    email: Option<String>,
    requester_id: Option<u64>,
    phone: Option<String>,
    name: Option<String>,
    status: Option<Code>,
    priority: Option<Code>,
    #[serde(rename = "type")]
    kind: Option<String>,
    source: Option<Code>,
    agent: Option<Ref>,
    group: Option<Ref>,
    #[serde(default)]
    tags: Vec<String>,
    #[serde(default)]
    cc_emails: Vec<String>,
    custom_fields: Option<Map<String, Value>>,
    company_id: Option<u64>,
}

/// Creates a ticket for a requester named by email, id or phone.
///
/// # Errors
///
/// [`Failure`] when the input is refused or a step fails.
pub(crate) fn create(api: &mut Api<'_>, input: &Create) -> Result<ToolResponse, Failure> {
    if input.subject.trim().is_empty() || input.description.trim().is_empty() {
        return Err(invalid("a ticket needs a subject and a description"));
    }
    if input.email.is_none() && input.requester_id.is_none() && input.phone.is_none() {
        return Err(invalid(
            "name the requester: their email, requesterId (findContacts), or a phone with a name",
        ));
    }
    if input.email.is_none() && input.requester_id.is_none() && input.name.is_none() {
        return Err(invalid("a requester given by phone alone needs a name too"));
    }
    let status = match &input.status {
        Some(status) => code("status", status, &STATUSES, Some(CUSTOM_STATUSES))?,
        None => 2,
    };
    let priority = match &input.priority {
        Some(priority) => code("priority", priority, &PRIORITIES, None)?,
        None => 1,
    };
    let source = match &input.source {
        Some(source) => code("source", source, &NEW_SOURCES, None)?,
        None => 2,
    };
    let mut body = Map::new();
    body.insert("subject".into(), input.subject.trim().into());
    body.insert("description".into(), html(&input.description).into());
    let given = [
        ("email", input.email.clone().map(Value::from)),
        ("requester_id", input.requester_id.map(Value::from)),
        ("phone", input.phone.clone().map(Value::from)),
        ("name", input.name.clone().map(Value::from)),
    ];
    body.extend(
        given
            .into_iter()
            .filter_map(|(key, value)| Some((key.to_owned(), value?))),
    );
    body.insert("status".into(), status.into());
    body.insert("priority".into(), priority.into());
    body.insert("source".into(), source.into());
    if let Some(kind) = &input.kind {
        body.insert("type".into(), kind.clone().into());
    }
    if let Some(who) = &input.agent {
        body.insert("responder_id".into(), agent(api, who)?);
    }
    if let Some(team) = &input.group {
        body.insert("group_id".into(), group(api, team)?);
    }
    if let Some(company) = input.company_id {
        body.insert("company_id".into(), company.into());
    }
    if !input.tags.is_empty() {
        body.insert("tags".into(), json!(input.tags));
    }
    if !input.cc_emails.is_empty() {
        body.insert("cc_emails".into(), json!(input.cc_emails));
    }
    if let Some(fields) = &input.custom_fields {
        body.insert("custom_fields".into(), Value::Object(fields.clone()));
    }
    let ticket = api.write(Method::Post, "/tickets", &Value::Object(body))?;
    structured(&Value::Object(summary(api, &ticket)))
}

/// updateTicket's input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct Update {
    id: u64,
    status: Option<Code>,
    priority: Option<Code>,
    #[serde(rename = "type")]
    kind: Option<String>,
    agent: Option<Ref>,
    group: Option<Ref>,
    subject: Option<String>,
    tags: Option<Vec<String>>,
    #[serde(default)]
    add_tags: Vec<String>,
    #[serde(default)]
    remove_tags: Vec<String>,
    custom_fields: Option<Map<String, Value>>,
    reply: Option<String>,
    #[serde(default)]
    reply_cc: Vec<String>,
    #[serde(default)]
    reply_bcc: Vec<String>,
    note: Option<String>,
    note_public: Option<bool>,
    #[serde(default)]
    notify_emails: Vec<String>,
}

/// The ticket fields an update sets, checked: what does not need a
/// request to resolve.
fn plain_fields(input: &Update) -> Result<Map<String, Value>, Failure> {
    let mut fields = Map::new();
    if let Some(status) = &input.status {
        let status = code("status", status, &STATUSES, Some(CUSTOM_STATUSES))?;
        fields.insert("status".into(), status.into());
    }
    if let Some(priority) = &input.priority {
        let priority = code("priority", priority, &PRIORITIES, None)?;
        fields.insert("priority".into(), priority.into());
    }
    if let Some(kind) = &input.kind {
        fields.insert("type".into(), kind.clone().into());
    }
    if let Some(subject) = &input.subject {
        fields.insert("subject".into(), subject.trim().into());
    }
    if let Some(tags) = &input.tags {
        fields.insert("tags".into(), json!(tags));
    }
    if let Some(custom) = &input.custom_fields {
        fields.insert("custom_fields".into(), Value::Object(custom.clone()));
    }
    Ok(fields)
}

/// Checks updateTicket's input before anything is sent.
fn check(input: &Update) -> Result<(), Failure> {
    let tag_edit = !input.add_tags.is_empty() || !input.remove_tags.is_empty();
    if input.tags.is_some() && tag_edit {
        return Err(invalid(
            "give tags (the whole new list) or addTags/removeTags, not both",
        ));
    }
    if input.reply.is_none() && (!input.reply_cc.is_empty() || !input.reply_bcc.is_empty()) {
        return Err(invalid("replyCc and replyBcc go with a reply"));
    }
    if input.note.is_none() && (input.note_public.is_some() || !input.notify_emails.is_empty()) {
        return Err(invalid("notePublic and notifyEmails go with a note"));
    }
    for (name, text) in [("reply", &input.reply), ("note", &input.note)] {
        if text.as_ref().is_some_and(|text| text.trim().is_empty()) {
            return Err(invalid(format!("the {name} is empty")));
        }
    }
    Ok(())
}

/// Updates a ticket's fields and tags, then sends a reply and adds a
/// note, each when asked.
///
/// # Errors
///
/// [`Failure`] when the input is refused or a step fails; a write refused
/// after another succeeded says what was already done.
pub(crate) fn update(api: &mut Api<'_>, input: &Update) -> Result<ToolResponse, Failure> {
    check(input)?;
    let mut fields = plain_fields(input)?;
    let tag_edit = !input.add_tags.is_empty() || !input.remove_tags.is_empty();
    let changes = !fields.is_empty() || tag_edit || input.agent.is_some() || input.group.is_some();
    if !changes && input.reply.is_none() && input.note.is_none() {
        return Err(invalid(
            "nothing to change: give a status, priority, type, agent, group, subject, tags, \
             customFields, a reply or a note",
        ));
    }
    let id = input.id;
    let path = format!("/tickets/{id}");
    if let Some(who) = &input.agent {
        fields.insert("responder_id".into(), agent(api, who)?);
    }
    if let Some(team) = &input.group {
        fields.insert("group_id".into(), group(api, team)?);
    }
    if tag_edit {
        let current = api.get(&path)?;
        let mut tags: Vec<String> = list(current.get("tags"))
            .iter()
            .filter_map(Value::as_str)
            .filter(|tag| {
                !input
                    .remove_tags
                    .iter()
                    .any(|gone| gone.eq_ignore_ascii_case(tag))
            })
            .map(str::to_owned)
            .collect();
        for tag in &input.add_tags {
            if !tags.iter().any(|kept| kept.eq_ignore_ascii_case(tag)) {
                tags.push(tag.clone());
            }
        }
        fields.insert("tags".into(), json!(tags));
    }
    let mut done: Vec<&str> = Vec::new();
    let ticket = if fields.is_empty() {
        Value::Null
    } else {
        let ticket = step(api, &done, Method::Put, &path, &Value::Object(fields))?;
        done.push("updated the ticket");
        Value::Object(summary(api, &ticket))
    };
    let reply = match &input.reply {
        Some(text) => {
            let mut body = Map::new();
            body.insert("body".into(), html(text).into());
            if !input.reply_cc.is_empty() {
                body.insert("cc_emails".into(), json!(input.reply_cc));
            }
            if !input.reply_bcc.is_empty() {
                body.insert("bcc_emails".into(), json!(input.reply_bcc));
            }
            let sent = step(
                api,
                &done,
                Method::Post,
                &format!("{path}/reply"),
                &Value::Object(body),
            )?;
            done.push("sent the reply");
            entry(&sent, "reply")
        }
        None => Value::Null,
    };
    let note = match &input.note {
        Some(text) => {
            let mut body = Map::new();
            body.insert("body".into(), html(text).into());
            body.insert(
                "private".into(),
                Value::Bool(!input.note_public.unwrap_or(false)),
            );
            if !input.notify_emails.is_empty() {
                body.insert("notify_emails".into(), json!(input.notify_emails));
            }
            let added = step(
                api,
                &done,
                Method::Post,
                &format!("{path}/notes"),
                &Value::Object(body),
            )?;
            entry(&added, "note")
        }
        None => Value::Null,
    };
    structured(&json!({ "ticket": ticket, "reply": reply, "note": note }))
}

/// A reply or note Freshdesk answered, as tools show it.
fn entry(answer: &Value, kind: &str) -> Value {
    let mut out = conversation(answer);
    out.insert("kind".into(), kind.into());
    Value::Object(out)
}

/// One write of updateTicket; a refusal says what `done` already did.
fn step(
    api: &mut Api<'_>,
    done: &[&str],
    method: Method,
    path: &str,
    body: &Value,
) -> Result<Value, Failure> {
    match api.try_write(method, path, body)? {
        Ok(answer) => Ok(answer),
        Err(refusal) if done.is_empty() => Err(tool_error(refusal)),
        Err(refusal) => Err(tool_error(format!(
            "{refusal}. Already done before this: {} (do not repeat it)",
            done.join(", ")
        ))),
    }
}
