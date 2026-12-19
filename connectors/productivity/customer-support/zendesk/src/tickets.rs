// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! Tickets: found by search or by view, read with their conversation,
//! created, and updated (fields, tags, a reply or an internal note, and a
//! macro) in one `PUT`.

use mesher_connectors_kit::structured;
use mesher_connectors_kit::time::parse_time;
use mesher_sdk::ToolResponse;
use mesher_sdk::http::Method;
use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::{
    Api, Failure, IdOrName, People, Query, add_people, choose, invalid, iso, joined, list,
    next_page, one_of, paging, person,
};

/// The statuses a ticket can have.
const STATUSES: [&str; 6] = ["new", "open", "pending", "hold", "solved", "closed"];

/// The statuses findTickets takes: a ticket's, or `unsolved`.
const FIND_STATUSES: [&str; 7] = [
    "new", "open", "pending", "hold", "solved", "closed", "unsolved",
];

/// The statuses a new ticket can start in.
const NEW_STATUSES: [&str; 5] = ["new", "open", "pending", "hold", "solved"];

/// Ticket priorities, most urgent first.
const PRIORITIES: [&str; 4] = ["urgent", "high", "normal", "low"];

/// Ticket types.
const TYPES: [&str; 4] = ["question", "incident", "problem", "task"];

/// findTickets' `sortBy` values and the search `sort_by` each means
/// (`relevance`: none).
const SORTS: [(&str, &str); 5] = [
    ("updatedAt", "updated_at"),
    ("createdAt", "created_at"),
    ("priority", "priority"),
    ("status", "status"),
    ("relevance", ""),
];

/// The units of a relative time in search (`4hours`, `2days`).
const SPANS: [&str; 6] = ["minutes", "hours", "days", "weeks", "months", "years"];

/// How many search results Zendesk shows at most, over all pages.
const SEARCH_WINDOW: u64 = 1000;

/// findTickets' input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct Find {
    query: Option<String>,
    status: Option<String>,
    priority: Option<String>,
    assignee: Option<String>,
    requester: Option<String>,
    organization: Option<String>,
    #[serde(default)]
    tags: Vec<String>,
    created_since: Option<String>,
    updated_since: Option<String>,
    sort_by: Option<String>,
    view: Option<IdOrName>,
    limit: Option<u64>,
    page: Option<u64>,
}

/// Finds tickets by search, or lists a view's.
///
/// # Errors
///
/// [`Failure`] when the input is refused, a step fails or the view is
/// not found.
pub(crate) fn find(api: &mut Api<'_>, input: &Find) -> Result<ToolResponse, Failure> {
    let (limit, page) = paging(input.limit, input.page, 25, 100)?;
    let answer = match &input.view {
        Some(view) => view_tickets(api, input, view, limit, page)?,
        None => search(api, input, limit, page)?,
    };
    let found = list(answer.get(if input.view.is_some() {
        "tickets"
    } else {
        "results"
    }));
    let people = requesters_and_assignees(api, found)?;
    let tickets: Vec<Value> = found
        .iter()
        .map(|ticket| Value::Object(summary(api, ticket, &people)))
        .collect();
    structured(&json!({
        "count": answer["count"],
        "tickets": tickets,
        "nextPage": next_page(&answer, page),
    }))
}

