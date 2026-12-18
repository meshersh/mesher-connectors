// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! `getAttachment`: a file of a message, by its id or its name.

use mesher_connectors_kit::media::encode_base64;
use mesher_connectors_kit::{Failure, Transport, encode, fetch, structured};
use mesher_sdk::ToolResponse;
use serde::{Deserialize, Serialize};

use super::{get_message, id};
use crate::read::{Part, decode_data};
use crate::{Api, PROVIDER, api_error, user};

/// `getAttachment`'s input.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct GetAttachment {
    user_id: Option<String>,
    message_id: String,
    attachment_id: Option<String>,
    filename: Option<String>,
}

/// What `messages.attachments.get` answers.
#[derive(Debug, Deserialize)]
struct AttachmentBody {
    #[serde(default)]
    data: String,
}

/// `getAttachment`'s answer.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct Downloaded {
    message_id: String,
    filename: String,
    mime_type: String,
    size: usize,
    content_base64: String,
}

/// Downloads one attachment: the one `attachmentId` or `filename` names,
/// or the message's only one.
///
/// The API gives an attachment a new id each time the message is read, so
/// an `attachmentId` from an earlier answer is downloaded as it is, and its
/// name and type are found by its size when the id no longer matches.
pub fn get_attachment(
    api: &Api,
    transport: &mut impl Transport,
    input: &GetAttachment,
) -> Result<ToolResponse, Failure> {
    let message_id = id("messageId", &input.message_id)?;
    let user = user(input.user_id.as_deref());
    let message = get_message(api, transport, user, message_id, "full", &[])?;
    let found = message.payload.attachments();
    let wanted_id = input
        .attachment_id
        .as_deref()
        .map(str::trim)
        .filter(|wanted| !wanted.is_empty());
    let by_id = wanted_id.and_then(|wanted| {
        found
            .iter()
            .find(|part| part.body.attachment_id.as_deref() == Some(wanted))
    });
    let by_name = input.filename.as_deref().and_then(|wanted| {
        found
            .iter()
            .find(|part| part.filename == wanted)
            .or_else(|| {
                found
                    .iter()
                    .find(|part| part.filename.eq_ignore_ascii_case(wanted))
            })
    });
    let only = (found.len() == 1 && wanted_id.is_none() && input.filename.is_none())
        .then(|| found.first())
        .flatten();
    let (bytes, part) = match (by_id.or(by_name).or(only), wanted_id) {
        (Some(part), _) => (
            attachment_bytes(api, transport, user, message_id, part)?,
            Some(*part),
        ),
        (None, Some(wanted)) => {
            let bytes = download(api, transport, user, message_id, wanted)?;
            let size = u64::try_from(bytes.len()).unwrap_or(u64::MAX);
            let part = found.iter().find(|part| part.body.size == size).copied();
            (bytes, part)
        }
        (None, None) => return Err(api_error(not_found(message_id, &found, input))),
    };
    structured(&Downloaded {
        message_id: message_id.to_owned(),
        filename: part.map_or_else(|| "attachment".to_owned(), |part| part.filename.clone()),
        mime_type: part.map_or_else(
            || "application/octet-stream".to_owned(),
            |part| part.mime_type.clone(),
        ),
        size: bytes.len(),
        content_base64: encode_base64(&bytes),
    })
}

/// Why no attachment was picked, naming those there are.
fn not_found(message_id: &str, found: &[&Part], input: &GetAttachment) -> String {
    if found.is_empty() {
        return format!("message {message_id} has no attachments");
    }
    let names: Vec<&str> = found.iter().map(|part| part.filename.as_str()).collect();
    match &input.filename {
        Some(wanted) => format!(
            "message {message_id} has no attachment named {wanted}; it has: {}",
            names.join(", ")
        ),
        None => format!(
            "message {message_id} has {} attachments ({}): name one with filename",
            found.len(),
            names.join(", ")
        ),
    }
}

/// The bytes of attachment `part` of message `message_id`: inline, or
/// downloaded by its id.
pub fn attachment_bytes(
    api: &Api,
    transport: &mut impl Transport,
    user: &str,
    message_id: &str,
    part: &Part,
) -> Result<Vec<u8>, Failure> {
    match &part.body.attachment_id {
        Some(attachment_id) => download(api, transport, user, message_id, attachment_id),
        None => Ok(decode_data(part.body.data.as_deref().unwrap_or_default())),
    }
}

fn download(
    api: &Api,
    transport: &mut impl Transport,
    user: &str,
    message_id: &str,
    attachment_id: &str,
) -> Result<Vec<u8>, Failure> {
    let body: AttachmentBody = fetch(
        transport,
        PROVIDER,
        api.get(
            user,
            &format!(
                "messages/{}/attachments/{}",
                encode(message_id),
                encode(attachment_id)
            ),
            [],
        ),
    )?;
    Ok(decode_data(&body.data))
}
