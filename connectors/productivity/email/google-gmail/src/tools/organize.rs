// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! `organizeEmail`: archive, trash, mark read, star or label messages and
//! threads by outcome, picked by id or by a search. Nothing here deletes
//! mail for good: the trash keeps it for 30 days.

use std::collections::HashSet;

use mesher_connectors_kit::{Failure, Transport, encode, fetch, structured};
use mesher_sdk::ToolResponse;
use mesher_sdk::http::Method;
use serde::{Deserialize, Serialize};

use crate::{Api, PROVIDER, invalid, send_empty, user};

/// The most ids one `messages.batchModify` takes.
const BATCH_IDS: usize = 1000;

/// The most labels one change adds or removes (`threads.modify`).
const MAX_LABELS: usize = 100;

/// How many messages a search page lists, the most the API gives.
const PAGE: u32 = 500;

/// How many pages of a search one call changes: 5000 messages.
const MAX_PAGES: usize = 10;

/// What to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
enum Action {
    Archive,
    MoveToInbox,
    Trash,
    Untrash,
    MarkRead,
    MarkUnread,
    Star,
    Unstar,
    AddLabels,
    RemoveLabels,
}

impl Action {
    /// The labels the action adds and removes: system labels, or the
    /// agent's for `addLabels` and `removeLabels`.
    fn labels(self, given: Vec<String>) -> Result<(Vec<String>, Vec<String>), Failure> {
        let system = |label: &str| vec![label.to_owned()];
        let custom = matches!(self, Self::AddLabels | Self::RemoveLabels);
        if custom && (given.is_empty() || given.len() > MAX_LABELS) {
            return Err(invalid(format!(
                "addLabels and removeLabels take 1 to {MAX_LABELS} labelIds"
            )));
        }
        if !custom && !given.is_empty() {
            return Err(invalid("labelIds go only with addLabels or removeLabels"));
        }
        Ok(match self {
            Self::Archive => (vec![], system("INBOX")),
            Self::MoveToInbox => (system("INBOX"), vec![]),
            Self::Trash => (system("TRASH"), vec![]),
            Self::Untrash => (vec![], system("TRASH")),
            Self::MarkRead => (vec![], system("UNREAD")),
            Self::MarkUnread => (system("UNREAD"), vec![]),
            Self::Star => (system("STARRED"), vec![]),
            Self::Unstar => (vec![], system("STARRED")),
            Self::AddLabels => (given, vec![]),
            Self::RemoveLabels => (vec![], given),
        })
    }
}

/// `organizeEmail`'s input.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct OrganizeEmail {
    user_id: Option<String>,
    action: Action,
    message_ids: Option<Vec<String>>,
    thread_ids: Option<Vec<String>>,
    query: Option<String>,
    label_ids: Option<Vec<String>>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Listed {
    #[serde(default)]
    messages: Vec<ListedMessage>,
    next_page_token: Option<String>,
}

#[derive(Debug, Deserialize)]
struct ListedMessage {
    id: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct BatchModify<'a> {
    ids: &'a [String],
    #[serde(skip_serializing_if = "<[String]>::is_empty")]
    add_label_ids: &'a [String],
    #[serde(skip_serializing_if = "<[String]>::is_empty")]
    remove_label_ids: &'a [String],
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct ModifyThread<'a> {
    #[serde(skip_serializing_if = "<[String]>::is_empty")]
    add_label_ids: &'a [String],
    #[serde(skip_serializing_if = "<[String]>::is_empty")]
    remove_label_ids: &'a [String],
}

/// `organizeEmail`'s answer.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct Organized {
    action: Action,
    messages_changed: usize,
    threads_changed: usize,
    /// The search matched more than one call changes: call again.
    more: bool,
}

/// Applies the action to the messages named, the threads named and the
/// messages a search finds (5000 at most per call).
pub fn organize_email(
    api: &Api,
    transport: &mut impl Transport,
    input: OrganizeEmail,
) -> Result<ToolResponse, Failure> {
    let (add, remove) = input.action.labels(input.label_ids.unwrap_or_default())?;
    let mut ids = input.message_ids.unwrap_or_default();
    let threads = input.thread_ids.unwrap_or_default();
    let query = input.query.filter(|query| !query.trim().is_empty());
    if ids.is_empty() && threads.is_empty() && query.is_none() {
        return Err(invalid("give messageIds, threadIds or a query"));
    }
    if ids.iter().chain(&threads).any(|id| id.trim().is_empty()) {
        return Err(invalid("messageIds and threadIds must not hold empty ids"));
    }
    let user = user(input.user_id.as_deref());
    let mut more = false;
    if let Some(query) = query {
        let mut seen: HashSet<String> = ids.iter().cloned().collect();
        let mut page_token = None;
        for page in 1..=MAX_PAGES {
            let listed: Listed = fetch(
                transport,
                PROVIDER,
                api.get(
                    user,
                    "messages",
                    [
                        ("q", Some(query.clone())),
                        ("maxResults", Some(PAGE.to_string())),
                        ("pageToken", page_token.take()),
                        // The list leaves the trash out unless asked.
                        (
                            "includeSpamTrash",
                            (input.action == Action::Untrash).then(|| "true".to_owned()),
                        ),
                    ],
                ),
            )?;
            for found in listed.messages {
                if seen.insert(found.id.clone()) {
                    ids.push(found.id);
                }
            }
            page_token = listed.next_page_token;
            if page_token.is_none() {
                break;
            }
            more = page == MAX_PAGES;
        }
    }
    for chunk in ids.chunks(BATCH_IDS) {
        send_empty(
            transport,
            api.send_json(
                Method::Post,
                user,
                "messages/batchModify",
                &BatchModify {
                    ids: chunk,
                    add_label_ids: &add,
                    remove_label_ids: &remove,
                },
            ),
        )?;
    }
    for thread in &threads {
        let _: serde_json::Value = fetch(
            transport,
            PROVIDER,
            api.send_json(
                Method::Post,
                user,
                &format!("threads/{}/modify", encode(thread.trim())),
                &ModifyThread {
                    add_label_ids: &add,
                    remove_label_ids: &remove,
                },
            ),
        )?;
    }
    structured(&Organized {
        action: input.action,
        messages_changed: ids.len(),
        threads_changed: threads.len(),
        more,
    })
}
