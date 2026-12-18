// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use base64::Engine as _;
use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use mesher_connectors_kit::fake::{FakeSettings, FakeTransport};
use mesher_sdk::http::Method;
use serde_json::{Map, Value, json};

use super::*;

mod attachments;
mod drafts;
mod labels;
mod mime;
mod organize;
mod read;
mod search;
mod send;

/// The API under the default base URL, for the signed-in user.
pub(crate) const B: &str = "https://gmail.googleapis.com/gmail/v1/users/me/";

/// The upload URI of the API, for the signed-in user.
pub(crate) const UPLOAD: &str = "https://gmail.googleapis.com/upload/gmail/v1/users/me/";

pub(crate) fn request(tool: &str, body: &Value) -> ToolRequest {
    ToolRequest {
        tool: tool.into(),
        body: body.to_string(),
        ..ToolRequest::default()
    }
}

pub(crate) fn call(
    tool: &str,
    body: &Value,
    transport: &mut FakeTransport,
) -> Result<ToolResponse, ConnectorError> {
    finish(run(
        &request(tool, body),
        transport,
        &FakeSettings::default(),
    ))
}

/// The structured answer of a call that succeeds.
pub(crate) fn answer(tool: &str, body: &Value, transport: &mut FakeTransport) -> Value {
    let answer = call(tool, body, transport).unwrap();
    assert!(!answer.is_error, "{answer:?}");
    serde_json::from_str(answer.structured.as_deref().expect("structured content")).unwrap()
}

/// The text of a tool error.
pub(crate) fn tool_error(answer: &ToolResponse) -> String {
    assert!(answer.is_error, "expected a tool error: {answer:?}");
    let content: Vec<Value> = serde_json::from_str(&answer.content).unwrap();
    content[0]["text"].as_str().unwrap().to_owned()
}

pub(crate) fn invalid_input(answer: Result<ToolResponse, ConnectorError>) -> String {
    match answer {
        Err(ConnectorError::InvalidInput(message)) => message,
        other => panic!("expected invalid input, got {other:?}"),
    }
}

/// `text` as the API sends bodies: base64url without padding.
pub(crate) fn b64url(text: &str) -> String {
    URL_SAFE_NO_PAD.encode(text)
}

pub(crate) fn b64(text: &str) -> String {
    STANDARD.encode(text)
}

/// A message as `messages.get` answers it in full: text and HTML, a PDF
/// to download and a small CSV inline.
pub(crate) fn full_message() -> Value {
    json!({
        "id": "m1",
        "threadId": "t1",
        "labelIds": ["INBOX", "UNREAD"],
        "snippet": "Hi there",
        "payload": {
            "mimeType": "multipart/mixed",
            "headers": [
                { "name": "From", "value": "Ana Ruiz <ana@example.com>" },
                { "name": "To", "value": "you@example.com" },
                { "name": "Subject", "value": "Q3 report" },
                { "name": "Date", "value": "Tue, 15 Dec 2026 09:12:03 +0100" },
                { "name": "Message-ID", "value": "<a1@mail.example.com>" }
            ],
            "body": { "size": 0 },
            "parts": [
                {
                    "mimeType": "multipart/alternative",
                    "parts": [
                        {
                            "mimeType": "text/plain",
                            "headers": [{ "name": "Content-Type", "value": "text/plain; charset=\"UTF-8\"" }],
                            "body": { "data": b64url("Hi there"), "size": 8 }
                        },
                        { "mimeType": "text/html", "body": { "data": b64url("<p>Hi there</p>"), "size": 15 } }
                    ]
                },
                { "mimeType": "application/pdf", "filename": "q3.pdf", "body": { "attachmentId": "att1", "size": 5 } },
                { "mimeType": "text/csv", "filename": "t.csv", "body": { "data": b64url("a,b"), "size": 3 } }
            ]
        }
    })
}

/// The metadata of upload `n`: the JSON part of its `multipart/related`.
pub(crate) fn metadata_of(transport: &FakeTransport, n: usize) -> Value {
    let (json, _) = upload_parts(transport, n);
    serde_json::from_str(&json).unwrap()
}

/// The RFC 5322 message of upload `n`.
pub(crate) fn raw_of(transport: &FakeTransport, n: usize) -> String {
    upload_parts(transport, n).1
}

