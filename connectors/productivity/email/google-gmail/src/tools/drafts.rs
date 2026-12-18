// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! `saveDraft`, `sendDraft` and `discardDraft`: mail the user reviews
//! before it goes.

use mesher_connectors_kit::{Failure, Transport, encode, fetch, structured};
use mesher_sdk::ToolResponse;
use mesher_sdk::http::Method;
use serde::{Deserialize, Serialize};
use serde_json::json;

use super::{AttachmentInput, Sent, files, id, list, reply_to};
use crate::mime::{self, Mail};
use crate::{Api, PROVIDER, send_empty, user};

/// `saveDraft`'s input.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SaveDraft {
    user_id: Option<String>,
    draft_id: Option<String>,
    in_reply_to_message_id: Option<String>,
    to: Option<Vec<String>>,
    cc: Option<Vec<String>>,
    bcc: Option<Vec<String>>,
    subject: Option<String>,
    body: Option<String>,
    html_body: Option<String>,
    attachment: Option<AttachmentInput>,
    attachments: Option<Vec<AttachmentInput>>,
}

/// A draft as the API answers it.
#[derive(Debug, Deserialize)]
struct Draft {
    id: String,
    message: Sent,
}

/// `saveDraft`'s answer.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
#[expect(clippy::struct_field_names, reason = "the answer names the three ids")]
struct Saved {
    draft_id: String,
    message_id: String,
    thread_id: String,
}

/// Creates a draft, or replaces the content of draft `draftId`. With
/// `inReplyToMessageId` it is a reply in that message's thread, addressed
/// to its sender and with its `Re:` subject unless `to` or `subject` say
/// otherwise.
pub fn save_draft(
    api: &Api,
    transport: &mut impl Transport,
    input: SaveDraft,
) -> Result<ToolResponse, Failure> {
    let draft_id = input
        .draft_id
        .as_deref()
        .map(|draft| id("draftId", draft))
        .transpose()?;
    let mut to = list("to", input.to.as_deref())?;
    let cc = list("cc", input.cc.as_deref())?;
    let bcc = list("bcc", input.bcc.as_deref())?;
    let mut subject = input.subject.unwrap_or_default();
    mime::header_text("subject", &subject)?;
    let files = files(input.attachment, input.attachments)?;
    let user = user(input.user_id.as_deref());
    let mut mail = Mail::default();
    let mut thread_id = None;
    if let Some(original) = input.in_reply_to_message_id.as_deref() {
        let reply = reply_to(api, transport, user, id("inReplyToMessageId", original)?)?;
        if input.to.is_none() {
            to = reply.to;
        }
        if subject.is_empty() {
            subject = reply.subject;
        }
        mail.in_reply_to = reply.in_reply_to;
        mail.references = reply.references;
        thread_id = Some(reply.thread_id);
    }
    let raw = mime::build(&Mail {
        to,
        cc,
        bcc,
        subject,
        text: input.body.unwrap_or_default(),
        html: input.html_body,
        files,
        ..mail
    })?;
    let message = match thread_id {
        Some(thread) => json!({ "threadId": thread }),
        None => json!({}),
    };
    let request = match draft_id {
        Some(draft) => api.upload(
            Method::Put,
            user,
            &format!("drafts/{}", encode(draft)),
            &json!({ "id": draft, "message": message }),
            &raw,
        ),
        None => api.upload(
            Method::Post,
            user,
            "drafts",
            &json!({ "message": message }),
            &raw,
        ),
    };
    let draft: Draft = fetch(transport, PROVIDER, request)?;
    structured(&Saved {
        draft_id: draft.id,
        message_id: draft.message.id,
        thread_id: draft.message.thread_id,
    })
}

/// `sendDraft`'s input.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SendDraft {
    user_id: Option<String>,
    draft_id: String,
}

/// Sends a draft as it is saved.
pub fn send_draft(
    api: &Api,
    transport: &mut impl Transport,
    input: &SendDraft,
) -> Result<ToolResponse, Failure> {
    let draft_id = id("draftId", &input.draft_id)?;
    let sent: Sent = fetch(
        transport,
        PROVIDER,
        api.send_json(
            Method::Post,
            user(input.user_id.as_deref()),
            "drafts/send",
            &json!({ "id": draft_id }),
        ),
    )?;
    structured(&sent)
}

/// `discardDraft`'s input.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DiscardDraft {
    user_id: Option<String>,
    draft_id: String,
}

/// `discardDraft`'s answer.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct Discarded {
    draft_id: String,
    discarded: bool,
}

/// Deletes a draft for good (not to the trash).
pub fn discard_draft(
    api: &Api,
    transport: &mut impl Transport,
    input: &DiscardDraft,
) -> Result<ToolResponse, Failure> {
    let draft_id = id("draftId", &input.draft_id)?;
    send_empty(
        transport,
        api.delete(
            user(input.user_id.as_deref()),
            &format!("drafts/{}", encode(draft_id)),
        ),
    )?;
    structured(&Discarded {
        draft_id: draft_id.to_owned(),
        discarded: true,
    })
}
