// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! Sending email (`POST /v3/mail/send`) and reading the transactional
//! templates it can use (`GET /v3/templates`).

use std::collections::HashSet;

use mesher_connectors_kit::{Failure, Transport, encode, structured, with_query};
use mesher_sdk::ToolResponse;
use mesher_sdk::http::Method;
use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::Api;
use crate::sendgrid::{answer, fetch, invalid, items, next_token, plain, str_of};
use crate::time::{iso, seconds};

/// The most recipients (to, cc and bcc of every message) one send takes.
const MAX_RECIPIENTS: usize = 1000;

/// The most categories one email carries, and the longest one.
const MAX_CATEGORIES: usize = 10;
const MAX_CATEGORY_CHARS: usize = 255;

/// An address: `"ada@example.com"` or `{"email", "name"}`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(untagged)]
pub enum Address {
    /// Just the email.
    Email(String),
    /// The email with a display name.
    Named(Named),
}

/// An email with a display name.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Named {
    email: String,
    name: Option<String>,
}

impl Address {
    /// As `SendGrid` takes it: `{"email", "name"?}`.
    fn json(&self) -> Value {
        match self {
            Self::Email(email) => json!({ "email": email.trim() }),
            Self::Named(Named { email, name }) => {
                let mut out = json!({ "email": email.trim() });
                if let Some(name) = name.as_deref().map(str::trim).filter(|n| !n.is_empty()) {
                    out["name"] = json!(name);
                }
                out
            }
        }
    }

    /// The email, trimmed.
    fn email(&self) -> &str {
        match self {
            Self::Email(email) | Self::Named(Named { email, .. }) => email.trim(),
        }
    }
}

/// A `to` recipient: an [`Address`], or one with its own template data.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(untagged)]
pub enum Recipient {
    /// An address alone.
    Address(Address),
    /// An address with the template data only its message gets.
    WithData {
        /// The email.
        email: String,
        /// The display name.
        #[serde(default)]
        name: Option<String>,
        /// Merged over `dynamicData` for this recipient's message.
        data: Map<String, Value>,
    },
}

impl Recipient {
    /// Its address, and its own data if it has any.
    fn parts(&self) -> (Address, Option<&Map<String, Value>>) {
        match self {
            Self::Address(address) => (address.clone(), None),
            Self::WithData { email, name, data } => (
                Address::Named(Named {
                    email: email.clone(),
                    name: name.clone(),
                }),
                Some(data),
            ),
        }
    }
}

/// How an attachment shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Disposition {
    /// A file to download.
    Attachment,
    /// Shown in the body, by `contentId`.
    Inline,
}

/// A file attached to the email.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Attachment {
    filename: String,
    content: String,
    #[serde(rename = "type")]
    mime: Option<String>,
    disposition: Option<Disposition>,
    content_id: Option<String>,
}

/// The input of `sendEmail`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct SendEmail {
    from: Address,
    to: Vec<Recipient>,
    #[serde(default)]
    cc: Vec<Address>,
    #[serde(default)]
    bcc: Vec<Address>,
    reply_to: Option<Address>,
    subject: Option<String>,
    text: Option<String>,
    html: Option<String>,
    template_id: Option<String>,
    dynamic_data: Option<Map<String, Value>>,
    #[serde(default)]
    separately: bool,
    #[serde(default)]
    categories: Vec<String>,
    send_at: Option<Value>,
    #[serde(default)]
    attachments: Vec<Attachment>,
    unsubscribe_group_id: Option<u64>,
    #[serde(default)]
    sandbox: bool,
}

/// `sendEmail`: one message to every recipient, or one each with
/// `separately`, from text, HTML or a dynamic template with its data.
pub fn send_email(
    api: &Api,
    transport: &mut impl Transport,
    input: &SendEmail,
) -> Result<ToolResponse, Failure> {
    let body = mail_body(input)?;
    let messages = body["personalizations"].as_array().map_or(0, Vec::len);
    let recipients = input.to.len() + input.cc.len() + input.bcc.len();
    let send_at = body.get("send_at").and_then(Value::as_i64).map(iso);
    let response = answer(transport, api.send(Method::Post, "/v3/mail/send", &body))?;
    structured(&json!({
        "accepted": true,
        "messageId": response.header("x-message-id"),
        "messages": messages,
        "recipients": recipients,
        "sandbox": input.sandbox,
        "sendAt": send_at,
    }))
}

