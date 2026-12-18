// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! `searchEmails` and `readThread`: whole messages in one call, not the
//! list-then-get round trips of the API.

use mesher_connectors_kit::{Failure, Transport, encode, fetch, structured};
use mesher_sdk::ToolResponse;
use serde::{Deserialize, Serialize};

use super::{get_message, id};
use crate::read::{Email, Message, email};
use crate::{Api, PROVIDER, invalid, user};

/// How many messages `searchEmails` returns unless asked, and at most.
const DEFAULT_RESULTS: u32 = 10;
const MAX_RESULTS: u32 = 50;

/// `searchEmails`' input.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SearchEmails {
    user_id: Option<String>,
    query: String,
    max_results: Option<u32>,
    page_token: Option<String>,
    include_html: Option<bool>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Listed {
    #[serde(default)]
    messages: Vec<ListedMessage>,
    next_page_token: Option<String>,
    #[serde(default)]
    result_size_estimate: u64,
}

#[derive(Debug, Deserialize)]
struct ListedMessage {
    id: String,
}

/// `searchEmails`' answer.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct Found {
    messages: Vec<Email>,
    #[serde(skip_serializing_if = "Option::is_none")]
    next_page_token: Option<String>,
    result_size_estimate: u64,
}

/// Searches with Gmail's query syntax and reads every message found.
pub fn search_emails(
    api: &Api,
    transport: &mut impl Transport,
    input: &SearchEmails,
) -> Result<ToolResponse, Failure> {
    let max = input.max_results.unwrap_or(DEFAULT_RESULTS);
    if !(1..=MAX_RESULTS).contains(&max) {
        return Err(invalid(format!(
            "maxResults must be between 1 and {MAX_RESULTS}"
        )));
    }
    let user = user(input.user_id.as_deref());
    let listed: Listed = fetch(
        transport,
        PROVIDER,
        api.get(
            user,
            "messages",
            [
                ("q", Some(input.query.clone())),
                ("maxResults", Some(max.to_string())),
                ("pageToken", input.page_token.clone()),
            ],
        ),
    )?;
    let include_html = input.include_html.unwrap_or(false);
    let mut messages = Vec::with_capacity(listed.messages.len());
    for found in &listed.messages {
        let message = get_message(api, transport, user, &found.id, "full", &[])?;
        messages.push(email(&message, include_html));
    }
    structured(&Found {
        messages,
        next_page_token: listed.next_page_token,
        result_size_estimate: listed.result_size_estimate,
    })
}

/// `readThread`'s input.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ReadThread {
    user_id: Option<String>,
    thread_id: String,
    include_html: Option<bool>,
}

#[derive(Debug, Deserialize)]
struct Thread {
    id: String,
    #[serde(default)]
    messages: Vec<Message>,
}

/// `readThread`'s answer.
#[derive(Debug, Serialize)]
struct Conversation {
    id: String,
    subject: String,
    messages: Vec<Email>,
}

/// Reads a whole conversation, oldest message first.
pub fn read_thread(
    api: &Api,
    transport: &mut impl Transport,
    input: &ReadThread,
) -> Result<ToolResponse, Failure> {
    let thread_id = id("threadId", &input.thread_id)?;
    let thread: Thread = fetch(
        transport,
        PROVIDER,
        api.get(
            user(input.user_id.as_deref()),
            &format!("threads/{}", encode(thread_id)),
            [("format", Some("full".to_owned()))],
        ),
    )?;
    let include_html = input.include_html.unwrap_or(false);
    let messages: Vec<Email> = thread
        .messages
        .iter()
        .map(|message| email(message, include_html))
        .collect();
    structured(&Conversation {
        id: thread.id,
        subject: messages
            .first()
            .map_or_else(String::new, |first| first.subject.clone()),
        messages,
    })
}