/// The search answer for findTickets' filters.
fn search(api: &mut Api<'_>, input: &Find, limit: u64, page: u64) -> Result<Value, Failure> {
    if (page - 1).saturating_mul(limit) >= SEARCH_WINDOW {
        return Err(invalid(
            "search shows the first 1,000 tickets only: narrow the search (status, dates, \
             tags) instead of paging further",
        ));
    }
    let mut terms = vec!["type:ticket".to_owned()];
    terms.extend(input.query.iter().map(|query| query.trim().to_owned()));
    match one_of("status", input.status.as_ref(), &FIND_STATUSES)? {
        Some("unsolved") => terms.push("status<solved".into()),
        Some(status) => terms.push(format!("status:{status}")),
        None => {}
    }
    if let Some(priority) = one_of("priority", input.priority.as_ref(), &PRIORITIES)? {
        terms.push(format!("priority:{priority}"));
    }
    for (keyword, value) in [
        ("assignee", &input.assignee),
        ("requester", &input.requester),
        ("organization", &input.organization),
    ] {
        terms.extend(value.iter().map(|value| term(keyword, value)));
    }
    terms.extend(input.tags.iter().map(|tag| term("tags", tag)));
    for (keyword, value) in [
        ("created", &input.created_since),
        ("updated", &input.updated_since),
    ] {
        if let Some(value) = value {
            terms.push(since(keyword, value)?);
        }
    }
    let sort = input.sort_by.as_deref().unwrap_or("updatedAt");
    let Some((_, sort_by)) = SORTS.iter().find(|(name, _)| *name == sort) else {
        return Err(invalid(format!(
            "sortBy {sort:?} is not one of updatedAt, createdAt, priority, status, relevance"
        )));
    };
    let sorted = (!sort_by.is_empty()).then_some(*sort_by);
    let path = Query::default()
        .text("query", Some(&terms.join(" ")))
        .raw("sort_by", sorted.map(str::to_owned))
        .raw("sort_order", sorted.map(|_| "desc".to_owned()))
        .raw("per_page", Some(limit.to_string()))
        .raw("page", Some(page.to_string()))
        .on("/search");
    api.get(&path)
}

/// `keyword:value`, the value quoted when it holds spaces.
fn term(keyword: &str, value: &str) -> String {
    let value = value.trim().replace('"', "");
    if value.contains(char::is_whitespace) {
        format!("{keyword}:\"{value}\"")
    } else {
        format!("{keyword}:{value}")
    }
}

/// The search term for "`keyword` on or after `value`": a date or
/// date-time (`created>=2026-12-01`), or a span back from now
/// (`created>4hours`).
///
/// # Errors
///
/// [`Failure::Connector`] when `value` is neither.
fn since(keyword: &str, value: &str) -> Result<String, Failure> {
    let value = value.trim();
    let digits = value.bytes().take_while(u8::is_ascii_digit).count();
    let (count, unit) = value.split_at(digits);
    if !count.is_empty() && SPANS.contains(&unit) {
        return Ok(format!("{keyword}>{value}"));
    }
    if value.contains('-') && parse_time(value).is_some() {
        return Ok(format!("{keyword}>={value}"));
    }
    Err(invalid(format!(
        "{keyword}Since {value:?} is not a date (2026-12-01), a date-time \
         (2026-12-01T09:00:00Z) or a span such as 4hours or 2days"
    )))
}

/// The tickets of `view` (an id, or a title looked up).
fn view_tickets(
    api: &mut Api<'_>,
    input: &Find,
    view: &IdOrName,
    limit: u64,
    page: u64,
) -> Result<Value, Failure> {
    let filtered = input.query.is_some()
        || input.status.is_some()
        || input.priority.is_some()
        || input.assignee.is_some()
        || input.requester.is_some()
        || input.organization.is_some()
        || !input.tags.is_empty()
        || input.created_since.is_some()
        || input.updated_since.is_some()
        || input.sort_by.is_some();
    if filtered {
        return Err(invalid(
            "view lists the view's own tickets in its own order: leave out the search \
             filters and sortBy, or search without view",
        ));
    }
    let id = match view.resolve() {
        Ok(id) => id,
        Err(name) => {
            let path = Query::default()
                .text("query", Some(&name))
                .on("/views/search");
            let found = api.get(&path)?;
            choose("view", &name, list(found.get("views")))?.0
        }
    };
    let path = Query::default()
        .raw("per_page", Some(limit.to_string()))
        .raw("page", Some(page.to_string()))
        .on(&format!("/views/{id}/tickets"));
    api.get(&path)
}

