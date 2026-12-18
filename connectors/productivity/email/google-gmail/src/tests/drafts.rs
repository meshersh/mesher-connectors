// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! `saveDraft`, `sendDraft` and `discardDraft`.

use mesher_connectors_kit::fake::FakeTransport;
use mesher_sdk::http::Method;
use serde_json::json;

use super::{B, UPLOAD, answer, b64, call, invalid_input, metadata_of, raw_of};

const DRAFT: &str = r#"{"id":"d1","message":{"id":"m9","threadId":"t9","labelIds":["DRAFT"]}}"#;

#[test]
fn save_creates_a_draft() {
    let mut transport = FakeTransport::answering([(200, DRAFT)]);
    let saved = answer(
        "saveDraft",
        &json!({ "to": ["ana@example.com"], "subject": "Plan", "body": "Draft.",
                 "attachment": { "filename": "p.txt", "contentBase64": b64("x") } }),
        &mut transport,
    );
    assert_eq!(
        saved,
        json!({ "draftId": "d1", "messageId": "m9", "threadId": "t9" })
    );
    assert_eq!(transport.sent[0].method, Method::Post);
    assert_eq!(
        transport.sent[0].url,
        format!("{UPLOAD}drafts?uploadType=multipart")
    );
    assert_eq!(metadata_of(&transport, 0), json!({ "message": {} }));
    assert!(raw_of(&transport, 0).starts_with("To: ana@example.com\r\nSubject: Plan\r\n"));
}

#[test]
fn an_empty_draft_is_fine() {
    let mut transport = FakeTransport::answering([(200, DRAFT)]);
    answer("saveDraft", &json!({}), &mut transport);
    assert!(raw_of(&transport, 0).starts_with("Subject: \r\nMIME-Version: 1.0\r\n"));
}

#[test]
fn save_updates_a_reply_draft_in_its_thread() {
    let original = json!({ "id": "m1", "threadId": "t1", "payload": { "headers": [
        { "name": "From", "value": "ana@example.com" },
        { "name": "Subject", "value": "Plan" },
        { "name": "Message-ID", "value": "<p1@x>" }
    ] } })
    .to_string();
    let mut transport = FakeTransport::answering([(200, original.as_str()), (200, DRAFT)]);
    answer(
        "saveDraft",
        &json!({ "draftId": " d1 ", "inReplyToMessageId": "m1", "body": "Sounds good." }),
        &mut transport,
    );
    assert!(
        transport.sent[0]
            .url
            .starts_with(&format!("{B}messages/m1?format=metadata"))
    );
    assert_eq!(transport.sent[1].method, Method::Put);
    assert_eq!(
        transport.sent[1].url,
        format!("{UPLOAD}drafts/d1?uploadType=multipart")
    );
    assert_eq!(
        metadata_of(&transport, 1),
        json!({ "id": "d1", "message": { "threadId": "t1" } })
    );
    assert!(raw_of(&transport, 1).starts_with(
        "To: ana@example.com\r\nSubject: Re: Plan\r\nIn-Reply-To: <p1@x>\r\nReferences: <p1@x>\r\n"
    ));

    let mut transport = FakeTransport::answering([(200, original.as_str()), (200, DRAFT)]);
    answer(
        "saveDraft",
        &json!({ "inReplyToMessageId": "m1", "to": ["bo@example.com"], "subject": "Re: Plan (v2)" }),
        &mut transport,
    );
    assert!(raw_of(&transport, 1).starts_with("To: bo@example.com\r\nSubject: Re: Plan (v2)\r\n"));
}

#[test]
fn save_refuses_bad_input_before_sending() {
    for (body, expected) in [
        (json!({ "draftId": "" }), "draftId must not be empty"),
        (
            json!({ "inReplyToMessageId": " " }),
            "inReplyToMessageId must not be empty",
        ),
        (
            json!({ "to": ["x"] }),
            "to[0] \"x\" is not an email address",
        ),
        (
            json!({ "cc": ["x"] }),
            "cc[0] \"x\" is not an email address",
        ),
        (
            json!({ "bcc": ["x"] }),
            "bcc[0] \"x\" is not an email address",
        ),
        (json!({ "subject": "a\rb" }), "subject must be one line"),
        (
            json!({ "attachments": [{ "filename": "a", "contentBase64": "@@" }] }),
            "attachments[0].contentBase64 is not base64",
        ),
    ] {
        let message = invalid_input(call("saveDraft", &body, &mut FakeTransport::default()));
        assert!(message.starts_with(expected), "{message}");
    }
}

#[test]
fn send_and_discard_a_draft() {
    let mut transport = FakeTransport::answering([
        (200, r#"{"id":"m9","threadId":"t9","labelIds":["SENT"]}"#),
        (204, ""),
    ]);
    let sent = answer("sendDraft", &json!({ "draftId": "d1" }), &mut transport);
    assert_eq!(
        sent,
        json!({ "id": "m9", "threadId": "t9", "labelIds": ["SENT"] })
    );
    assert_eq!(transport.sent[0].url, format!("{B}drafts/send"));
    assert_eq!(transport.body(0), json!({ "id": "d1" }));
    assert_eq!(
        transport.header(0, "content-type"),
        Some("application/json")
    );

    let gone = answer("discardDraft", &json!({ "draftId": "d/1" }), &mut transport);
    assert_eq!(gone, json!({ "draftId": "d/1", "discarded": true }));
    assert_eq!(transport.sent[1].url, format!("{B}drafts/d%2F1"));

    for tool in ["sendDraft", "discardDraft"] {
        let message = invalid_input(call(
            tool,
            &json!({ "draftId": "" }),
            &mut FakeTransport::default(),
        ));
        assert_eq!(message, "draftId must not be empty");
    }
}
