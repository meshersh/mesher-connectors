// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! Tickets (incidents and service requests): found by filter or by list,
//! read with their conversation and requested items, created, and
//! updated (fields, tags, a reply and a note) in one call.

use mesher_connectors_kit::structured;
use mesher_sdk::ToolResponse;
use mesher_sdk::http::Method;
use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::people::{agent, group};
use crate::{
    Api, Code, CodeList, FILTER_PAGE, Failure, LEVELS, PRIORITIES, Query, Ref, any_of, code, day,
    filter_page, filter_query, html, invalid, list, named, next_page, paging, pick, plain, quoted,
    tool_error,
};

/// Ticket statuses Freshservice fixes; accounts add custom ones from 6 up.
pub(crate) const STATUSES: [(u64, &str); 4] =
    [(2, "open"), (3, "pending"), (4, "resolved"), (5, "closed")];

/// The first number custom statuses take.
const CUSTOM_STATUSES: u64 = 6;

/// The channels a ticket can come from.
const SOURCES: [(u64, &str); 16] = [
    (1, "email"),
    (2, "portal"),
    (3, "phone"),
    (4, "chat"),
    (5, "feedback_widget"),
    (6, "yammer"),
    (7, "aws_cloudwatch"),
    (8, "pagerduty"),
    (9, "walkup"),
    (10, "slack"),
    (11, "chatbot"),
    (12, "workplace"),
    (13, "employee_onboarding"),
    (14, "alerts"),
    (15, "ms_teams"),
    (18, "employee_offboarding"),
];

/// The channels createTicket can say a ticket came from.
const NEW_SOURCES: [(u64, &str); 7] = [
    (1, "email"),
    (2, "portal"),
    (3, "phone"),
    (4, "chat"),
    (5, "feedback_widget"),
    (9, "walkup"),
    (10, "slack"),
];

/// What a conversation entry is, by its `source`.
const KINDS: [(u64, &str); 7] = [
    (0, "email"),
    (1, "form"),
    (2, "note"),
    (3, "status"),
    (4, "meta"),
    (5, "feedback"),
    (6, "forward"),
];

/// Where a requested item of a service request is.
const STAGES: [(u64, &str); 5] = [
    (1, "requested"),
    (2, "delivered"),
    (3, "cancelled"),
    (4, "fulfilled"),
    (5, "partially_fulfilled"),
];

/// The ticket list's predefined filters.
const VIEWS: [&str; 4] = ["new_and_my_open", "watching", "spam", "deleted"];

/// findTickets' `type` values and the ticket type each means.
const TYPES: [(&str, &str); 2] = [
    ("incident", "Incident"),
    ("serviceRequest", "Service Request"),
];

/// The conversation pages getTicket reads, 100 entries each.
const CONVERSATION_PAGES: u64 = 3;

/// findTickets' input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct Find {
    status: Option<CodeList>,
    priority: Option<CodeList>,
    urgency: Option<CodeList>,
    impact: Option<CodeList>,
    agent: Option<Ref>,
    group: Option<Ref>,
    requester: Option<Ref>,
    #[serde(default)]
    tags: Vec<String>,
    created_since: Option<String>,
    updated_since: Option<String>,
    due_before: Option<String>,
    query: Option<String>,
    #[serde(rename = "type")]
    kind: Option<String>,
    view: Option<String>,
    workspace: Option<u64>,
    limit: Option<u64>,
    page: Option<u64>,
}

/// Finds tickets: the ticket filter when the input filters by ticket
/// fields, else the ticket list.
///
/// # Errors
///
/// [`Failure`] when the input is refused or a step fails.
pub(crate) fn find(api: &mut Api<'_>, input: &Find, today: i64) -> Result<ToolResponse, Failure> {
    let filtered = input.status.is_some()
        || input.priority.is_some()
        || input.urgency.is_some()
        || input.impact.is_some()
        || input.agent.is_some()
        || input.group.is_some()
        || input.requester.is_some()
        || !input.tags.is_empty()
        || input.created_since.is_some()
        || input.due_before.is_some()
        || input.query.is_some();
    let listed = input.kind.is_some() || input.view.is_some();
    if filtered && listed {
        return Err(invalid(
            "type and view read the ticket list, which cannot also filter by status, priority, \
             urgency, impact, agent, group, requester, tags, createdSince, dueBefore or query: \
             filter without them, or list a type or view alone (with updatedSince)",
        ));
    }
    if filtered || (input.updated_since.is_some() && !listed) {
        search(api, input, today)
    } else {
        listing(api, input, today)
    }
}