fn upload_parts(transport: &FakeTransport, n: usize) -> (String, String) {
    let content_type = transport.header(n, "content-type").unwrap();
    let boundary = content_type
        .strip_prefix("multipart/related; boundary=\"")
        .and_then(|rest| rest.strip_suffix('"'))
        .unwrap();
    let body = String::from_utf8(transport.sent[n].body.clone()).unwrap();
    let parts: Vec<&str> = body.split(&format!("--{boundary}")).collect();
    assert_eq!(parts.len(), 4, "{body}");
    assert_eq!(parts[3], "--\r\n");
    let json = parts[1]
        .strip_prefix("\r\nContent-Type: application/json; charset=UTF-8\r\n\r\n")
        .and_then(|rest| rest.strip_suffix("\r\n"))
        .unwrap();
    let raw = parts[2]
        .strip_prefix("\r\nContent-Type: message/rfc822\r\n\r\n")
        .and_then(|rest| rest.strip_suffix("\r\n"))
        .unwrap();
    (json.to_owned(), raw.to_owned())
}

pub(crate) const TOOLS: [&str; 12] = [
    "searchEmails",
    "readThread",
    "sendEmail",
    "replyToEmail",
    "forwardEmail",
    "saveDraft",
    "sendDraft",
    "discardDraft",
    "organizeEmail",
    "getAttachment",
    "manageLabels",
    "getProfile",
];

#[test]
fn unknown_tools_are_not_found() {
    let answer = call("nope", &json!({}), &mut FakeTransport::default());
    assert_eq!(answer, Err(ConnectorError::NotFound("no tool nope".into())));
}

#[test]
fn off_wasm_nothing_is_sent() {
    let sent = Gmail::call_tool(request("getProfile", &json!({})));
    assert!(sent.is_err(), "{sent:?}");
}

#[test]
fn every_tool_refuses_unknown_fields() {
    for tool in TOOLS {
        let unknown = call(tool, &json!({ "nope": 1 }), &mut FakeTransport::default());
        assert!(
            matches!(&unknown, Err(ConnectorError::InvalidInput(m)) if m.starts_with("body: ")),
            "{tool}: {unknown:?}"
        );
    }
}

