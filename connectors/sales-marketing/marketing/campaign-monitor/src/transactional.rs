// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! Transactional email: a smart email (a template designed in Campaign
//! Monitor, with its data) or a classic email (subject and HTML or text)
//! sent, and smart emails, classic groups, delivery statistics and recent
//! messages read.
//!
//! These routes have no `.json` suffix and speak only JSON.

use mesher_connectors_kit::{Failure, Transport, encode, structured, with_query};
use mesher_sdk::ToolResponse;
use mesher_sdk::http::Method;
use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::Api;
use crate::cm::{date, email, fetch, invalid, required, set};
use crate::subscribers::Consent;

/// The most recipients (to, cc and bcc) one send takes.
const MAX_RECIPIENTS: usize = 25;

/// The most messages the timeline gives at once.
const MAX_MESSAGES: u32 = 200;

/// The largest `data` a smart email takes, in bytes (100 KB).
const MAX_DATA_BYTES: usize = 100 * 1024;

/// A file sent with an email.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Attachment {
    name: String,
    #[serde(rename = "type")]
    mime: String,
    content: String,
}

/// The input of `sendTransactionalEmail`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct SendEmail {
    smart_email_id: Option<String>,
    client_id: Option<String>,
    to: Vec<String>,
    #[serde(default)]
    cc: Vec<String>,
    #[serde(default)]
    bcc: Vec<String>,
    consent_to_track: Consent,
    data: Option<Map<String, Value>>,
    #[serde(default)]
    add_recipients_to_list: bool,
    subject: Option<String>,
    from: Option<String>,
    reply_to: Option<String>,
    html: Option<String>,
    text: Option<String>,
    group: Option<String>,
    track_opens: Option<bool>,
    track_clicks: Option<bool>,
    inline_css: Option<bool>,
    #[serde(default)]
    attachments: Vec<Attachment>,
}

impl SendEmail {
    /// Whether a classic email's own field is given.
    fn classic_fields(&self) -> bool {
        self.subject.is_some()
            || self.from.is_some()
            || self.reply_to.is_some()
            || self.html.is_some()
            || self.text.is_some()
            || self.group.is_some()
            || self.track_opens.is_some()
            || self.track_clicks.is_some()
            || self.inline_css.is_some()
    }
}

/// Addresses given, each checked.
fn recipients<'a>(given: &'a [String], field: &str) -> Result<Vec<&'a str>, Failure> {
    given.iter().map(|address| email(address, field)).collect()
}

/// `sendTransactionalEmail`: a smart email with its data, or a classic
/// email, to up to 25 recipients.
pub fn send_email(
    api: &Api,
    transport: &mut impl Transport,
    input: &SendEmail,
) -> Result<ToolResponse, Failure> {
    if input.to.is_empty() {
        return Err(invalid("to needs at least one recipient"));
    }
    let count = input.to.len() + input.cc.len() + input.bcc.len();
    if count > MAX_RECIPIENTS {
        return Err(invalid(format!(
            "one send takes at most {MAX_RECIPIENTS} recipients (to, cc and bcc), not {count}"
        )));
    }
    let to = recipients(&input.to, "to")?;
    let cc = recipients(&input.cc, "cc")?;
    let bcc = recipients(&input.bcc, "bcc")?;
    let mut attachments = Vec::new();
    for file in &input.attachments {
        attachments.push(json!({
            "Name": required(&file.name, "attachments[].name")?,
            "Type": required(&file.mime, "attachments[].type")?,
            "Content": required(&file.content, "attachments[].content")?,
        }));
    }
    let mut body = Map::new();
    body.insert("To".into(), json!(to));
    if !cc.is_empty() {
        body.insert("CC".into(), json!(cc));
    }
    if !bcc.is_empty() {
        body.insert("BCC".into(), json!(bcc));
    }
    if !attachments.is_empty() {
        body.insert("Attachments".into(), Value::Array(attachments));
    }
    let (path, kind) = if let Some(smart) = set(input.smart_email_id.as_ref()) {
        (smart_body(input, smart, &mut body)?, "smart")
    } else {
        (classic_body(input, &mut body)?, "classic")
    };
    body.insert("ConsentToTrack".into(), json!(input.consent_to_track));
    let messages: Value = fetch(transport, api.send(Method::Post, &path, &body))?;
    structured(&json!({ "kind": kind, "messages": messages }))
}

/// Adds a smart email's own fields to `body`; its path.
fn smart_body(
    input: &SendEmail,
    smart: &str,
    body: &mut Map<String, Value>,
) -> Result<String, Failure> {
    if input.classic_fields() || input.client_id.is_some() {
        return Err(invalid(
            "a smart email takes its subject, sender and content from its design: leave out \
             subject, from, replyTo, html, text, group, trackOpens, trackClicks, inlineCss and \
             clientId",
        ));
    }
    if let Some(data) = &input.data {
        let data = Value::Object(data.clone());
        let size = data.to_string().len();
        if size > MAX_DATA_BYTES {
            return Err(invalid(format!(
                "data is {size} bytes; a smart email takes at most 100 KB"
            )));
        }
        body.insert("Data".into(), data);
    }
    body.insert(
        "AddRecipientsToList".into(),
        json!(input.add_recipients_to_list),
    );
    Ok(format!("/transactional/smartEmail/{}/send", encode(smart)))
}

