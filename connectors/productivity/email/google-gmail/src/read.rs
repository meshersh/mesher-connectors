// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! Messages as the API gives them (a tree of MIME parts, bodies in
//! base64url) and as the tools return them: headers, the text, the HTML
//! when asked, and the attachments.

use base64::Engine as _;
use base64::engine::general_purpose::{STANDARD_PAD_INDIFFERENT, URL_SAFE_PAD_INDIFFERENT};
use serde::{Deserialize, Serialize};

/// One header of a message part.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
pub struct Header {
    pub name: String,
    pub value: String,
}

/// The body of a part: its data inline, or the id to download it by.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Body {
    #[serde(default)]
    pub data: Option<String>,
    #[serde(default)]
    pub attachment_id: Option<String>,
    #[serde(default)]
    pub size: u64,
}

/// One node of a message's MIME tree.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Part {
    #[serde(default)]
    pub mime_type: String,
    #[serde(default)]
    pub filename: String,
    #[serde(default)]
    pub headers: Vec<Header>,
    #[serde(default)]
    pub body: Body,
    #[serde(default)]
    pub parts: Vec<Part>,
}

impl Part {
    /// The value of the first header named `name`, in any case.
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|header| header.name.eq_ignore_ascii_case(name))
            .map(|header| header.value.as_str())
    }

    /// The parts with a file name, depth first: the attachments.
    pub fn attachments(&self) -> Vec<&Part> {
        let mut found = Vec::new();
        self.collect_attachments(&mut found);
        found
    }

    fn collect_attachments<'a>(&'a self, found: &mut Vec<&'a Part>) {
        if self.filename.is_empty() {
            for part in &self.parts {
                part.collect_attachments(found);
            }
        } else {
            found.push(self);
        }
    }
}

/// A message as the API gives it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Message {
    pub id: String,
    pub thread_id: String,
    #[serde(default)]
    pub label_ids: Vec<String>,
    #[serde(default)]
    pub snippet: String,
    #[serde(default)]
    pub payload: Part,
}

impl Message {
    /// The value of the message header `name`, else empty.
    pub fn header(&self, name: &str) -> &str {
        self.payload.header(name).unwrap_or_default()
    }
}

/// A message as the tools return it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Email {
    pub id: String,
    pub thread_id: String,
    pub label_ids: Vec<String>,
    pub from: String,
    pub to: String,
    pub cc: String,
    pub subject: String,
    pub date: String,
    pub snippet: String,
    pub body_text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub body_html: Option<String>,
    pub attachments: Vec<AttachmentInfo>,
}

/// An attachment found in a message: enough to download it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AttachmentInfo {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub attachment_id: Option<String>,
    pub filename: String,
    pub mime_type: String,
    pub size: u64,
}

/// `message` as the tools return it, with its HTML when `include_html`.
/// A message with only HTML gets its text from the HTML.
pub fn email(message: &Message, include_html: bool) -> Email {
    let (text, html) = bodies(&message.payload);
    let body_text = match (&text, &html) {
        (Some(text), _) => text.clone(),
        (None, Some(html)) => html_to_text(html),
        (None, None) => String::new(),
    };
    Email {
        id: message.id.clone(),
        thread_id: message.thread_id.clone(),
        label_ids: message.label_ids.clone(),
        from: message.header("From").to_owned(),
        to: message.header("To").to_owned(),
        cc: message.header("Cc").to_owned(),
        subject: message.header("Subject").to_owned(),
        date: message.header("Date").to_owned(),
        snippet: message.snippet.clone(),
        body_text,
        body_html: html.filter(|_| include_html),
        attachments: message
            .payload
            .attachments()
            .into_iter()
            .map(|part| AttachmentInfo {
                attachment_id: part.body.attachment_id.clone(),
                filename: part.filename.clone(),
                mime_type: part.mime_type.clone(),
                size: part.body.size,
            })
            .collect(),
    }
}

/// The first `text/plain` and first `text/html` body that is not an
/// attachment, decoded.
fn bodies(part: &Part) -> (Option<String>, Option<String>) {
    let mut found = (None, None);
    walk(part, &mut found);
    found
}

