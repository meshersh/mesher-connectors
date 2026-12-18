// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! The tools: their inputs, the requests they make and the answers they
//! give. Field names follow the manifest's schemas. What a message carries
//! (text, embeds, files, mentions) is checked here once for every tool that
//! sends one.

use mesher_connectors_kit::Failure;
use mesher_connectors_kit::media::{Multipart, decode_base64};
use mesher_sdk::http::{Method, Request};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::Api;
use crate::discord::invalid;

pub mod members;
pub mod messages;
pub mod servers;
pub mod threads;

/// The most characters a message's text may have.
pub const MAX_CONTENT: usize = 2000;
/// The most embeds a message may have.
const MAX_EMBEDS: usize = 10;
/// The most characters all of a message's embeds may have together.
const MAX_EMBED_TOTAL: usize = 6000;
/// The most fields an embed may have.
const MAX_EMBED_FIELDS: usize = 25;
/// The most files a message may carry.
const MAX_FILES: usize = 10;
/// The largest request that sends a message.
const MAX_REQUEST_BYTES: usize = 25 * 1024 * 1024;

/// A kind of mention Discord may turn into a notification.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Mention {
    /// `<@user>` mentions.
    Users,
    /// `<@&role>` mentions.
    Roles,
    /// `@everyone` and `@here`.
    Everyone,
}

/// A file to attach, as the agent gives it.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct FileInput {
    filename: String,
    data: String,
    #[serde(default)]
    description: Option<String>,
    #[serde(default)]
    spoiler: bool,
}

/// A file to attach, decoded.
#[derive(Debug)]
pub struct File {
    name: String,
    bytes: Vec<u8>,
    description: Option<String>,
    spoiler: bool,
}

/// What a message carries, checked against Discord's limits.
#[derive(Debug)]
pub struct Parts {
    pub content: Option<String>,
    pub embeds: Option<Vec<Value>>,
    pub files: Vec<File>,
    /// The kinds of mention that notify.
    pub mentions: Vec<Mention>,
    /// Whether a reply notifies the author of the message it answers.
    pub ping_reply: bool,
}

impl Parts {
    /// The checked content of a message: text of at most 2000 characters,
    /// at most 10 embeds within Discord's limits and at most 10 files.
    /// Mentions default to users and roles, never `@everyone`.
    ///
    /// # Errors
    ///
    /// [`Failure::Connector`] naming what is over a limit, or a file that
    /// is not base64.
    pub fn new(
        content: Option<String>,
        embeds: Option<Vec<Value>>,
        files: Option<Vec<FileInput>>,
        mentions: Option<Vec<Mention>>,
    ) -> Result<Self, Failure> {
        if let Some(text) = &content {
            let length = text.chars().count();
            if length > MAX_CONTENT {
                return Err(invalid(format!(
                    "content has {length} characters; Discord takes at most {MAX_CONTENT} in one \
                     message: shorten it, or send it as several messages or as a file"
                )));
            }
        }
        if let Some(embeds) = &embeds {
            check_embeds(embeds)?;
        }
        Ok(Self {
            content,
            embeds,
            files: decode_files(files.unwrap_or_default())?,
            mentions: mentions.unwrap_or_else(|| vec![Mention::Users, Mention::Roles]),
            ping_reply: false,
        })
    }

    /// Whether there is anything to send: text, an embed or a file.
    pub fn is_empty(&self) -> bool {
        self.content.as_deref().is_none_or(str::is_empty)
            && self.embeds.as_ref().is_none_or(Vec::is_empty)
            && self.files.is_empty()
    }

    /// The JSON fields of the message: `content`, `embeds`,
    /// `allowed_mentions` and, with files, `attachments`.
    pub fn fields(&self) -> Map<String, Value> {
        let mut fields = Map::new();
        if let Some(content) = &self.content {
            fields.insert("content".into(), json!(content));
        }
        if let Some(embeds) = &self.embeds {
            fields.insert("embeds".into(), json!(embeds));
        }
        fields.insert(
            "allowed_mentions".into(),
            json!({ "parse": self.mentions, "replied_user": self.ping_reply }),
        );
        if !self.files.is_empty() {
            let attachments: Vec<Value> = self
                .files
                .iter()
                .enumerate()
                .map(|(n, file)| {
                    let mut attachment = json!({ "id": n, "filename": file.name });
                    if let Some(description) = &file.description {
                        attachment["description"] = json!(description);
                    }
                    if file.spoiler {
                        attachment["is_spoiler"] = json!(true);
                    }
                    attachment
                })
                .collect();
            fields.insert("attachments".into(), Value::Array(attachments));
        }
        fields
    }

