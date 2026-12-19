// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! Bringing conversations from a help desk Zendesk QA has no integration
//! for, through the custom integration the token belongs to: importing
//! users and tickets (with their comments), reading an imported ticket,
//! and deleting imported tickets.

use std::collections::HashSet;

use mesher_connectors_kit::{Failure, Transport, encode, structured};
use mesher_sdk::ToolResponse;
use mesher_sdk::http::Method;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::Api;
use crate::qa::{answer, decode, invalid, timestamp};

/// The most tickets (or users) one import request takes.
const BATCH: usize = 100;

/// The most tickets one call imports, in batches of [`BATCH`].
const MAX_TICKETS: usize = 500;

/// The most users one call imports, in batches of [`BATCH`].
const MAX_USERS: usize = 1000;

/// The most comments a ticket takes.
const MAX_COMMENTS: usize = 5000;

/// The path of imported tickets.
const TICKETS: &str = "/import/tickets";

/// One comment of an imported ticket, in the API's names.
#[derive(Debug, Deserialize, Serialize)]
#[expect(clippy::struct_field_names, reason = "the API names the text comment")]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Comment {
    id: String,
    comment: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    author_email: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    author_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    author_is_not_client: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    public: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    created: Option<String>,
}

/// One ticket to import, in the API's names.
#[derive(Debug, Deserialize, Serialize)]
#[expect(
    clippy::struct_field_names,
    reason = "the API names the custom fields ticketFields"
)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Ticket {
    id: String,
    subject: String,
    assignee_email: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    assignee_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    customer_email: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    customer_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    description: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    status: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    created: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    updated: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    tags: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    ticket_fields: Option<Vec<Value>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    comments: Option<Vec<Comment>>,
}

/// One user to import.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct User {
    email: String,
    #[serde(default)]
    name: Option<String>,
}

/// `importTickets`'s input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct ImportInput {
    #[serde(default)]
    users: Vec<User>,
    #[serde(default)]
    tickets: Vec<Ticket>,
}

/// `importTickets`'s answer.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct Report {
    imported_users: usize,
    imported_tickets: usize,
    ticket_ids: Vec<String>,
    requests: usize,
}

/// `importTickets`: imports the users, then the tickets, in batches of 100.
pub fn import_tickets(
    api: &Api,
    transport: &mut impl Transport,
    input: &ImportInput,
) -> Result<ToolResponse, Failure> {
    check_import(input)?;
    let mut requests = 0;
    for batch in input.users.chunks(BATCH) {
        let data: Vec<Value> = batch
            .iter()
            .map(|user| {
                let mut out = json!({ "userEmail": user.email.trim() });
                if let Some(name) = &user.name {
                    out["userName"] = json!(name);
                }
                out
            })
            .collect();
        answer(
            transport,
            api.send(Method::Post, "/import/users", &json!({ "data": data })),
        )?;
        requests += 1;
    }
    for batch in input.tickets.chunks(BATCH) {
        answer(
            transport,
            api.send(Method::Post, TICKETS, &json!({ "data": batch })),
        )?;
        requests += 1;
    }
    structured(&Report {
        imported_users: input.users.len(),
        imported_tickets: input.tickets.len(),
        ticket_ids: input
            .tickets
            .iter()
            .map(|ticket| ticket.id.clone())
            .collect(),
        requests,
    })
}