/// The filter conditions of findTickets' input that need no request.
fn plain_terms(input: &Find, today: i64) -> Result<Vec<String>, Failure> {
    let mut terms = Vec::new();
    for (field, value, table, custom) in [
        (
            "status",
            &input.status,
            &STATUSES[..],
            Some(CUSTOM_STATUSES),
        ),
        ("priority", &input.priority, &PRIORITIES[..], None),
        ("urgency", &input.urgency, &LEVELS[..], None),
        ("impact", &input.impact, &LEVELS[..], None),
    ] {
        if let Some(value) = value {
            terms.push(any_of(field, &value.numbers(field, table, custom)?));
        }
    }
    if let Some(who) = &input.requester {
        match who.resolve() {
            Ok(id) => terms.push(format!("requester_id:{id}")),
            Err(email) if email.contains('@') => terms.push(format!("email:{}", quoted(&email))),
            Err(name) => {
                return Err(invalid(format!(
                    "requester {name:?} is neither an id nor an email: findPeople finds people \
                     by name"
                )));
            }
        }
    }
    if !input.tags.is_empty() {
        let tags: Vec<String> = input.tags.iter().map(|tag| quoted(tag)).collect();
        terms.push(any_of("tag", &tags));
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
    Ok(terms)
}

/// findTickets by the ticket filter: `/tickets/filter?query="…"`.
fn search(api: &mut Api<'_>, input: &Find, today: i64) -> Result<ToolResponse, Failure> {
    let page = filter_page("tickets", input.limit, input.page, None)?;
    let mut terms = plain_terms(input, today)?;
    if let Some(who) = &input.agent {
        terms.insert(0, format!("agent_id:{}", agent(api, who)?));
    }
    if let Some(team) = &input.group {
        terms.insert(0, format!("group_id:{}", group(api, team)?));
    }
    let path = Query::default()
        .raw("query", Some(filter_query("tickets", &terms)?))
        .number("workspace_id", input.workspace)
        .number("page", Some(page))
        .on("/tickets/filter");
    let answer = api.get(&path)?;
    let total = answer["total"].as_u64().unwrap_or_default();
    let tickets: Vec<Value> = list(answer.get("tickets"))
        .iter()
        .map(|ticket| Value::Object(summary(api, ticket)))
        .collect();
    structured(&json!({
        "total": answer["total"],
        "tickets": tickets,
        "nextPage": next_page(page.saturating_mul(FILTER_PAGE) < total, page),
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
    let kind = match &input.kind {
        Some(kind) => match TYPES.iter().find(|(name, _)| name == kind) {
            Some((_, kind)) => Some(*kind),
            None => {
                return Err(invalid(format!(
                    "type {kind:?} is not one of incident, serviceRequest"
                )));
            }
        },
        None => None,
    };
    let since = match &input.updated_since {
        Some(value) => Some(day("updatedSince", value, today)?),
        None => None,
    };
    let path = Query::default()
        .raw("filter", input.view.clone())
        .text("type", kind)
        .raw("updated_since", since)
        .number("workspace_id", input.workspace)
        .number("per_page", Some(limit))
        .number("page", Some(page))
        .on("/tickets");
    let (answer, more) = api.get_page(&path)?;
    let tickets: Vec<Value> = list(answer.get("tickets"))
        .iter()
        .map(|ticket| Value::Object(summary(api, ticket)))
        .collect();
    structured(&json!({
        "total": Value::Null,
        "tickets": tickets,
        "nextPage": next_page(more, page),
    }))
}

/// A ticket as tools show it: names for its codes, ids for its people,
/// group and department, and its address.
pub(crate) fn summary(api: &Api<'_>, ticket: &Value) -> Map<String, Value> {
    let mut out = Map::new();
    out.insert("id".into(), ticket["id"].clone());
    out.insert("subject".into(), ticket["subject"].clone());
    out.insert("type".into(), ticket["type"].clone());
    out.insert("status".into(), named(&STATUSES, &ticket["status"]));
    out.insert("priority".into(), named(&PRIORITIES, &ticket["priority"]));
    out.insert("urgency".into(), named(&LEVELS, &ticket["urgency"]));
    out.insert("impact".into(), named(&LEVELS, &ticket["impact"]));
    out.insert("source".into(), named(&SOURCES, &ticket["source"]));
    out.extend(pick(ticket, &["requester_id", "requested_for_id"]));
    out.insert("agentId".into(), ticket["responder_id"].clone());
    out.extend(pick(
        ticket,
        &[
            "group_id",
            "department_id",
            "category",
            "sub_category",
            "item_category",
            "workspace_id",
        ],
    ));
    if let Some(tags) = ticket.get("tags") {
        out.insert("tags".into(), tags.clone());
    }
    out.extend(pick(ticket, &["created_at", "updated_at", "due_by"]));
    out.insert("url".into(), api.web_url("helpdesk/tickets", &ticket["id"]));
    out
}

/// Attachments as tools show them: name, type, size and address.
fn attachments(value: &Value) -> Value {
    list(Some(value))
        .iter()
        .map(|file| {
            json!({
                "name": file["name"],
                "contentType": file["content_type"],
                "size": file["size"],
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

/// A requested item of a service request as tools show it.
fn requested_item(item: &Value) -> Value {
    let mut out = Map::new();
    out.insert("id".into(), item["id"].clone());
    out.insert("serviceItemId".into(), item["service_item_id"].clone());
    out.insert("stage".into(), named(&STAGES, &item["stage"]));
    out.extend(pick(
        item,
        &[
            "quantity",
            "cost_per_request",
            "delivery_time",
            "remarks",
            "is_parent",
            "custom_fields",
        ],
    ));
    Value::Object(out)
}

/// getTicket's input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct Get {
    id: u64,
    conversations: Option<bool>,
}

/// Reads a ticket with its requester, timing, conversation and, for a
/// service request, its requested items.
///
/// # Errors
///
/// [`Failure`] when a step fails.
pub(crate) fn get(api: &mut Api<'_>, input: &Get) -> Result<ToolResponse, Failure> {
    let id = input.id;
    let answer = api.get(&format!("/tickets/{id}?include=requester,stats,tags"))?;
    let ticket = &answer["ticket"];
    let mut out = summary(api, ticket);
    let requester = &ticket["requester"];
    out.insert(
        "requester".into(),
        json!({
            "id": ticket["requester_id"],
            "name": requester["name"],
            "email": requester["email"],
            "phone": requester["phone"],
            "mobile": requester["mobile"],
        }),
    );
    out.insert(
        "description".into(),
        plain(ticket, "description_text", "description"),
    );
    out.extend(pick(
        ticket,
        &[
            "cc_emails",
            "fr_due_by",
            "is_escalated",
            "approval_status_name",
        ],
    ));
    out.insert(
        "resolutionNotes".into(),
        plain(ticket, "resolution_notes", "resolution_notes_html"),
    );
    out.insert(
        "stats".into(),
        Value::Object(pick(
            &ticket["stats"],
            &["first_responded_at", "resolved_at", "closed_at"],
        )),
    );
    out.insert("customFields".into(), ticket["custom_fields"].clone());
    out.insert("attachments".into(), attachments(&ticket["attachments"]));
    if ticket["type"] == "Service Request" {
        let items = api.get(&format!("/tickets/{id}/requested_items"))?;
        let items: Vec<Value> = list(items.get("requested_items"))
            .iter()
            .map(requested_item)
            .collect();
        out.insert("requestedItems".into(), Value::Array(items));
    }
    if input.conversations.unwrap_or(true) {
        let mut entries = Vec::new();
        let mut more = false;
        for page in 1..=CONVERSATION_PAGES {
            let (answer, next) = api.get_page(&format!(
                "/tickets/{id}/conversations?per_page=100&page={page}"
            ))?;
            entries.extend(
                list(answer.get("conversations"))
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

/// The ticket fields both createTicket and updateTicket set by name.
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct TicketFields {
    status: Option<Code>,
    priority: Option<Code>,
    urgency: Option<Code>,
    impact: Option<Code>,
    department: Option<u64>,
    category: Option<String>,
    sub_category: Option<String>,
    item_category: Option<String>,
    custom_fields: Option<Map<String, Value>>,
}

impl TicketFields {
    /// The fields as the API names them, checked.
    fn body(&self) -> Result<Map<String, Value>, Failure> {
        let mut out = Map::new();
        if let Some(status) = &self.status {
            let status = code("status", status, &STATUSES, Some(CUSTOM_STATUSES))?;
            out.insert("status".into(), status.into());
        }
        for (field, value, table) in [
            ("priority", &self.priority, &PRIORITIES[..]),
            ("urgency", &self.urgency, &LEVELS[..]),
            ("impact", &self.impact, &LEVELS[..]),
        ] {
            if let Some(value) = value {
                out.insert(field.into(), code(field, value, table, None)?.into());
            }
        }
        if let Some(department) = self.department {
            out.insert("department_id".into(), department.into());
        }
        for (field, value) in [
            ("category", &self.category),
            ("sub_category", &self.sub_category),
            ("item_category", &self.item_category),
        ] {
            if let Some(value) = value {
                out.insert(field.into(), value.trim().into());
            }
        }
        if let Some(custom) = &self.custom_fields {
            out.insert("custom_fields".into(), Value::Object(custom.clone()));
        }
        Ok(out)
    }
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
    urgency: Option<Code>,
    impact: Option<Code>,
    source: Option<Code>,
    agent: Option<Ref>,
    group: Option<Ref>,
    department: Option<u64>,
    category: Option<String>,
    sub_category: Option<String>,
    item_category: Option<String>,
    #[serde(default)]
    tags: Vec<String>,
    #[serde(default)]
    cc_emails: Vec<String>,
    custom_fields: Option<Map<String, Value>>,
    workspace: Option<u64>,
}

/// Creates an incident for a requester named by email, id or phone.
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
            "name the requester: their email, requesterId (findPeople), or a phone with a name",
        ));
    }
    if input.email.is_none() && input.requester_id.is_none() && input.name.is_none() {
        return Err(invalid("a requester given by phone alone needs a name too"));
    }
    let fields = TicketFields {
        status: Some(input.status.clone().unwrap_or(Code::Number(2))),
        priority: Some(input.priority.clone().unwrap_or(Code::Number(1))),
        urgency: input.urgency.clone(),
        impact: input.impact.clone(),
        department: input.department,
        category: input.category.clone(),
        sub_category: input.sub_category.clone(),
        item_category: input.item_category.clone(),
        custom_fields: input.custom_fields.clone(),
    }
    .body()?;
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
    body.insert("source".into(), source.into());
    body.extend(fields);
    if let Some(who) = &input.agent {
        body.insert("responder_id".into(), agent(api, who)?);
    }
    if let Some(team) = &input.group {
        body.insert("group_id".into(), group(api, team)?);
    }
    if !input.tags.is_empty() {
        body.insert("tags".into(), json!(input.tags));
    }
    if !input.cc_emails.is_empty() {
        body.insert("cc_emails".into(), json!(input.cc_emails));
    }
    if let Some(workspace) = input.workspace {
        body.insert("workspace_id".into(), workspace.into());
    }
    let answer = api.write(Method::Post, "/tickets", &Value::Object(body))?;
    structured(&Value::Object(summary(api, &answer["ticket"])))
}

/// updateTicket's input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct Update {
    id: u64,
    status: Option<Code>,
    priority: Option<Code>,
    urgency: Option<Code>,
    impact: Option<Code>,
    agent: Option<Ref>,
    group: Option<Ref>,
    department: Option<u64>,
    category: Option<String>,
    sub_category: Option<String>,
    item_category: Option<String>,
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
    let mut fields = TicketFields {
        status: input.status.clone(),
        priority: input.priority.clone(),
        urgency: input.urgency.clone(),
        impact: input.impact.clone(),
        department: input.department,
        category: input.category.clone(),
        sub_category: input.sub_category.clone(),
        item_category: input.item_category.clone(),
        custom_fields: input.custom_fields.clone(),
    }
    .body()?;
    if let Some(subject) = &input.subject {
        fields.insert("subject".into(), subject.trim().into());
    }
    if let Some(tags) = &input.tags {
        fields.insert("tags".into(), json!(tags));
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

/// The ticket's tags after `input`'s `addTags` and `removeTags`, read
/// from the ticket first.
fn edited_tags(api: &mut Api<'_>, input: &Update) -> Result<Value, Failure> {
    let current = api.get(&format!("/tickets/{}?include=tags", input.id))?;
    let mut tags: Vec<String> = list(current["ticket"].get("tags"))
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
    Ok(json!(tags))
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
            "nothing to change: give a status, priority, urgency, impact, agent, group, \
             department, category, subject, tags, customFields, a reply or a note",
        ));
    }
    let path = format!("/tickets/{}", input.id);
    if let Some(who) = &input.agent {
        fields.insert("responder_id".into(), agent(api, who)?);
    }
    if let Some(team) = &input.group {
        fields.insert("group_id".into(), group(api, team)?);
    }
    if tag_edit {
        fields.insert("tags".into(), edited_tags(api, input)?);
    }
    let mut done: Vec<&str> = Vec::new();
    let ticket = if fields.is_empty() {
        Value::Null
    } else {
        let answer = step(api, &done, Method::Put, &path, &Value::Object(fields))?;
        done.push("updated the ticket");
        Value::Object(summary(api, &answer["ticket"]))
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
            entry(&sent, "email")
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

/// A reply or note Freshservice answered, as tools show it.
fn entry(answer: &Value, kind: &str) -> Value {
    let mut out = conversation(&answer["conversation"]);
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
