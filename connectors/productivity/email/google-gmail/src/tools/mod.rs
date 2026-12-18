// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! The tools, and what several of them share: attachments from the agent,
//! reading a message, threading a reply and sending a built message.

use mesher_connectors_kit::media::decode_base64;
use mesher_connectors_kit::{Failure, Transport, encode, fetch, header_value};
use mesher_sdk::http::Method;
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::mime::{self, Address, File};
use crate::read::{Message, decode_data};
use crate::{Api, PROVIDER, invalid};

pub mod attachments;
pub mod drafts;
pub mod labels;
pub mod organize;
pub mod search;
pub mod send;

/// A file the agent attaches.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AttachmentInput {
    filename: String,
    mime_type: Option<String>,
    content_base64: String,
}

/// The files of `attachment` and then `attachments`, decoded and checked.
///
/// # Errors
///
/// [`Failure::Connector`] for content that is not base64 or a file name
/// or type the message cannot carry.
pub fn files(
    attachment: Option<AttachmentInput>,
    attachments: Option<Vec<AttachmentInput>>,
) -> Result<Vec<File>, Failure> {
    let mut named: Vec<(String, AttachmentInput)> = Vec::new();
    named.extend(attachment.map(|one| ("attachment".to_owned(), one)));
    named.extend(
        attachments
            .unwrap_or_default()
            .into_iter()
            .enumerate()
            .map(|(n, one)| (format!("attachments[{n}]"), one)),
    );
    named
        .into_iter()
        .map(|(field, input)| {
            let bytes = decode_base64(&format!("{field}.contentBase64"), &input.content_base64)
                .or_else(|err| {
                    // The base64url `getAttachment` gave in older answers
                    // and other tools send.
                    let data: String = input
                        .content_base64
                        .chars()
                        .filter(|c| !c.is_ascii_whitespace())
                        .collect();
                    let bytes = decode_data(&data);
                    if bytes.is_empty() && !data.is_empty() {
                        Err(err)
                    } else {
                        Ok(bytes)
                    }
                })?;
            Ok(mime::file(
                &field,
                &input.filename,
                input.mime_type.as_deref(),
                bytes,
            )?)
        })
        .collect()
}

/// A message sent: what the API answers `messages.send` and `drafts.send`
/// with, as the tools return it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Sent {
    pub id: String,
    pub thread_id: String,
    #[serde(default)]
    pub label_ids: Vec<String>,
}

/// Reads message `id` in `format` (`full`, or `metadata` with `headers`).
pub fn get_message(
    api: &Api,
    transport: &mut impl Transport,
    user: &str,
    id: &str,
    format: &str,
    headers: &[&str],
) -> Result<Message, Failure> {
    let mut query = vec![("format", Some(format.to_owned()))];
    query.extend(
        headers
            .iter()
            .map(|header| ("metadataHeaders", Some((*header).to_owned()))),
    );
    fetch(
        transport,
        PROVIDER,
        api.get(user, &format!("messages/{}", encode(id)), query),
    )
}

/// Sends `raw` with `messages.send`, in `thread_id` when it answers one.
pub fn send_raw(
    api: &Api,
    transport: &mut impl Transport,
    user: &str,
    raw: &str,
    thread_id: Option<&str>,
) -> Result<Sent, Failure> {
    let metadata = match thread_id {
        Some(thread) => json!({ "threadId": thread }),
        None => json!({}),
    };
    fetch(
        transport,
        PROVIDER,
        api.upload(Method::Post, user, "messages/send", &metadata, raw),
    )
}

/// What a reply to a message takes from it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reply {
    /// Who the reply goes to: the `Reply-To`, else the sender; the
    /// original recipients when the user sent the message.
    pub to: Vec<Address>,
    /// Everyone else on the message, for a reply to all.
    pub others: Vec<Address>,
    pub subject: String,
    pub in_reply_to: Option<String>,
    pub references: Option<String>,
    pub thread_id: String,
}

/// The headers a reply reads.
const REPLY_HEADERS: [&str; 8] = [
    "From",
    "Reply-To",
    "To",
    "Cc",
    "Subject",
    "Message-ID",
    "References",
    "In-Reply-To",
];

/// Reads message `id` and works out how to answer it.
pub fn reply_to(
    api: &Api,
    transport: &mut impl Transport,
    user: &str,
    id: &str,
) -> Result<Reply, Failure> {
    let message = get_message(api, transport, user, id, "metadata", &REPLY_HEADERS)?;
    Ok(reply_of(&message))
}

/// How to answer `message`: threading headers per RFC 5322 3.6.4, a `Re:`
/// subject, and who to address.
fn reply_of(message: &Message) -> Reply {
    let sent_by_user = message.label_ids.iter().any(|label| label == "SENT");
    let reply_to = message.header("Reply-To");
    let from = if reply_to.trim().is_empty() {
        message.header("From")
    } else {
        reply_to
    };
    let to_header = mime::header_addresses(message.header("To"));
    let cc_header = mime::header_addresses(message.header("Cc"));
    let (to, others) = if sent_by_user {
        (to_header, cc_header)
    } else {
        let mut others = to_header;
        others.extend(cc_header);
        (mime::header_addresses(from), others)
    };
    let message_id = header_value(message.header("Message-ID").trim());
    let earlier = match message.header("References").trim() {
        "" => message.header("In-Reply-To").trim(),
        references => references,
    };
    let earlier = header_value(earlier);
    let references = [earlier.as_str(), message_id.as_str()]
        .into_iter()
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    Reply {
        to,
        others,
        subject: prefixed("Re:", message.header("Subject")),
        in_reply_to: Some(message_id).filter(|id| !id.is_empty()),
        references: Some(references).filter(|ids| !ids.is_empty()),
        thread_id: message.thread_id.clone(),
    }
}

/// `subject` with `prefix` in front, unless it starts with it already.
pub fn prefixed(prefix: &str, subject: &str) -> String {
    let subject = header_value(subject.trim());
    if subject
        .get(..prefix.len())
        .is_some_and(|start| start.eq_ignore_ascii_case(prefix))
    {
        subject
    } else {
        format!("{prefix} {subject}")
    }
}

/// `list` without addresses in `seen`, nor twice, compared without case.
pub fn without(list: Vec<Address>, seen: &[&str]) -> Vec<Address> {
    let mut kept: Vec<Address> = Vec::new();
    for address in list {
        let email = address.email.to_ascii_lowercase();
        let known = seen.iter().any(|other| other.eq_ignore_ascii_case(&email))
            || kept
                .iter()
                .any(|other| other.email.eq_ignore_ascii_case(&email));
        if !known {
            kept.push(address);
        }
    }
    kept
}

/// The addresses of the optional list input `field`, checked.
pub fn list(field: &str, given: Option<&[String]>) -> Result<Vec<Address>, Failure> {
    Ok(mime::addresses(field, given.unwrap_or_default())?)
}

/// A required, non-blank id input such as `messageId`.
pub fn id<'a>(field: &str, value: &'a str) -> Result<&'a str, Failure> {
    let value = value.trim();
    if value.is_empty() {
        Err(invalid(format!("{field} must not be empty")))
    } else {
        Ok(value)
    }
}