/// Adds a classic email's own fields to `body`; its path.
fn classic_body(input: &SendEmail, body: &mut Map<String, Value>) -> Result<String, Failure> {
    if input.data.is_some() || input.add_recipients_to_list {
        return Err(invalid(
            "data and addRecipientsToList go with a smartEmailId; a classic email takes \
             subject, from and html or text",
        ));
    }
    let subject = required(input.subject.as_deref().unwrap_or_default(), "subject")?;
    let from = email(input.from.as_deref().unwrap_or_default(), "from")?;
    let html = set(input.html.as_ref());
    let text = set(input.text.as_ref());
    if html.is_none() && text.is_none() {
        return Err(invalid("a classic email needs html or text"));
    }
    body.insert("Subject".into(), json!(subject));
    body.insert("From".into(), json!(from));
    if let Some(reply_to) = set(input.reply_to.as_ref()) {
        body.insert("ReplyTo".into(), json!(email(reply_to, "replyTo")?));
    }
    for (key, value) in [
        ("Html", html),
        ("Text", text),
        ("Group", set(input.group.as_ref())),
    ] {
        if let Some(value) = value {
            body.insert(key.into(), json!(value));
        }
    }
    for (key, flag) in [
        ("TrackOpens", input.track_opens),
        ("TrackClicks", input.track_clicks),
        ("InlineCSS", input.inline_css),
    ] {
        if let Some(flag) = flag {
            body.insert(key.into(), json!(flag));
        }
    }
    Ok(with_query(
        "/transactional/classicEmail/send",
        [("clientID", set(input.client_id.as_ref()).map(str::to_owned))],
    ))
}

/// The input of `getTransactionalEmails`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct GetEmails {
    client_id: Option<String>,
    smart_email_id: Option<String>,
    group: Option<String>,
    from: Option<String>,
    to: Option<String>,
    timezone: Option<String>,
    messages: Option<u32>,
    status: Option<String>,
}

/// `getTransactionalEmails`: the smart emails and classic groups (or one
/// smart email with the variables its data fills), delivery statistics for
/// a window, and the latest messages.
pub fn get_emails(
    api: &Api,
    transport: &mut impl Transport,
    input: &GetEmails,
) -> Result<ToolResponse, Failure> {
    let client = set(input.client_id.as_ref()).map(str::to_owned);
    let smart = set(input.smart_email_id.as_ref());
    let group = set(input.group.as_ref());
    if smart.is_some() && group.is_some() {
        return Err(invalid("give smartEmailId or group, not both"));
    }
    let from = set(input.from.as_ref())
        .map(|day| date(day, "from"))
        .transpose()?;
    let to = set(input.to.as_ref())
        .map(|day| date(day, "to"))
        .transpose()?;
    let timezone = set(input.timezone.as_ref()).map(str::to_ascii_lowercase);
    if timezone
        .as_deref()
        .is_some_and(|zone| !matches!(zone, "client" | "utc"))
    {
        return Err(invalid("timezone must be client or utc"));
    }
    let count = input.messages.unwrap_or(0);
    if count > MAX_MESSAGES {
        return Err(invalid(format!(
            "messages takes at most {MAX_MESSAGES}, not {count}"
        )));
    }
    let status = set(input.status.as_ref()).map(str::to_ascii_lowercase);
    if let Some(status) = &status {
        if count == 0 {
            return Err(invalid("status filters messages: give messages too"));
        }
        if !matches!(status.as_str(), "all" | "delivered" | "bounced" | "spam") {
            return Err(invalid("status must be all, delivered, bounced or spam"));
        }
    }
    let mut out = Map::new();
    if let Some(smart) = smart {
        let path = format!("/transactional/smartEmail/{}", encode(smart));
        let details: Value = fetch(transport, api.get(&path))?;
        out.insert("smartEmail".into(), details);
    } else {
        let url = with_query(
            "/transactional/smartEmail",
            [
                ("status", Some("all".to_owned())),
                ("clientID", client.clone()),
            ],
        );
        let smart_emails: Value = fetch(transport, api.get(&url))?;
        let url = with_query(
            "/transactional/classicEmail/groups",
            [("clientID", client.clone())],
        );
        let groups: Value = fetch(transport, api.get(&url))?;
        out.insert("smartEmails".into(), smart_emails);
        out.insert("classicGroups".into(), groups);
    }
    let filter = [
        ("smartEmailID", smart.map(str::to_owned)),
        ("group", group.map(str::to_owned)),
    ];
    let url = with_query(
        "/transactional/statistics",
        filter.iter().cloned().chain([
            ("from", from.map(str::to_owned)),
            ("to", to.map(str::to_owned)),
            ("timezone", timezone),
            ("clientID", client.clone()),
        ]),
    );
    let statistics: Value = fetch(transport, api.get(&url))?;
    out.insert("statistics".into(), statistics);
    if count > 0 {
        let url = with_query(
            "/transactional/messages",
            filter.into_iter().chain([
                ("count", Some(count.to_string())),
                ("status", status),
                ("clientID", client),
            ]),
        );
        let messages: Value = fetch(transport, api.get(&url))?;
        out.insert("messages".into(), messages);
    }
    structured(&out)
}
