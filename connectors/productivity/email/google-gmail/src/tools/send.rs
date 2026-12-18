// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! `sendEmail`, `replyToEmail` and `forwardEmail`: the connector builds the
//! message, threads a reply and carries a forward's attachments.

use std::fmt::Write as _;

use mesher_connectors_kit::{Failure, Transport, fetch, structured};
use mesher_sdk::ToolResponse;
use serde::Deserialize;

use super::attachments::attachment_bytes;
use super::labels::Profile;
use super::{AttachmentInput, files, get_message, id, list, prefixed, reply_to, send_raw, without};
use crate::mime::{self, Address, Mail};
use crate::read::email;
use crate::{Api, PROVIDER, api_error, invalid, user};

/// `sendEmail`'s input.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SendEmail {
    user_id: Option<String>,
    to: Vec<String>,
    cc: Option<Vec<String>>,
    bcc: Option<Vec<String>>,
    subject: String,
    body: String,
    html_body: Option<String>,
    attachment: Option<AttachmentInput>,
    attachments: Option<Vec<AttachmentInput>>,
}

/// The `to`, `cc` and `bcc` of a message.
type Recipients = (Vec<Address>, Vec<Address>, Vec<Address>);

/// The recipients `to`, `cc` and `bcc`, checked; at least one.
fn recipients(
    to: &[String],
    cc: Option<&[String]>,
    bcc: Option<&[String]>,
) -> Result<Recipients, Failure> {
    let to = mime::addresses("to", to)?;
    let cc = list("cc", cc)?;
    let bcc = list("bcc", bcc)?;
    if to.is_empty() && cc.is_empty() && bcc.is_empty() {
        return Err(invalid("give at least one recipient in to, cc or bcc"));
    }
    Ok((to, cc, bcc))
}

/// Sends a new message.
pub fn send_email(
    api: &Api,
    transport: &mut impl Transport,
    input: SendEmail,
) -> Result<ToolResponse, Failure> {
    let (to, cc, bcc) = recipients(&input.to, input.cc.as_deref(), input.bcc.as_deref())?;
    mime::header_text("subject", &input.subject)?;
    let raw = mime::build(&Mail {
        to,
        cc,
        bcc,
        subject: input.subject,
        text: input.body,
        html: input.html_body,
        files: files(input.attachment, input.attachments)?,
        ..Mail::default()
    })?;
    let sent = send_raw(api, transport, user(input.user_id.as_deref()), &raw, None)?;
    structured(&sent)
}

/// `replyToEmail`'s input.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ReplyToEmail {
    user_id: Option<String>,
    message_id: String,
    body: String,
    html_body: Option<String>,
    reply_all: Option<bool>,
    cc: Option<Vec<String>>,
    bcc: Option<Vec<String>>,
    attachment: Option<AttachmentInput>,
    attachments: Option<Vec<AttachmentInput>>,
}

/// Replies to a message, in its thread: to its sender (or `Reply-To`), and
/// with `replyAll` to everyone else on it too.
pub fn reply_to_email(
    api: &Api,
    transport: &mut impl Transport,
    input: ReplyToEmail,
) -> Result<ToolResponse, Failure> {
    let message_id = id("messageId", &input.message_id)?;
    let extra_cc = list("cc", input.cc.as_deref())?;
    let bcc = list("bcc", input.bcc.as_deref())?;
    let files = files(input.attachment, input.attachments)?;
    let user = user(input.user_id.as_deref());
    let reply = reply_to(api, transport, user, message_id)?;
    let (to, cc) = if input.reply_all.unwrap_or(false) {
        let profile: Profile = fetch(transport, PROVIDER, api.get(user, "profile", []))?;
        let me = profile.email_address.as_str();
        let to = match without(reply.to.clone(), &[me]) {
            to if to.is_empty() => reply.to,
            to => to,
        };
        let mut seen: Vec<&str> = to.iter().map(|address| address.email.as_str()).collect();
        seen.push(me);
        let mut cc = reply.others;
        cc.extend(extra_cc);
        let cc = without(cc, &seen);
        (to, cc)
    } else {
        (reply.to, extra_cc)
    };
    if to.is_empty() {
        return Err(api_error(format!(
            "message {message_id} names no sender or recipient to reply to: use sendEmail"
        )));
    }
    let raw = mime::build(&Mail {
        to,
        cc,
        bcc,
        subject: reply.subject,
        text: input.body,
        html: input.html_body,
        files,
        in_reply_to: reply.in_reply_to,
        references: reply.references,
    })?;
    let sent = send_raw(api, transport, user, &raw, Some(&reply.thread_id))?;
    structured(&sent)
}

/// `forwardEmail`'s input.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ForwardEmail {
    user_id: Option<String>,
    message_id: String,
    to: Vec<String>,
    cc: Option<Vec<String>>,
    bcc: Option<Vec<String>>,
    body: Option<String>,
    include_attachments: Option<bool>,
}

/// Forwards a message with a note above it: its headers, its text and
/// HTML, and its attachments unless told not to.
pub fn forward_email(
    api: &Api,
    transport: &mut impl Transport,
    input: ForwardEmail,
) -> Result<ToolResponse, Failure> {
    let message_id = id("messageId", &input.message_id)?;
    let (to, cc, bcc) = recipients(&input.to, input.cc.as_deref(), input.bcc.as_deref())?;
    let user = user(input.user_id.as_deref());
    let message = get_message(api, transport, user, message_id, "full", &[])?;
    let original = email(&message, true);
    let mut quoted = vec![
        ("From", original.from.as_str()),
        ("Date", original.date.as_str()),
        ("Subject", original.subject.as_str()),
        ("To", original.to.as_str()),
    ];
    if !original.cc.is_empty() {
        quoted.push(("Cc", original.cc.as_str()));
    }
    let note = input.body.unwrap_or_default();
    let mut text = String::new();
    let mut html = String::new();
    if !note.is_empty() {
        text = format!("{note}\n\n");
        html = format!("<div>{}</div><br>", escape(&note).replace('\n', "<br>"));
    }
    text.push_str("---------- Forwarded message ---------\n");
    html.push_str("<div>---------- Forwarded message ---------<br>");
    for (name, value) in quoted {
        let _ = writeln!(text, "{name}: {value}");
        let _ = write!(html, "{name}: {}<br>", escape(value));
    }
    text.push('\n');
    text.push_str(&original.body_text);
    html.push_str("</div><br>");
    let mut attached = Vec::new();
    if input.include_attachments.unwrap_or(true) {
        for part in message.payload.attachments() {
            let bytes = attachment_bytes(api, transport, user, message_id, part)?;
            attached.push(mime::file(
                "a forwarded attachment",
                &part.filename,
                Some(&part.mime_type),
                bytes,
            )?);
        }
    }
    let subject = if original.subject.to_ascii_lowercase().starts_with("fw:") {
        original.subject.clone()
    } else {
        prefixed("Fwd:", &original.subject)
    };
    let raw = mime::build(&Mail {
        to,
        cc,
        bcc,
        subject,
        text,
        html: original.body_html.map(|body| format!("{html}{body}")),
        files: attached,
        ..Mail::default()
    })?;
    let sent = send_raw(api, transport, user, &raw, None)?;
    structured(&sent)
}

/// `text` safe inside HTML.
fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}