/// The requesters and assignees of `tickets`, in one request.
fn requesters_and_assignees(api: &mut Api<'_>, tickets: &[Value]) -> Result<People, Failure> {
    let mut ids: Vec<u64> = Vec::new();
    for ticket in tickets {
        for key in ["requester_id", "assignee_id"] {
            if let Some(id) = ticket[key].as_u64()
                && !ids.contains(&id)
            {
                ids.push(id);
            }
        }
    }
    let mut people = People::new();
    if !ids.is_empty() {
        ids.truncate(100);
        let answer = api.get(&format!("/users/show_many?ids={}", joined(&ids)))?;
        add_people(&mut people, answer.get("users"));
    }
    Ok(people)
}

/// A ticket's main fields, its requester and assignee named from
/// `people`.
fn summary(api: &Api<'_>, ticket: &Value, people: &People) -> Map<String, Value> {
    let mut out = Map::new();
    for (name, key) in [
        ("id", "id"),
        ("subject", "subject"),
        ("status", "status"),
        ("priority", "priority"),
        ("type", "type"),
    ] {
        out.insert(name.into(), ticket[key].clone());
    }
    out.insert("requester".into(), person(&ticket["requester_id"], people));
    out.insert("assignee".into(), person(&ticket["assignee_id"], people));
    for (name, key) in [
        ("groupId", "group_id"),
        ("organizationId", "organization_id"),
        ("tags", "tags"),
        ("createdAt", "created_at"),
        ("updatedAt", "updated_at"),
    ] {
        out.insert(name.into(), ticket[key].clone());
    }
    out.insert(
        "url".into(),
        Value::from(api.agent_url("tickets", &ticket["id"])),
    );
    out
}

/// getTicket's input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct Get {
    ticket_id: u64,
    comments: Option<u64>,
}

/// Reads a ticket with its latest comments.
///
/// # Errors
///
/// [`Failure`] when the input is refused or a step fails.
pub(crate) fn get(api: &mut Api<'_>, input: &Get) -> Result<ToolResponse, Failure> {
    let wanted = input.comments.unwrap_or(20);
    if wanted > 100 {
        return Err(invalid("comments must be 0 to 100"));
    }
    let id = input.ticket_id;
    let answer = api.get(&format!("/tickets/{id}?include=users,groups,organizations"))?;
    let mut people = People::new();
    add_people(&mut people, answer.get("users"));
    let ticket = &answer["ticket"];
    let mut out = summary(api, ticket, &people);
    out.insert(
        "groupName".into(),
        name_of(answer.get("groups"), &ticket["group_id"]),
    );
    out.insert(
        "organizationName".into(),
        name_of(answer.get("organizations"), &ticket["organization_id"]),
    );
    let fields: Vec<Value> = list(ticket.get("custom_fields"))
        .iter()
        .filter(|field| !field["value"].is_null())
        .map(|field| json!({ "id": field["id"], "value": field["value"] }))
        .collect();
    out.insert("customFields".into(), Value::Array(fields));
    out.insert("dueAt".into(), ticket["due_at"].clone());
    out.insert("channel".into(), ticket["via"]["channel"].clone());
    out.insert(
        "satisfaction".into(),
        ticket["satisfaction_rating"]["score"].clone(),
    );
    let (comments, more) = if wanted == 0 {
        (Vec::new(), false)
    } else {
        let page = api.get(&format!(
            "/tickets/{id}/comments?sort_order=desc&per_page={wanted}&include=users"
        ))?;
        add_people(&mut people, page.get("users"));
        let comments = list(page.get("comments"))
            .iter()
            .rev()
            .map(|comment| comment_of(comment, &people))
            .collect();
        (comments, page["next_page"].is_string())
    };
    structured(&json!({ "ticket": out, "comments": comments, "moreComments": more }))
}

/// The `name` of the item in `items` with `id`, else null.
fn name_of(items: Option<&Value>, id: &Value) -> Value {
    list(items)
        .iter()
        .find(|item| !id.is_null() && item["id"] == *id)
        .map_or(Value::Null, |item| item["name"].clone())
}