/// The Mail Send body of `input`, checked as `SendGrid` would.
fn mail_body(input: &SendEmail) -> Result<Value, Failure> {
    check_email("from", input.from.email())?;
    if input.to.is_empty() {
        return Err(invalid("to needs at least one recipient"));
    }
    let recipients = input.to.len() + input.cc.len() + input.bcc.len();
    if recipients > MAX_RECIPIENTS {
        return Err(invalid(format!(
            "one send takes at most {MAX_RECIPIENTS} recipients (to, cc and bcc), not \
             {recipients}: split it"
        )));
    }
    let template = input
        .template_id
        .as_deref()
        .map(str::trim)
        .filter(|id| !id.is_empty());
    let per_recipient = input
        .to
        .iter()
        .any(|to| matches!(to, Recipient::WithData { .. }));
    let has_content = [&input.text, &input.html]
        .into_iter()
        .any(|part| part.as_deref().is_some_and(|text| !text.is_empty()));
    if template.is_none() {
        if !has_content {
            return Err(invalid("give text, html or a templateId"));
        }
        if input.subject.as_deref().is_none_or(|s| s.trim().is_empty()) {
            return Err(invalid("give a subject (only a template brings its own)"));
        }
        if input.dynamic_data.is_some() || per_recipient {
            return Err(invalid(
                "dynamicData and a recipient's data fill a dynamic template: give its templateId",
            ));
        }
    }
    if input.separately && !(input.cc.is_empty() && input.bcc.is_empty()) {
        return Err(invalid(
            "cc and bcc would get a copy of every message sent separately: send them on their own",
        ));
    }
    if per_recipient && !input.separately {
        return Err(invalid(
            "a recipient's own data needs separately: true (one message each)",
        ));
    }
    check_categories(&input.categories)?;
    let personalizations = personalizations(input)?;
    let mut body = Map::new();
    body.insert("personalizations".into(), Value::Array(personalizations));
    body.insert("from".into(), input.from.json());
    if let Some(reply_to) = &input.reply_to {
        check_email("replyTo", reply_to.email())?;
        body.insert("reply_to".into(), reply_to.json());
    }
    if let Some(subject) = input.subject.as_deref().filter(|s| !s.trim().is_empty()) {
        body.insert("subject".into(), json!(subject));
    }
    let content: Vec<Value> = [("text/plain", &input.text), ("text/html", &input.html)]
        .into_iter()
        .filter_map(|(mime, value)| {
            value
                .as_deref()
                .filter(|text| !text.is_empty())
                .map(|text| json!({ "type": mime, "value": text }))
        })
        .collect();
    if !content.is_empty() {
        body.insert("content".into(), Value::Array(content));
    }
    if !input.attachments.is_empty() {
        let files = input
            .attachments
            .iter()
            .map(attachment)
            .collect::<Result<Vec<_>, _>>()?;
        body.insert("attachments".into(), Value::Array(files));
    }
    if let Some(template) = template {
        body.insert("template_id".into(), json!(template));
    }
    if !input.categories.is_empty() {
        body.insert("categories".into(), json!(input.categories));
    }
    if let Some(at) = &input.send_at {
        body.insert("send_at".into(), json!(seconds("sendAt", at)?));
    }
    if let Some(group) = input.unsubscribe_group_id {
        body.insert("asm".into(), json!({ "group_id": group }));
    }
    if input.sandbox {
        body.insert(
            "mail_settings".into(),
            json!({ "sandbox_mode": { "enable": true } }),
        );
    }
    Ok(Value::Object(body))
}