/// Refuses an import the API would refuse.
///
/// # Errors
///
/// [`Failure::Connector`] saying what is wrong.
fn check_import(input: &ImportInput) -> Result<(), Failure> {
    if input.users.is_empty() && input.tickets.is_empty() {
        return Err(invalid("give tickets, users or both to import"));
    }
    if input.tickets.len() > MAX_TICKETS {
        return Err(invalid(format!(
            "at most {MAX_TICKETS} tickets per call: split the import"
        )));
    }
    if input.users.len() > MAX_USERS {
        return Err(invalid(format!(
            "at most {MAX_USERS} users per call: split the import"
        )));
    }
    for (at, user) in input.users.iter().enumerate() {
        if !user.email.contains('@') {
            return Err(invalid(format!("users[{at}].email is not an email")));
        }
    }
    let mut seen = HashSet::new();
    for (at, ticket) in input.tickets.iter().enumerate() {
        let wrong = |what: &str| invalid(format!("tickets[{at}] ({:?}): {what}", ticket.id));
        if ticket.id.trim().is_empty() {
            return Err(invalid(format!("tickets[{at}].id is empty")));
        }
        if !seen.insert(ticket.id.as_str()) {
            return Err(wrong("the id comes twice; each ticket's id is its own"));
        }
        if ticket.subject.trim().is_empty() {
            return Err(wrong("subject is empty"));
        }
        if !ticket.assignee_email.contains('@') {
            return Err(wrong("assigneeEmail is not an email"));
        }
        for (field, value) in [("created", &ticket.created), ("updated", &ticket.updated)] {
            check_time(&format!("tickets[{at}].{field}"), value.as_deref())?;
        }
        let comments = ticket.comments.as_deref().unwrap_or_default();
        if comments.len() > MAX_COMMENTS {
            return Err(wrong(&format!(
                "at most {MAX_COMMENTS} comments per ticket"
            )));
        }
        for (n, comment) in comments.iter().enumerate() {
            if comment.id.trim().is_empty() || comment.comment.trim().is_empty() {
                return Err(wrong(&format!("comments[{n}] needs an id and a comment")));
            }
            check_time(
                &format!("tickets[{at}].comments[{n}].created"),
                comment.created.as_deref(),
            )?;
        }
    }
    Ok(())
}

/// Refuses a timestamp that is not RFC 3339 with a time.
fn check_time(field: &str, value: Option<&str>) -> Result<(), Failure> {
    match value {
        Some(text) if text.trim().len() <= 10 => Err(invalid(format!(
            "{field} {text:?} needs a time: an RFC 3339 timestamp such as 2026-12-01T09:00:00Z"
        ))),
        Some(text) => timestamp(field, text, false).map(|_| ()),
        None => Ok(()),
    }
}

/// `getImportedTicket`'s input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct GetInput {
    external_id: String,
}

/// `getImportedTicket`: an imported ticket with its comments, by the id it
/// was imported with.
pub fn get_imported_ticket(
    api: &Api,
    transport: &mut impl Transport,
    input: &GetInput,
) -> Result<ToolResponse, Failure> {
    let id = input.external_id.trim();
    if id.is_empty() {
        return Err(invalid("externalId is empty"));
    }
    let response = answer(transport, api.get(&format!("{TICKETS}/{}", encode(id))))?;
    let body = decode(&response)?;
    let ticket = body.get("data").filter(|data| data.is_object());
    let mut out = json!({ "externalId": id, "found": ticket.is_some() });
    if let Some(ticket) = ticket {
        out["ticket"] = ticket.clone();
    }
    structured(&out)
}

/// `deleteImportedTickets`'s input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct DeleteInput {
    external_ids: Vec<String>,
}

/// `deleteImportedTickets`: deletes imported tickets, with their reviews,
/// by the ids they were imported with.
pub fn delete_imported_tickets(
    api: &Api,
    transport: &mut impl Transport,
    input: &DeleteInput,
) -> Result<ToolResponse, Failure> {
    let ids: Vec<&str> = input.external_ids.iter().map(|id| id.trim()).collect();
    if ids.is_empty() || ids.len() > BATCH {
        return Err(invalid(format!("externalIds takes 1 to {BATCH} ids")));
    }
    if ids.iter().any(|id| id.is_empty()) {
        return Err(invalid("externalIds holds an empty id"));
    }
    answer(
        transport,
        api.send(
            Method::Delete,
            TICKETS,
            &json!({ "ticketExternalIds": ids }),
        ),
    )?;
    structured(&json!({ "deleted": ids, "count": ids.len() }))
}