/// A comment with its author named.
fn comment_of(comment: &Value, people: &People) -> Value {
    let attachments: Vec<Value> = list(comment.get("attachments"))
        .iter()
        .map(|file| {
            json!({
                "fileName": file["file_name"],
                "url": file["content_url"],
                "contentType": file["content_type"],
                "size": file["size"],
            })
        })
        .collect();
    let body = if comment["plain_body"].is_string() {
        &comment["plain_body"]
    } else {
        &comment["body"]
    };
    json!({
        "id": comment["id"],
        "author": person(&comment["author_id"], people),
        "public": comment["public"],
        "body": body,
        "createdAt": comment["created_at"],
        "channel": comment["via"]["channel"],
        "attachments": attachments,
    })
}

/// A custom field value as agents give it.
#[derive(Debug, Clone, Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Field {
    id: u64,
    value: Value,
}

/// createTicket's input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct Create {
    subject: String,
    body: String,
    requester_email: Option<String>,
    requester_name: Option<String>,
    #[serde(default)]
    internal: bool,
    status: Option<String>,
    priority: Option<String>,
    #[serde(rename = "type")]
    kind: Option<String>,
    tags: Option<Vec<String>>,
    assignee_email: Option<String>,
    group_id: Option<u64>,
    custom_fields: Option<Vec<Field>>,
    due_at: Option<String>,
    external_id: Option<String>,
}

/// Creates a ticket.
///
/// # Errors
///
/// [`Failure`] when the input is refused or Zendesk refuses the ticket.
pub(crate) fn create(api: &mut Api<'_>, input: &Create) -> Result<ToolResponse, Failure> {
    if input.subject.trim().is_empty() || input.body.trim().is_empty() {
        return Err(invalid("a ticket needs a subject and a body"));
    }
    let mut ticket = Map::new();
    ticket.insert("subject".into(), Value::from(input.subject.trim()));
    ticket.insert(
        "comment".into(),
        json!({ "body": input.body, "public": !input.internal }),
    );
    match (&input.requester_email, &input.requester_name) {
        (Some(email), Some(name)) => {
            ticket.insert("requester".into(), json!({ "email": email, "name": name }));
        }
        (Some(email), None) => {
            ticket.insert("requester".into(), Value::from(email.as_str()));
        }
        (None, Some(_)) => {
            return Err(invalid(
                "requesterName needs requesterEmail: the email finds or creates the requester",
            ));
        }
        (None, None) => {}
    }
    let fields = Fields {
        status: one_of("status", input.status.as_ref(), &NEW_STATUSES)?,
        priority: one_of("priority", input.priority.as_ref(), &PRIORITIES)?,
        kind: one_of("type", input.kind.as_ref(), &TYPES)?,
        due_at: due(input.due_at.as_deref())?,
    };
    fields.write(&mut ticket);
    insert(&mut ticket, "tags", input.tags.as_ref());
    insert(&mut ticket, "assignee_email", input.assignee_email.as_ref());
    insert(&mut ticket, "group_id", input.group_id.as_ref());
    insert(&mut ticket, "custom_fields", input.custom_fields.as_ref());
    insert(&mut ticket, "due_at", fields.due_at.as_ref());
    insert(&mut ticket, "external_id", input.external_id.as_ref());
    let (_, answer) = api.write(
        Method::Post,
        "/tickets",
        &json!({ "ticket": Value::Object(ticket) }),
    )?;
    let out = summary(api, &answer["ticket"], &People::new());
    structured(&json!({ "ticket": out }))
}

/// The checked status, priority, type and due date of a write.
struct Fields<'a> {
    status: Option<&'a str>,
    priority: Option<&'a str>,
    kind: Option<&'a str>,
    due_at: Option<String>,
}

impl Fields<'_> {
    /// Puts the status, priority and type into `ticket`.
    fn write(&self, ticket: &mut Map<String, Value>) {
        insert(ticket, "status", self.status.as_ref());
        insert(ticket, "priority", self.priority.as_ref());
        insert(ticket, "type", self.kind.as_ref());
    }
}

/// Puts `value` into `object` as `key` when there is one.
fn insert<T: serde::Serialize>(object: &mut Map<String, Value>, key: &str, value: Option<&T>) {
    if let Some(value) = value {
        object.insert(key.into(), serde_json::to_value(value).unwrap_or_default());
    }
}