    /// The request that sends `body` to `path`: JSON, or with files a
    /// `multipart/form-data` form of `payload_json` and `files[n]`.
    pub fn request(&self, api: &Api, method: Method, path: &str, body: &Value) -> Request {
        if self.files.is_empty() {
            return api.json(method, path, body);
        }
        let mut form = Multipart::new().text("payload_json", &body.to_string());
        for (n, file) in self.files.iter().enumerate() {
            form = form.file(
                &format!("files[{n}]"),
                &file.name,
                mime_of(&file.name),
                &file.bytes,
            );
        }
        api.form(method, path, form)
    }
}

/// Refuses embeds over Discord's limits: 10 embeds, 6000 characters in
/// all, a title of 256, a description of 4096, 25 fields of 256 and 1024,
/// a footer of 2048 and an author of 256.
fn check_embeds(embeds: &[Value]) -> Result<(), Failure> {
    if embeds.len() > MAX_EMBEDS {
        return Err(invalid(format!(
            "{} embeds; a message takes at most {MAX_EMBEDS}",
            embeds.len()
        )));
    }
    let mut total = 0;
    for (i, embed) in embeds.iter().enumerate() {
        if !embed.is_object() {
            return Err(invalid(format!("embeds[{i}] must be an object")));
        }
        for (pointer, max) in [
            ("/title", 256),
            ("/description", 4096),
            ("/footer/text", 2048),
            ("/author/name", 256),
        ] {
            total += within(embed, pointer, max, &format!("embeds[{i}]"))?;
        }
        let fields = embed
            .get("fields")
            .and_then(Value::as_array)
            .map_or(&[][..], Vec::as_slice);
        if fields.len() > MAX_EMBED_FIELDS {
            return Err(invalid(format!(
                "embeds[{i}] has {} fields; an embed takes at most {MAX_EMBED_FIELDS}",
                fields.len()
            )));
        }
        for (j, field) in fields.iter().enumerate() {
            for (pointer, max) in [("/name", 256), ("/value", 1024)] {
                total += within(field, pointer, max, &format!("embeds[{i}].fields[{j}]"))?;
            }
        }
    }
    if total > MAX_EMBED_TOTAL {
        return Err(invalid(format!(
            "the embeds have {total} characters of text in all; Discord takes at most {MAX_EMBED_TOTAL}"
        )));
    }
    Ok(())
}

/// The trimmed length of the text at `pointer`, refused over `max`.
fn within(value: &Value, pointer: &str, max: usize, at: &str) -> Result<usize, Failure> {
    let length = value
        .pointer(pointer)
        .and_then(Value::as_str)
        .map_or(0, |text| text.trim().chars().count());
    if length > max {
        return Err(invalid(format!(
            "{at}{} has {length} characters; at most {max}",
            pointer.replace('/', ".")
        )));
    }
    Ok(length)
}

/// Decodes the files, refusing more than 10, a nameless one or more than
/// 25 MiB in all.
fn decode_files(files: Vec<FileInput>) -> Result<Vec<File>, Failure> {
    if files.len() > MAX_FILES {
        return Err(invalid(format!(
            "{} files; a message takes at most {MAX_FILES}",
            files.len()
        )));
    }
    let mut total = 0;
    let mut decoded = Vec::with_capacity(files.len());
    for (n, file) in files.into_iter().enumerate() {
        let name = file.filename.trim().to_owned();
        if name.is_empty() {
            return Err(invalid(format!("files[{n}].filename is empty")));
        }
        let bytes = decode_base64(&format!("files[{n}].data"), &file.data)?;
        total += bytes.len();
        decoded.push(File {
            name,
            bytes,
            description: file.description,
            spoiler: file.spoiler,
        });
    }
    if total > MAX_REQUEST_BYTES {
        return Err(invalid(format!(
            "the files have {total} bytes; Discord takes at most 25 MiB in one message"
        )));
    }
    Ok(decoded)
}

/// The media type a file name's extension suggests.
pub(crate) fn mime_of(name: &str) -> &'static str {
    let extension = name
        .rsplit_once('.')
        .map_or_else(String::new, |(_, ext)| ext.to_ascii_lowercase());
    match extension.as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "txt" | "log" => "text/plain",
        "md" => "text/markdown",
        "csv" => "text/csv",
        "json" => "application/json",
        "pdf" => "application/pdf",
        "zip" => "application/zip",
        "mp4" => "video/mp4",
        "mp3" => "audio/mpeg",
        _ => "application/octet-stream",
    }
}