fn walk(part: &Part, found: &mut (Option<String>, Option<String>)) {
    if !part.filename.is_empty() {
        return;
    }
    if let Some(data) = &part.body.data {
        let slot = match part.mime_type.to_ascii_lowercase().as_str() {
            "text/plain" => &mut found.0,
            "text/html" => &mut found.1,
            _ => return,
        };
        if slot.is_none() {
            *slot = Some(text_of(part, data));
        }
    }
    for child in &part.parts {
        walk(child, found);
    }
}

/// The bytes of base64url `data`, as the API sends bodies and attachments
/// (padded or not; standard base64 also passes); empty when it is neither.
pub fn decode_data(data: &str) -> Vec<u8> {
    URL_SAFE_PAD_INDIFFERENT
        .decode(data)
        .or_else(|_| STANDARD_PAD_INDIFFERENT.decode(data))
        .unwrap_or_default()
}

/// A text part's data as text, read in the charset its `Content-Type`
/// names: Latin-1 and Windows-1252 byte by byte, anything else as UTF-8.
fn text_of(part: &Part, data: &str) -> String {
    let bytes = decode_data(data);
    let charset = part
        .header("Content-Type")
        .and_then(|value| {
            value.split(';').find_map(|param| {
                let (key, value) = param.split_once('=')?;
                key.trim()
                    .eq_ignore_ascii_case("charset")
                    .then(|| value.trim().trim_matches('"').to_ascii_lowercase())
            })
        })
        .unwrap_or_default();
    if matches!(
        charset.as_str(),
        "iso-8859-1" | "latin1" | "windows-1252" | "cp1252"
    ) {
        bytes.into_iter().map(char::from).collect()
    } else {
        String::from_utf8_lossy(&bytes).into_owned()
    }
}

/// Readable text from HTML: no tags, no styles or scripts, a line break at
/// each block, the common entities decoded, blank runs collapsed.
pub fn html_to_text(html: &str) -> String {
    let mut out = String::new();
    let mut rest = html;
    let mut skipping: Option<&str> = None;
    while let Some(open) = rest.find('<') {
        if skipping.is_none() {
            out.push_str(&rest[..open]);
        }
        let after = &rest[open + 1..];
        let Some(close) = after.find('>') else {
            rest = "";
            break;
        };
        let tag = after[..close].trim().to_ascii_lowercase();
        rest = &after[close + 1..];
        let closing = tag.starts_with('/');
        let name: String = tag
            .trim_start_matches('/')
            .chars()
            .take_while(char::is_ascii_alphanumeric)
            .collect();
        if let Some(end) = skipping {
            if closing && name == end {
                skipping = None;
            }
            continue;
        }
        match name.as_str() {
            "style" if !closing => skipping = Some("style"),
            "script" if !closing => skipping = Some("script"),
            "head" if !closing => skipping = Some("head"),
            "br" | "p" | "div" | "tr" | "li" | "table" | "blockquote" | "h1" | "h2" | "h3"
            | "h4" | "h5" | "h6" => out.push('\n'),
            _ => {}
        }
    }
    if skipping.is_none() {
        out.push_str(rest);
    }
    let text = entities(&out);
    let mut lines: Vec<String> = Vec::new();
    for line in text.lines() {
        let line = line.split_whitespace().collect::<Vec<_>>().join(" ");
        if !line.is_empty() || lines.last().is_some_and(|last| !last.is_empty()) {
            lines.push(line);
        }
    }
    lines.join("\n").trim().to_owned()
}

/// `text` with the named entities mail uses most, and numeric ones,
/// decoded.
fn entities(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(amp) = rest.find('&') {
        out.push_str(&rest[..amp]);
        rest = &rest[amp..];
        let decoded = rest.find(';').filter(|end| *end <= 10).and_then(|end| {
            let name = &rest[1..end];
            let c = match name {
                "amp" => Some('&'),
                "lt" => Some('<'),
                "gt" => Some('>'),
                "quot" => Some('"'),
                "apos" => Some('\''),
                "nbsp" => Some(' '),
                _ => name.strip_prefix('#').and_then(|number| {
                    match number.strip_prefix(['x', 'X']) {
                        Some(hex) => u32::from_str_radix(hex, 16).ok(),
                        None => number.parse().ok(),
                    }
                    .and_then(char::from_u32)
                }),
            };
            c.map(|c| (c, end))
        });
        if let Some((c, end)) = decoded {
            out.push(c);
            rest = &rest[end + 1..];
        } else {
            out.push('&');
            rest = &rest[1..];
        }
    }
    out.push_str(rest);
    out
}