/// The messages of `input`: one for every recipient together, or one per
/// `to` recipient, each with the template data it gets.
fn personalizations(input: &SendEmail) -> Result<Vec<Value>, Failure> {
    let mut seen = HashSet::new();
    let mut check = |field: &str, address: &Address| {
        check_email(field, address.email())?;
        if seen.insert(address.email().to_ascii_lowercase()) {
            Ok(address.json())
        } else {
            Err(invalid(format!(
                "{} is given twice: each address may appear once among to, cc and bcc",
                address.email()
            )))
        }
    };
    let shared = input.dynamic_data.clone();
    if input.separately {
        return input
            .to
            .iter()
            .map(|to| {
                let (address, own) = to.parts();
                let mut message = json!({ "to": [check("to", &address)?] });
                let mut data = shared.clone().unwrap_or_default();
                if let Some(own) = own {
                    data.extend(own.clone());
                }
                if shared.is_some() || own.is_some() {
                    message["dynamic_template_data"] = Value::Object(data);
                }
                Ok(message)
            })
            .collect();
    }
    let mut message = Map::new();
    let to = input
        .to
        .iter()
        .map(|to| check("to", &to.parts().0))
        .collect::<Result<Vec<_>, _>>()?;
    message.insert("to".into(), Value::Array(to));
    for (field, list) in [("cc", &input.cc), ("bcc", &input.bcc)] {
        if !list.is_empty() {
            let list = list
                .iter()
                .map(|address| check(field, address))
                .collect::<Result<Vec<_>, _>>()?;
            message.insert(field.into(), Value::Array(list));
        }
    }
    if let Some(data) = shared {
        message.insert("dynamic_template_data".into(), Value::Object(data));
    }
    Ok(vec![Value::Object(message)])
}

/// Refuses an `email` in `field` that is not `local@domain`.
fn check_email(field: &str, email: &str) -> Result<(), Failure> {
    let valid = email.split_once('@').is_some_and(|(local, domain)| {
        !local.is_empty()
            && domain.contains('.')
            && !domain.contains('@')
            && !email.chars().any(char::is_whitespace)
    });
    if valid {
        Ok(())
    } else {
        Err(invalid(format!(
            "{field}: {email:?} is not an email address"
        )))
    }
}

/// Refuses more than 10 categories, or one over 255 characters.
pub fn check_categories(categories: &[String]) -> Result<(), Failure> {
    if categories.len() > MAX_CATEGORIES {
        return Err(invalid(format!(
            "at most {MAX_CATEGORIES} categories, not {}",
            categories.len()
        )));
    }
    if let Some(long) = categories
        .iter()
        .find(|c| c.chars().count() > MAX_CATEGORY_CHARS)
    {
        return Err(invalid(format!(
            "a category is at most {MAX_CATEGORY_CHARS} characters: {long:?} is longer"
        )));
    }
    Ok(())
}

/// An attachment as `SendGrid` takes it.
fn attachment(file: &Attachment) -> Result<Value, Failure> {
    if file.filename.trim().is_empty() || file.content.trim().is_empty() {
        return Err(invalid(
            "an attachment needs a filename and its content in Base64",
        ));
    }
    let mut out = json!({ "content": file.content.trim(), "filename": file.filename.trim() });
    if let Some(mime) = file.mime.as_deref().filter(|m| !m.trim().is_empty()) {
        out["type"] = json!(mime.trim());
    }
    match file.disposition {
        Some(Disposition::Inline) => {
            let Some(id) = file
                .content_id
                .as_deref()
                .filter(|id| !id.trim().is_empty())
            else {
                return Err(invalid(format!(
                    "the inline attachment {} needs a contentId (cid:<contentId> in the HTML)",
                    file.filename.trim()
                )));
            };
            out["disposition"] = json!("inline");
            out["content_id"] = json!(id.trim());
        }
        Some(Disposition::Attachment) => out["disposition"] = json!("attachment"),
        None => {}
    }
    Ok(out)
}

/// Which templates to list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Generation {
    /// Dynamic (handlebars) templates, which Mail Send fills from data.
    #[default]
    Dynamic,
    /// Legacy templates, with substitution tags.
    Legacy,
    /// Both.
    All,
}

impl Generation {
    /// `SendGrid`'s `generations` query value.
    const fn query(self) -> &'static str {
        match self {
            Self::Dynamic => "dynamic",
            Self::Legacy => "legacy",
            Self::All => "legacy,dynamic",
        }
    }
}

/// The input of `findTemplates`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct FindTemplates {
    template_id: Option<String>,
    #[serde(default)]
    generation: Generation,
    page_size: Option<u32>,
    page_token: Option<String>,
}