/// A due date as Zendesk takes it, an ISO 8601 UTC date-time.
///
/// # Errors
///
/// [`Failure::Connector`] when `value` is no date.
fn due(value: Option<&str>) -> Result<Option<String>, Failure> {
    value
        .map(|value| {
            parse_time(value.trim()).map(iso).ok_or_else(|| {
                invalid(format!(
                    "dueAt {value:?} is not a date (2026-12-30) or an ISO 8601 date-time"
                ))
            })
        })
        .transpose()
}

/// updateTicket's input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct Update {
    ticket_id: u64,
    reply: Option<String>,
    note: Option<String>,
    #[serde(rename = "macro")]
    apply: Option<IdOrName>,
    status: Option<String>,
    priority: Option<String>,
    #[serde(rename = "type")]
    kind: Option<String>,
    subject: Option<String>,
    assignee_email: Option<String>,
    group_id: Option<u64>,
    tags: Option<Vec<String>>,
    add_tags: Option<Vec<String>>,
    remove_tags: Option<Vec<String>>,
    custom_fields: Option<Vec<Field>>,
    due_at: Option<String>,
}

/// Updates a ticket: a macro first, then the changes given, with a reply
/// or a note, in one `PUT`.
///
/// # Errors
///
/// [`Failure`] when the input is refused, the macro is not found or a
/// step fails.
pub(crate) fn update(api: &mut Api<'_>, input: &Update) -> Result<ToolResponse, Failure> {
    let fields = check_update(input)?;
    let id = input.ticket_id;
    let mut ticket = Map::new();
    let mut macro_out = Value::Null;
    if let Some(apply) = &input.apply {
        let (macro_id, title) = match apply.resolve() {
            Ok(macro_id) => (macro_id, None),
            Err(name) => {
                let path = Query::default()
                    .text("query", Some(&name))
                    .on("/macros/search");
                let found = api.get(&path)?;
                let (macro_id, title) = choose("macro", &name, list(found.get("macros")))?;
                (macro_id, Some(title))
            }
        };
        let result = api.get(&format!("/tickets/{id}/macros/{macro_id}/apply"))?;
        from_macro(&mut ticket, &result["result"]["ticket"]);
        ticket.insert("macro_id".into(), Value::from(macro_id));
        macro_out = match title {
            Some(title) => json!({ "id": macro_id, "title": title }),
            None => json!({ "id": macro_id }),
        };
    }
    insert(&mut ticket, "subject", input.subject.as_ref());
    fields.write(&mut ticket);
    if let Some(email) = &input.assignee_email {
        ticket.shift_remove("assignee_id");
        ticket.insert("assignee_email".into(), Value::from(email.as_str()));
    }
    insert(&mut ticket, "group_id", input.group_id.as_ref());
    insert(&mut ticket, "tags", input.tags.as_ref());
    if let Some(given) = &input.custom_fields {
        merge_fields(&mut ticket, given);
    }
    insert(&mut ticket, "due_at", fields.due_at.as_ref());
    for (text, public) in [(&input.reply, true), (&input.note, false)] {
        if let Some(text) = text {
            ticket.insert("comment".into(), json!({ "body": text, "public": public }));
        }
    }
    if input.add_tags.is_some() || input.remove_tags.is_some() {
        let current = api.get(&format!("/tickets/{id}"))?;
        let base = ticket
            .get("tags")
            .cloned()
            .unwrap_or_else(|| current["ticket"]["tags"].clone());
        let tags = retag(
            list(Some(&base)),
            input.add_tags.as_deref().unwrap_or_default(),
            input.remove_tags.as_deref().unwrap_or_default(),
        );
        ticket.insert("tags".into(), Value::from(tags));
        ticket.insert("safe_update".into(), Value::Bool(true));
        ticket.insert(
            "updated_stamp".into(),
            current["ticket"]["updated_at"].clone(),
        );
    }
    let comment = ticket.get("comment").map(|comment| {
        let body = comment.get("body").or_else(|| comment.get("html_body"));
        json!({ "public": comment["public"], "body": body })
    });
    let (_, answer) = api.write(
        Method::Put,
        &format!("/tickets/{id}"),
        &json!({ "ticket": Value::Object(ticket) }),
    )?;
    let mut out = Map::new();
    out.insert(
        "ticket".into(),
        Value::Object(summary(api, &answer["ticket"], &People::new())),
    );
    if let Some(comment) = comment {
        out.insert("comment".into(), comment);
    }
    if !macro_out.is_null() {
        out.insert("macro".into(), macro_out);
    }
    structured(&Value::Object(out))
}

