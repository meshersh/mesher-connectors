// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! The RFC 5322 messages the tools send, built here so an agent never
//! writes MIME: plain text, or `multipart/alternative` with an HTML body,
//! inside `multipart/mixed` with attachments. Lines end in CRLF; non-ASCII
//! subjects and names travel as RFC 2047 encoded words, non-ASCII file
//! names as RFC 2231 parameters, and text that is not short-lined ASCII as
//! base64, so every byte of the message is 7-bit.

use std::fmt::Write as _;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use mesher_connectors_kit::{cut, encode};
use mesher_sdk::ConnectorError;

/// The largest message the API takes (its `maxSize` for `messages.send`
/// and the draft methods: 35 MB), attachments included after base64.
pub const MAX_MESSAGE_BYTES: usize = 36_700_160;

/// The longest line RFC 5322 allows, without its CRLF.
const MAX_LINE: usize = 998;

/// The longest file name taken, in bytes, so its header line stays short.
const MAX_FILENAME_BYTES: usize = 255;

/// The UTF-8 bytes one encoded word carries: 45 bytes are 60 base64
/// characters, 72 with `=?UTF-8?B?` and `?=`, under RFC 2047's 75.
const WORD_BYTES: usize = 45;

/// The base64 characters per line of an encoded part (RFC 2045).
const BASE64_LINE: usize = 76;

/// An address checked and ready for a header.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Address {
    /// The bare address, `name@example.com`.
    pub email: String,
    /// The header form: the address, or the encoded name and `<address>`.
    pub header: String,
}

/// A file to attach.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct File {
    pub filename: String,
    pub mime_type: String,
    pub bytes: Vec<u8>,
}

/// Everything a message is built from, checked.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Mail {
    pub to: Vec<Address>,
    pub cc: Vec<Address>,
    pub bcc: Vec<Address>,
    pub subject: String,
    pub text: String,
    pub html: Option<String>,
    pub files: Vec<File>,
    /// The `Message-ID` answered, for `In-Reply-To`.
    pub in_reply_to: Option<String>,
    /// The ids of the conversation so far, for `References`.
    pub references: Option<String>,
}

/// The address the agent gave in `field`: `name@example.com`,
/// `Name <name@example.com>` or `"Last, First" <name@example.com>`.
///
/// # Errors
///
/// [`ConnectorError::InvalidInput`] naming `field` for anything else.
pub fn address(field: &str, text: &str) -> Result<Address, ConnectorError> {
    if text.chars().any(char::is_control) {
        return Err(invalid(format!(
            "{field} cannot hold line breaks or control characters"
        )));
    }
    let text = text.trim();
    let (name, email) = match text
        .strip_suffix('>')
        .and_then(|rest| rest.rsplit_once('<'))
    {
        Some((name, email)) => (unquote(name.trim()), email.trim()),
        None => (String::new(), text),
    };
    if !is_email(email) {
        return Err(invalid(format!(
            "{field} \"{}\" is not an email address: give name@example.com or Name <name@example.com>",
            cut(text, 100)
        )));
    }
    let header = if name.is_empty() {
        email.to_owned()
    } else {
        format!("{} <{email}>", phrase(&name))
    };
    Ok(Address {
        email: email.to_owned(),
        header,
    })
}

/// The addresses in `list`, each checked as `field[n]`.
///
/// # Errors
///
/// As [`address`], for the first that is not one.
pub fn addresses(field: &str, list: &[String]) -> Result<Vec<Address>, ConnectorError> {
    list.iter()
        .enumerate()
        .map(|(n, text)| address(&format!("{field}[{n}]"), text))
        .collect()
}

/// The addresses in a header of a message read, such as its `To`: split at
/// the commas outside quotes and angle brackets, leaving out what is not an
/// address (a group name, `undisclosed-recipients:;`).
pub fn header_addresses(value: &str) -> Vec<Address> {
    let mut found = Vec::new();
    let mut part = String::new();
    let (mut quoted, mut angle) = (false, false);
    for c in value.chars().chain([',']) {
        match c {
            '"' => quoted = !quoted,
            '<' if !quoted => angle = true,
            '>' if !quoted => angle = false,
            ',' if !quoted && !angle => {
                found.extend(address("", &part).ok());
                part.clear();
                continue;
            }
            _ => {}
        }
        part.push(if c.is_control() { ' ' } else { c });
    }
    found
}

/// Checks text for a header, such as a subject: one line.
///
/// # Errors
///
/// [`ConnectorError::InvalidInput`] naming `field` when it holds a line
/// break or another control character.
pub fn header_text(field: &str, text: &str) -> Result<(), ConnectorError> {
    if text.chars().any(|c| c.is_control() && c != '\t') {
        Err(invalid(format!(
            "{field} must be one line, without line breaks or control characters"
        )))
    } else {
        Ok(())
    }
}