/// `findTemplates`: a page of templates with their versions, or one
/// template with its active version's content and the variables it uses.
pub fn find_templates(
    api: &Api,
    transport: &mut impl Transport,
    input: &FindTemplates,
) -> Result<ToolResponse, Failure> {
    if let Some(id) = input.template_id.as_deref().map(str::trim) {
        if input.page_size.is_some() || input.page_token.is_some() {
            return Err(invalid(
                "templateId reads one template: leave out the paging",
            ));
        }
        let template: Value = fetch(transport, api.get(&format!("/v3/templates/{}", encode(id))))?;
        return structured(&json!({
            "templates": [summary(&template, true)],
            "nextPageToken": null,
        }));
    }
    let size = input.page_size.unwrap_or(50);
    if !(1..=200).contains(&size) {
        return Err(invalid("pageSize must be 1 to 200"));
    }
    let url = with_query(
        "/v3/templates",
        [
            ("generations", Some(input.generation.query().to_owned())),
            ("page_size", Some(size.to_string())),
            ("page_token", input.page_token.clone()),
        ],
    );
    let page: Value = fetch(transport, api.get(&url))?;
    let next = next_token(&page);
    let templates = items(page, "result")?;
    structured(&json!({
        "templates": templates.iter().map(|t| summary(t, false)).collect::<Vec<_>>(),
        "nextPageToken": next,
    }))
}

/// A template with its versions, and its active version; with `content`,
/// that version's subject, HTML, text and the variables they use.
fn summary(template: &Value, content: bool) -> Value {
    let versions = template
        .get("versions")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let active = versions
        .iter()
        .find(|v| v.get("active").and_then(Value::as_i64) == Some(1));
    let active = active.map(|version| {
        let mut out = json!({
            "id": str_of(version, "id"),
            "name": str_of(version, "name"),
            "subject": str_of(version, "subject"),
            "editor": version.get("editor"),
            "updatedAt": str_of(version, "updated_at"),
        });
        if content {
            let subject = str_of(version, "subject");
            let html = str_of(version, "html_content");
            let text = str_of(version, "plain_content");
            out["html"] = json!(html);
            out["text"] = json!(text);
            out["variables"] = json!(variables(&[subject, html, text]));
        }
        out
    });
    json!({
        "id": str_of(template, "id"),
        "name": str_of(template, "name"),
        "generation": str_of(template, "generation"),
        "updatedAt": str_of(template, "updated_at"),
        "activeVersion": active,
        "versions": versions.into_iter().map(|version| {
            let version = plain(version);
            json!({
                "id": str_of(&version, "id"),
                "name": str_of(&version, "name"),
                "active": version.get("active").and_then(Value::as_i64) == Some(1),
                "subject": str_of(&version, "subject"),
                "updatedAt": str_of(&version, "updated_at"),
            })
        }).collect::<Vec<_>>(),
    })
}

/// The data names a dynamic template's handlebars use, in the order they
/// first appear: `{{first_name}}`, `{{#if vip}}`, `{{#each items}}`,
/// `{{formatDate due "MM/DD"}}`; not `this`, `@index`, `else` or literals.
pub fn variables(texts: &[&str]) -> Vec<String> {
    const KEYWORDS: [&str; 2] = ["else", "this"];
    let mut found: Vec<String> = Vec::new();
    for text in texts {
        let mut rest = *text;
        while let Some(start) = rest.find("{{") {
            let after = &rest[start + 2..];
            let Some(end) = after.find("}}") else {
                break;
            };
            let inner = after[..end].trim_matches(['{', '}', '~', '&', ' ', '\n', '\t']);
            rest = &after[end + 2..];
            if inner.starts_with(['/', '!', '>']) {
                continue;
            }
            let mut words = inner.split_whitespace();
            let first = words.next().unwrap_or_default();
            let name = if first.starts_with('#') {
                words.next()
            } else if let Some(argument) = words.next() {
                Some(argument)
            } else {
                Some(first)
            };
            let Some(name) = name else {
                continue;
            };
            let literal = name.starts_with(['"', '\'', '@', '.', '('])
                || name.parse::<f64>().is_ok()
                || KEYWORDS.contains(&name)
                || name.starts_with("this.")
                || name.is_empty();
            if !literal && !found.iter().any(|seen| seen == name) {
                found.push(name.to_owned());
            }
        }
    }
    found
}