/// updateTicket's checks, before anything is sent: something to change,
/// a reply or a note (not both), tags set or edited (not both), and the
/// status, priority, type and due date.
fn check_update(input: &Update) -> Result<Fields<'_>, Failure> {
    if input.reply.is_some() && input.note.is_some() {
        return Err(invalid(
            "give a reply or a note, not both: one update adds one comment",
        ));
    }
    if input.tags.is_some() && (input.add_tags.is_some() || input.remove_tags.is_some()) {
        return Err(invalid(
            "tags replaces every tag: give it, or addTags and removeTags, not both",
        ));
    }
    let fields = Fields {
        status: one_of("status", input.status.as_ref(), &STATUSES)?,
        priority: one_of("priority", input.priority.as_ref(), &PRIORITIES)?,
        kind: one_of("type", input.kind.as_ref(), &TYPES)?,
        due_at: due(input.due_at.as_deref())?,
    };
    let changes = input.reply.is_some()
        || input.note.is_some()
        || input.apply.is_some()
        || fields.status.is_some()
        || fields.priority.is_some()
        || fields.kind.is_some()
        || fields.due_at.is_some()
        || input.subject.is_some()
        || input.assignee_email.is_some()
        || input.group_id.is_some()
        || input.tags.is_some()
        || input.add_tags.is_some()
        || input.remove_tags.is_some()
        || input.custom_fields.is_some();
    if changes {
        Ok(fields)
    } else {
        Err(invalid(
            "nothing to change: give a reply, a note, a macro or a field to set",
        ))
    }
}

/// The ticket fields and comment a macro sets, from what applying it
/// answered.
fn from_macro(ticket: &mut Map<String, Value>, changed: &Value) {
    for key in [
        "subject",
        "status",
        "priority",
        "type",
        "assignee_id",
        "group_id",
        "tags",
    ] {
        if let Some(value) = changed.get(key) {
            ticket.insert(key.into(), value.clone());
        }
    }
    if let Some(fields) = changed
        .get("custom_fields")
        .or_else(|| changed.get("fields"))
    {
        ticket.insert("custom_fields".into(), fields.clone());
    }
    if let Some(comment) = changed.get("comment").and_then(Value::as_object) {
        let kept: Map<String, Value> = comment
            .iter()
            .filter(|(key, _)| matches!(key.as_str(), "body" | "html_body" | "public"))
            .map(|(key, value)| (key.clone(), value.clone()))
            .collect();
        ticket.insert("comment".into(), Value::Object(kept));
    }
}

/// The custom fields a macro set, with those `given` set over them.
fn merge_fields(ticket: &mut Map<String, Value>, given: &[Field]) {
    let mut merged: Vec<Value> = list(ticket.get("custom_fields"))
        .iter()
        .filter(|field| !given.iter().any(|mine| field["id"] == mine.id))
        .cloned()
        .collect();
    merged.extend(
        given
            .iter()
            .map(|field| json!({ "id": field.id, "value": field.value })),
    );
    ticket.insert("custom_fields".into(), Value::Array(merged));
}

/// `tags` without `remove`, then with `add` that are not there yet.
fn retag(tags: &[Value], add: &[String], remove: &[String]) -> Vec<String> {
    let mut out: Vec<String> = tags
        .iter()
        .filter_map(Value::as_str)
        .filter(|tag| !remove.iter().any(|gone| gone == tag))
        .map(str::to_owned)
        .collect();
    for tag in add {
        if !out.contains(tag) {
            out.push(tag.clone());
        }
    }
    out
}