/// A file to attach, named `filename`, of `mime_type` (else the type its
/// extension says), checked as `field`.
///
/// # Errors
///
/// [`ConnectorError::InvalidInput`] naming `field` for an empty, too long or
/// multi-line file name, or a media type that is not `type/subtype`.
pub fn file(
    field: &str,
    filename: &str,
    mime_type: Option<&str>,
    bytes: Vec<u8>,
) -> Result<File, ConnectorError> {
    let filename = filename.trim();
    if filename.is_empty()
        || filename.len() > MAX_FILENAME_BYTES
        || filename.chars().any(char::is_control)
    {
        return Err(invalid(format!(
            "{field}.filename must be one line of 1 to {MAX_FILENAME_BYTES} bytes"
        )));
    }
    let mime_type = match mime_type.map(str::trim) {
        Some(given) if is_mime_type(given) => given.to_ascii_lowercase(),
        Some(given) => {
            return Err(invalid(format!(
                "{field}.mimeType \"{}\" is not a media type such as application/pdf",
                cut(given, 100)
            )));
        }
        None => mime_of(filename).to_owned(),
    };
    Ok(File {
        filename: filename.to_owned(),
        mime_type,
        bytes,
    })
}

/// The message, ready to upload.
///
/// # Errors
///
/// [`ConnectorError::InvalidInput`] when it is larger than the API takes.
pub fn build(mail: &Mail) -> Result<String, ConnectorError> {
    let mut out = String::new();
    address_header(&mut out, "To", &mail.to);
    address_header(&mut out, "Cc", &mail.cc);
    address_header(&mut out, "Bcc", &mail.bcc);
    header(&mut out, "Subject", &subject(&mail.subject));
    if let Some(id) = &mail.in_reply_to {
        header(&mut out, "In-Reply-To", id);
    }
    if let Some(ids) = &mail.references {
        header(
            &mut out,
            "References",
            &ids.split_whitespace().collect::<Vec<_>>().join("\r\n "),
        );
    }
    header(&mut out, "MIME-Version", "1.0");
    let body = body(&mail.text, mail.html.as_deref());
    if mail.files.is_empty() {
        out.push_str(&body);
    } else {
        let mut parts = vec![body];
        parts.extend(mail.files.iter().map(file_part));
        out.push_str(&multipart("mixed", &parts));
    }
    out.push_str("\r\n");
    if out.len() > MAX_MESSAGE_BYTES {
        return Err(invalid(format!(
            "the message is {} bytes with its attachments encoded; Gmail takes at most {MAX_MESSAGE_BYTES} (35 MB): send fewer or smaller files, or share a link",
            out.len()
        )));
    }
    Ok(out)
}

/// A multipart boundary named after `kind` that none of `parts` holds.
pub fn boundary(kind: &str, parts: &[&str]) -> String {
    let mut n = 0_u32;
    loop {
        let boundary = format!("mesher-{kind}-{n}");
        if parts.iter().all(|part| !part.contains(&boundary)) {
            return boundary;
        }
        n += 1;
    }
}

/// The media type a file name's extension says, else
/// `application/octet-stream`.
pub fn mime_of(name: &str) -> &'static str {
    let extension = name
        .rsplit_once('.')
        .map_or_else(String::new, |(_, ext)| ext.to_ascii_lowercase());
    match extension.as_str() {
        "pdf" => "application/pdf",
        "txt" => "text/plain",
        "md" => "text/markdown",
        "csv" => "text/csv",
        "html" | "htm" => "text/html",
        "ics" => "text/calendar",
        "json" => "application/json",
        "xml" => "application/xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "svg" => "image/svg+xml",
        "zip" => "application/zip",
        "xlsx" => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        "docx" => "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        "pptx" => "application/vnd.openxmlformats-officedocument.presentationml.presentation",
        _ => "application/octet-stream",
    }
}

fn invalid(message: String) -> ConnectorError {
    ConnectorError::InvalidInput(message)
}

/// `name` without the quotes of a quoted string, unescaped.
fn unquote(name: &str) -> String {
    match name
        .strip_prefix('"')
        .and_then(|rest| rest.strip_suffix('"'))
    {
        Some(inner) => {
            let mut out = String::with_capacity(inner.len());
            let mut escaped = false;
            for c in inner.chars() {
                if c == '\\' && !escaped {
                    escaped = true;
                } else {
                    out.push(c);
                    escaped = false;
                }
            }
            out
        }
        None => name.to_owned(),
    }
}

/// Whether `email` is a plain ASCII `local@domain` address.
fn is_email(email: &str) -> bool {
    email.split_once('@').is_some_and(|(local, domain)| {
        !local.is_empty() && !domain.is_empty() && !domain.contains('@')
    }) && email
        .chars()
        .all(|c| c.is_ascii_graphic() && !"<>()[],;:\\\"".contains(c))
}