#[test]
fn the_base_url_and_user_come_from_settings_and_input() {
    let settings = FakeSettings::new([("base_url", "https://proxy.test/")]);
    let mut transport = FakeTransport::answering([
        (200, r#"{"emailAddress":"a@b.co"}"#),
        (200, r#"{"emailAddress":"a@b.co"}"#),
    ]);
    finish(run(
        &request("getProfile", &json!({ "userId": "a@b.co" })),
        &mut transport,
        &settings,
    ))
    .unwrap();
    finish(run(
        &request("getProfile", &json!({ "userId": "  " })),
        &mut transport,
        &settings,
    ))
    .unwrap();
    assert_eq!(
        transport.sent[0].url,
        "https://proxy.test/gmail/v1/users/a%40b.co/profile"
    );
    assert_eq!(
        transport.sent[1].url,
        "https://proxy.test/gmail/v1/users/me/profile"
    );
}

/// Every call a tool makes quotes the API's refusal as a tool error; `ok`
/// answers come first, for the calls before the refused one.
#[test]
#[expect(
    clippy::too_many_lines,
    reason = "one table of every call a tool makes"
)]
fn every_call_quotes_a_refusal() {
    let message = full_message().to_string();
    let metadata = json!({ "id": "m1", "threadId": "t1", "payload": { "headers": [
        { "name": "From", "value": "ana@example.com" }
    ] } })
    .to_string();
    let listed = r#"{"messages":[{"id":"m1","threadId":"t1"}]}"#;
    let cases: Vec<(&str, Value, Vec<&str>)> = vec![
        ("searchEmails", json!({ "query": "x" }), vec![]),
        ("searchEmails", json!({ "query": "x" }), vec![listed]),
        ("readThread", json!({ "threadId": "t1" }), vec![]),
        (
            "sendEmail",
            json!({ "to": ["a@b.co"], "subject": "s", "body": "b" }),
            vec![],
        ),
        (
            "replyToEmail",
            json!({ "messageId": "m1", "body": "b" }),
            vec![],
        ),
        (
            "replyToEmail",
            json!({ "messageId": "m1", "body": "b" }),
            vec![&metadata],
        ),
        (
            "replyToEmail",
            json!({ "messageId": "m1", "body": "b", "replyAll": true }),
            vec![&metadata],
        ),
        (
            "forwardEmail",
            json!({ "messageId": "m1", "to": ["a@b.co"] }),
            vec![],
        ),
        (
            "forwardEmail",
            json!({ "messageId": "m1", "to": ["a@b.co"] }),
            vec![&message],
        ),
        (
            "forwardEmail",
            json!({ "messageId": "m1", "to": ["a@b.co"] }),
            vec![&message, r#"{"data":""}"#],
        ),
        ("saveDraft", json!({}), vec![]),
        ("saveDraft", json!({ "inReplyToMessageId": "m1" }), vec![]),
        ("sendDraft", json!({ "draftId": "d1" }), vec![]),
        ("discardDraft", json!({ "draftId": "d1" }), vec![]),
        (
            "organizeEmail",
            json!({ "action": "archive", "query": "x" }),
            vec![],
        ),
        (
            "organizeEmail",
            json!({ "action": "archive", "messageIds": ["m1"] }),
            vec![],
        ),
        (
            "organizeEmail",
            json!({ "action": "archive", "threadIds": ["t1"] }),
            vec![],
        ),
        ("getAttachment", json!({ "messageId": "m1" }), vec![]),
        (
            "getAttachment",
            json!({ "messageId": "m1", "filename": "q3.pdf" }),
            vec![&message],
        ),
        (
            "getAttachment",
            json!({ "messageId": "m1", "attachmentId": "old" }),
            vec![&message],
        ),
        ("manageLabels", json!({ "action": "list" }), vec![]),
        (
            "manageLabels",
            json!({ "action": "create", "name": "a" }),
            vec![],
        ),
        (
            "manageLabels",
            json!({ "action": "update", "labelId": "L", "name": "a" }),
            vec![],
        ),
        (
            "manageLabels",
            json!({ "action": "delete", "labelId": "L" }),
            vec![],
        ),
        ("getProfile", json!({}), vec![]),
    ];
    for (tool, body, ok) in cases {
        let mut answers: Vec<(u16, &str)> = ok.iter().map(|body| (200, *body)).collect();
        answers.push((
            403,
            r#"{"error":{"code":403,"message":"Request had insufficient authentication scopes.","status":"PERMISSION_DENIED"}}"#,
        ));
        let mut transport = FakeTransport::answering(answers);
        let answer = call(tool, &body, &mut transport).unwrap();
        assert_eq!(
            tool_error(&answer),
            "Gmail answered 403: Request had insufficient authentication scopes.",
            "{tool} {body}"
        );
        assert_eq!(transport.sent.len(), ok.len() + 1, "{tool} {body}");
    }
}

#[test]
fn an_unreadable_answer_is_an_upstream_error() {
    let mut transport = FakeTransport::answering([(200, "not json")]);
    let answer = call("getProfile", &json!({}), &mut transport);
    assert!(
        matches!(&answer, Err(ConnectorError::Upstream(m)) if m.starts_with("Gmail sent an answer that could not be read")),
        "{answer:?}"
    );
}

#[test]
fn ships_its_skill_and_a_complete_manifest() {
    let manifest: Value = serde_json::from_str(MANIFEST).unwrap();
    assert_eq!(manifest["name"], "google-gmail");
    let scheme = &manifest["auth"]["schemes"][0];
    assert_eq!(scheme["type"], "oauth2");
    assert_eq!(scheme["pkce"], true);
    assert_eq!(scheme["clientSecretRequired"], true);
    assert_eq!(scheme["extraAuthParams"]["access_type"], "offline");
    assert_eq!(scheme["scopes"][0]["name"], SCOPE);
    assert_eq!(scheme["scopes"].as_array().map(Vec::len), Some(1));
    assert_eq!(
        manifest["permissions"]["http"]["allow"],
        json!([DEFAULT_BASE_URL])
    );
    assert_eq!(manifest["inputs"][0]["name"], "base_url");
    assert_eq!(manifest["inputs"][0]["default"], DEFAULT_BASE_URL);

    let instructions = manifest["instructions"].as_str().unwrap();
    assert!(instructions.contains("skill://google-gmail/gmail/SKILL.md"));
    assert!(instructions.contains("Gmail API"));
    let tools = manifest["tools"].as_array().unwrap();
    let names: Vec<&str> = tools
        .iter()
        .map(|tool| tool["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, TOOLS);
    let skill = Gmail::skills()
        .read("skill://gmail/SKILL.md")
        .expect("the skill");
    for tool in tools {
        let name = tool["name"].as_str().unwrap();
        assert!(name.parse::<Tool>().is_ok(), "{name}");
        assert!(
            skill.contains(&format!("### {name}")),
            "the skill shows {name}"
        );
        assert!(
            tool["inputSchema"]["properties"]["userId"].is_object(),
            "{name} takes a userId"
        );
        assert!(
            tool["inputSchema"]["examples"].is_array(),
            "{name} has examples"
        );
        assert!(
            tool["outputSchema"]["examples"].is_array(),
            "{name} has an output example"
        );
        assert_eq!(
            tool["annotations"].as_object().map(Map::len),
            Some(4),
            "{name} has every annotation"
        );
    }
}

#[test]
fn the_body_must_be_an_object() {
    let answer = finish(run(
        &ToolRequest {
            tool: "getProfile".into(),
            body: "[]".into(),
            ..ToolRequest::default()
        },
        &mut FakeTransport::default(),
        &FakeSettings::default(),
    ));
    assert!(matches!(answer, Err(ConnectorError::InvalidInput(m)) if m.starts_with("body: ")));
}

#[test]
fn deletes_send_no_body_and_read_none() {
    let mut transport = FakeTransport::answering([(204, "")]);
    let answer = answer("discardDraft", &json!({ "draftId": "d1" }), &mut transport);
    assert_eq!(answer, json!({ "draftId": "d1", "discarded": true }));
    assert_eq!(transport.sent[0].method, Method::Delete);
    assert_eq!(transport.sent[0].body, Vec::<u8>::new());
}

#[test]
fn a_failed_request_is_an_upstream_error() {
    let mut transport =
        FakeTransport::new([Err(mesher_sdk::http::HttpError::Transport("down".into()))]);
    let answer = call("discardDraft", &json!({ "draftId": "d1" }), &mut transport);
    assert_eq!(
        answer,
        Err(ConnectorError::Upstream("request failed: down".into()))
    );
}

/// A file one byte too many for a 35 MB message once base64-encoded, as
/// base64.
pub(crate) fn too_big() -> String {
    b64(&"x".repeat(crate::mime::MAX_MESSAGE_BYTES / 4 * 3))
}

/// Every tool that builds a message refuses one over 35 MB before
/// sending it.
#[test]
fn every_message_over_35_mb_is_refused() {
    let big = too_big();
    let file = json!({ "filename": "big.txt", "contentBase64": big });
    let reply = json!({ "id": "m1", "threadId": "t1", "payload": { "headers": [
        { "name": "From", "value": "ana@example.com" }
    ] } })
    .to_string();
    let original = json!({ "id": "m1", "threadId": "t1", "payload": {
        "mimeType": "multipart/mixed",
        "parts": [{ "mimeType": "text/plain", "filename": "big.txt", "body": { "data": big.replace('+', "-").replace('/', "_") } }]
    } })
    .to_string();
    let cases: Vec<(&str, Value, Vec<&str>)> = vec![
        (
            "sendEmail",
            json!({ "to": ["a@b.co"], "subject": "s", "body": "b", "attachment": file }),
            vec![],
        ),
        (
            "replyToEmail",
            json!({ "messageId": "m1", "body": "b", "attachment": file }),
            vec![&reply],
        ),
        (
            "forwardEmail",
            json!({ "messageId": "m1", "to": ["a@b.co"] }),
            vec![&original],
        ),
        ("saveDraft", json!({ "attachment": file }), vec![]),
    ];
    for (tool, body, answers) in cases {
        let mut transport = FakeTransport::answering(answers.iter().map(|answer| (200, *answer)));
        let message = invalid_input(call(tool, &body, &mut transport));
        assert!(
            message.contains("Gmail takes at most 36700160 (35 MB)"),
            "{tool}: {message}"
        );
        assert_eq!(transport.sent.len(), answers.len(), "{tool} sent nothing");
    }
}
