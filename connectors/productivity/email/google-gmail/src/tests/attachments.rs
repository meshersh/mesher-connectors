// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! `getAttachment`.

use mesher_connectors_kit::fake::FakeTransport;
use serde_json::json;

use super::{B, answer, b64url, call, full_message, invalid_input, tool_error};

fn pdf() -> String {
    json!({ "size": 5, "data": b64url("%PDF-") }).to_string()
}

#[test]
fn by_name_downloads_the_file() {
    let message = full_message().to_string();
    let pdf = pdf();
    let mut transport = FakeTransport::answering([(200, message.as_str()), (200, &pdf)]);
    let got = answer(
        "getAttachment",
        &json!({ "messageId": "m1", "filename": "q3.pdf" }),
        &mut transport,
    );
    assert_eq!(transport.sent[0].url, format!("{B}messages/m1?format=full"));
    assert_eq!(
        transport.sent[1].url,
        format!("{B}messages/m1/attachments/att1")
    );
    assert_eq!(
        got,
        json!({ "messageId": "m1", "filename": "q3.pdf", "mimeType": "application/pdf", "size": 5, "contentBase64": "JVBERi0=" })
    );
}

#[test]
fn by_id_or_any_case_name_and_inline_data() {
    let message = full_message().to_string();
    let pdf = pdf();
    let mut transport = FakeTransport::answering([
        (200, message.as_str()),
        (200, &pdf),
        (200, message.as_str()),
    ]);
    let got = answer(
        "getAttachment",
        &json!({ "messageId": "m1", "attachmentId": "att1" }),
        &mut transport,
    );
    assert_eq!(got["filename"], "q3.pdf");
    let got = answer(
        "getAttachment",
        &json!({ "messageId": "m1", "filename": "T.CSV" }),
        &mut transport,
    );
    assert_eq!(transport.sent.len(), 3, "inline data needs no download");
    assert_eq!(
        got,
        json!({ "messageId": "m1", "filename": "t.csv", "mimeType": "text/csv", "size": 3, "contentBase64": "YSxi" })
    );
}

#[test]
fn a_stale_id_still_downloads_and_is_named_by_size() {
    let message = full_message().to_string();
    let pdf = pdf();
    let odd = json!({ "size": 2, "data": b64url("hi") }).to_string();
    let mut transport = FakeTransport::answering([
        (200, message.as_str()),
        (200, &pdf),
        (200, message.as_str()),
        (200, &odd),
    ]);
    let got = answer(
        "getAttachment",
        &json!({ "messageId": "m1", "attachmentId": "older-id", "filename": "gone.pdf" }),
        &mut transport,
    );
    assert_eq!(
        transport.sent[1].url,
        format!("{B}messages/m1/attachments/older-id")
    );
    assert_eq!(got["filename"], "q3.pdf");
    assert_eq!(got["mimeType"], "application/pdf");

    let got = answer(
        "getAttachment",
        &json!({ "messageId": "m1", "attachmentId": "other" }),
        &mut transport,
    );
    assert_eq!(
        got,
        json!({ "messageId": "m1", "filename": "attachment", "mimeType": "application/octet-stream", "size": 2, "contentBase64": "aGk=" })
    );
}

#[test]
fn the_only_attachment_needs_no_name() {
    let message = json!({ "id": "m1", "threadId": "t1", "payload": {
        "mimeType": "multipart/mixed",
        "parts": [{ "mimeType": "image/png", "filename": "a.png", "body": { "size": 0 } }]
    } })
    .to_string();
    let mut transport = FakeTransport::answering([(200, message.as_str())]);
    let got = answer(
        "getAttachment",
        &json!({ "messageId": "m1" }),
        &mut transport,
    );
    assert_eq!(got["filename"], "a.png");
    assert_eq!(got["size"], 0);
    assert_eq!(got["contentBase64"], "");
}

#[test]
fn naming_nothing_that_is_there_is_a_tool_error() {
    let message = full_message().to_string();
    let bare = json!({ "id": "m1", "threadId": "t1" }).to_string();
    for (input, body, expected) in [
        (
            json!({ "messageId": "m1" }),
            &message,
            "message m1 has 2 attachments (q3.pdf, t.csv): name one with filename",
        ),
        (
            json!({ "messageId": "m1", "filename": "x.doc", "attachmentId": " " }),
            &message,
            "message m1 has no attachment named x.doc; it has: q3.pdf, t.csv",
        ),
        (
            json!({ "messageId": "m1" }),
            &bare,
            "message m1 has no attachments",
        ),
    ] {
        let mut transport = FakeTransport::answering([(200, body.as_str())]);
        let answer = call("getAttachment", &input, &mut transport).unwrap();
        assert_eq!(tool_error(&answer), expected);
    }
    let message = invalid_input(call(
        "getAttachment",
        &json!({ "messageId": "" }),
        &mut FakeTransport::default(),
    ));
    assert_eq!(message, "messageId must not be empty");
}