/// Whether `text` is a `type/subtype` media type.
fn is_mime_type(text: &str) -> bool {
    let token = |part: &str| {
        !part.is_empty()
            && part
                .chars()
                .all(|c| c.is_ascii_graphic() && !"()<>@,;:\\\"/[]?=".contains(c))
    };
    text.split_once('/')
        .is_some_and(|(kind, sub)| token(kind) && token(sub))
}

/// A display name as a header phrase: encoded words when it is not ASCII,
/// a quoted string when it holds specials, else as it is.
fn phrase(name: &str) -> String {
    if !name.is_ascii() {
        return encoded_words(name);
    }
    if name
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || " !#$%&'*+-/=?^_`{|}~".contains(c))
    {
        name.to_owned()
    } else {
        let escaped = name.replace('\\', "\\\\").replace('"', "\\\"");
        format!("\"{escaped}\"")
    }
}

/// A subject for its header: as it is when it is short ASCII, else
/// encoded words.
fn subject(text: &str) -> String {
    if text.is_ascii() && text.len() <= 900 && !text.contains("=?") {
        text.to_owned()
    } else {
        encoded_words(text)
    }
}

/// `text` as RFC 2047 `B` encoded words of UTF-8, folded one per line.
fn encoded_words(text: &str) -> String {
    let mut words = Vec::new();
    let mut chunk = String::new();
    for c in text.chars() {
        if chunk.len() + c.len_utf8() > WORD_BYTES {
            words.push(format!("=?UTF-8?B?{}?=", STANDARD.encode(&chunk)));
            chunk.clear();
        }
        chunk.push(c);
    }
    words.push(format!("=?UTF-8?B?{}?=", STANDARD.encode(&chunk)));
    words.join("\r\n ")
}

fn header(out: &mut String, name: &str, value: &str) {
    let _ = write!(out, "{name}: {value}\r\n");
}

fn address_header(out: &mut String, name: &str, list: &[Address]) {
    if !list.is_empty() {
        let joined: Vec<&str> = list.iter().map(|address| address.header.as_str()).collect();
        header(out, name, &joined.join(",\r\n "));
    }
}

/// The body entity: the text, with the HTML as its alternative.
fn body(text: &str, html: Option<&str>) -> String {
    match html {
        None => text_part("plain", text),
        Some(html) => multipart(
            "alternative",
            &[text_part("plain", text), text_part("html", html)],
        ),
    }
}

/// A `multipart/<kind>` entity of `parts`, each its headers, a blank line
/// and its content.
fn multipart(kind: &str, parts: &[String]) -> String {
    let all: Vec<&str> = parts.iter().map(String::as_str).collect();
    let boundary = boundary(kind, &all);
    let mut out = format!("Content-Type: multipart/{kind}; boundary=\"{boundary}\"\r\n\r\n");
    for part in parts {
        let _ = write!(out, "--{boundary}\r\n{part}\r\n");
    }
    let _ = write!(out, "--{boundary}--");
    out
}

/// A `text/<subtype>` entity in UTF-8 with CRLF line ends: 7-bit when it
/// is ASCII in short lines, else base64.
fn text_part(subtype: &str, text: &str) -> String {
    let text = text
        .replace("\r\n", "\n")
        .replace('\r', "\n")
        .replace('\n', "\r\n");
    let seven_bit = text.is_ascii()
        && !text.contains('\0')
        && text.split("\r\n").all(|line| line.len() <= MAX_LINE);
    let head = format!("Content-Type: text/{subtype}; charset=\"UTF-8\"\r\n");
    if seven_bit {
        format!("{head}Content-Transfer-Encoding: 7bit\r\n\r\n{text}")
    } else {
        format!(
            "{head}Content-Transfer-Encoding: base64\r\n\r\n{}",
            wrapped(text.as_bytes())
        )
    }
}

/// An attachment entity, its bytes in base64.
fn file_part(file: &File) -> String {
    format!(
        "Content-Type: {}; {}\r\nContent-Disposition: attachment; {}\r\nContent-Transfer-Encoding: base64\r\n\r\n{}",
        file.mime_type,
        parameter("name", &file.filename),
        parameter("filename", &file.filename),
        wrapped(&file.bytes)
    )
}

/// A header parameter: a quoted string when `value` is printable ASCII,
/// else RFC 2231's `key*=UTF-8''…`.
fn parameter(key: &str, value: &str) -> String {
    if value.chars().all(|c| c.is_ascii() && !c.is_ascii_control()) {
        let escaped = value.replace('\\', "\\\\").replace('"', "\\\"");
        format!("{key}=\"{escaped}\"")
    } else {
        format!("{key}*=UTF-8''{}", encode(value))
    }
}

/// `bytes` in base64, in lines of 76 characters.
fn wrapped(bytes: &[u8]) -> String {
    let encoded = STANDARD.encode(bytes);
    let lines: Vec<&str> = encoded
        .as_bytes()
        .chunks(BASE64_LINE)
        .map(|chunk| std::str::from_utf8(chunk).unwrap_or_default())
        .collect();
    lines.join("\r\n")
}
