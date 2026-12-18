// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! `sendEmail`, `replyToEmail` and `forwardEmail`.

use mesher_connectors_kit::fake::FakeTransport;
use mesher_sdk::http::Method;
use serde_json::{Value, json};

use super::{
    B, UPLOAD, answer, b64, b64url, call, full_message, invalid_input, metadata_of, raw_of,
    tool_error,
};

const SENT: &str = r#"{"id":"s1","threadId":"t1","labelIds":["SENT"]}"#;

fn metadata(headers: &[(&str, &str)], labels: &[&str]) -> String {
    let headers: Vec<Value> = headers
        .iter()
        .map(|(name, value)| json!({ "name": name, "value": value }))
        .collect();
    json!({ "id": "m1", "threadId": "t1", "labelIds": labels, "payload": { "headers": headers } })
        .to_string()
}

#[test]
fn send_uploads_the_built_message() {
    let mut transport = FakeTransport::answering([(200, SENT)]);
    let sent = answer(
        "sendEmail",
        &json!({
            "to": ["Ana <ana@example.com>"], "cc": ["cy@example.com"], "bcc": [],
            "subject": "Q3", "body": "Attached.", "htmlBody": "<p>Attached.</p>",
            "attachment": { "filename": "a.csv", "contentBase64": b64("a,b") },
            "attachments": [{ "filename": "b.bin", "mimeType": "application/x-thing", "contentBase64": "data:application/x-thing;base64,AAE=" }]
        }),
        &mut transport,
    );
    assert_eq!(
        sent,
        json!({ "id": "s1", "threadId": "t1", "labelIds": ["SENT"] })
    );
    assert_eq!(transport.sent[0].method, Method::Post);
    assert_eq!(
        transport.sent[0].url,
        format!("{UPLOAD}messages/send?uploadType=multipart")
    );
    assert_eq!(metadata_of(&transport, 0), json!({}));
    let raw = raw_of(&transport, 0);
    assert!(
        raw.starts_with("To: Ana <ana@example.com>\r\nCc: cy@example.com\r\nSubject: Q3\r\n"),
        "{raw}"
    );
    assert!(!raw.contains("Bcc:"));
    assert!(raw.contains("multipart/alternative"));
    assert!(raw.contains("Content-Type: text/csv; name=\"a.csv\"\r\n"));
    assert!(raw.contains("Content-Type: application/x-thing; name=\"b.bin\"\r\n"));
    assert!(raw.contains("\r\n\r\nAAE=\r\n"));
}

#[test]
fn send_takes_base64url_content() {
    let mut transport = FakeTransport::answering([(200, SENT)]);
    answer(
        "sendEmail",
        &json!({ "to": [], "bcc": ["a@b.co"], "subject": "s", "body": "b",
                 "attachment": { "filename": "q.txt", "contentBase64": "YT8-\n" } }),
        &mut transport,
    );
    assert!(raw_of(&transport, 0).contains("Content-Type: text/plain; name=\"q.txt\"\r\nContent-Disposition: attachment; filename=\"q.txt\"\r\nContent-Transfer-Encoding: base64\r\n\r\nYT8+\r\n"));
}

#[test]
fn send_refuses_bad_input_before_sending() {
    let cases = [
        (
            json!({ "to": [], "subject": "s", "body": "b" }),
            "give at least one recipient in to, cc or bcc",
        ),
        (
            json!({ "to": ["nope"], "subject": "s", "body": "b" }),
            "to[0] \"nope\" is not an email address: give name@example.com or Name <name@example.com>",
        ),
        (
            json!({ "to": ["a@b.co"], "cc": ["x"], "subject": "s", "body": "b" }),
            "cc[0] \"x\" is not an email address: give name@example.com or Name <name@example.com>",
        ),
        (
            json!({ "to": ["a@b.co"], "bcc": ["x"], "subject": "s", "body": "b" }),
            "bcc[0] \"x\" is not an email address: give name@example.com or Name <name@example.com>",
        ),
        (
            json!({ "to": ["a@b.co"], "subject": "s\nBcc: x@y.z", "body": "b" }),
            "subject must be one line, without line breaks or control characters",
        ),
        (
            json!({ "to": ["a@b.co"], "subject": "s", "body": "b", "attachments": [{ "filename": "a", "contentBase64": "!!" }] }),
            "attachments[0].contentBase64 is not base64",
        ),
        (
            json!({ "to": ["a@b.co"], "subject": "s", "body": "b", "attachment": { "filename": "", "contentBase64": "" } }),
            "attachment.filename must be one line of 1 to 255 bytes",
        ),
    ];
    for (body, expected) in cases {
        let message = invalid_input(call("sendEmail", &body, &mut FakeTransport::default()));
        assert!(message.starts_with(expected), "{message}");
    }
}

#[test]
fn reply_goes_to_the_sender_in_the_thread() {
    let original = metadata(
        &[
            ("From", "Ana Ruiz <ana@example.com>"),
            ("To", "you@example.com, bo@example.com"),
            ("Subject", "Q3 report"),
            ("Message-ID", "<a2@x>"),
            ("References", "<a0@x> <a1@x>"),
        ],
        &["INBOX"],
    );
    let mut transport = FakeTransport::answering([(200, original.as_str()), (200, SENT)]);
    let sent = answer(
        "replyToEmail",
        &json!({ "messageId": "m1", "body": "Thanks!", "cc": ["boss@example.com"] }),
        &mut transport,
    );
    assert_eq!(sent["id"], "s1");
    assert_eq!(
        transport.sent[0].url,
        format!(
            "{B}messages/m1?format=metadata&metadataHeaders=From&metadataHeaders=Reply-To&metadataHeaders=To&metadataHeaders=Cc&metadataHeaders=Subject&metadataHeaders=Message-ID&metadataHeaders=References&metadataHeaders=In-Reply-To"
        )
    );
    assert_eq!(metadata_of(&transport, 1), json!({ "threadId": "t1" }));
    let raw = raw_of(&transport, 1);
    assert!(
        raw.starts_with(
            "To: Ana Ruiz <ana@example.com>\r\nCc: boss@example.com\r\nSubject: Re: Q3 report\r\n\
             In-Reply-To: <a2@x>\r\nReferences: <a0@x>\r\n <a1@x>\r\n <a2@x>\r\n"
        ),
        "{raw}"
    );
}

#[test]
fn reply_honours_reply_to_and_keeps_re() {
    let original = metadata(
        &[
            ("From", "ana@example.com"),
            ("Reply-To", "list@example.com"),
            ("Subject", "RE: plan"),
            ("Message-ID", "<b1@x>"),
            ("In-Reply-To", "<b0@x>"),
        ],
        &[],
    );
    let mut transport = FakeTransport::answering([(200, original.as_str()), (200, SENT)]);
    answer(
        "replyToEmail",
        &json!({ "messageId": "m1", "body": "ok", "htmlBody": "<b>ok</b>" }),
        &mut transport,
    );
    let raw = raw_of(&transport, 1);
    assert!(
        raw.starts_with("To: list@example.com\r\nSubject: RE: plan\r\nIn-Reply-To: <b1@x>\r\nReferences: <b0@x>\r\n <b1@x>\r\n"),
        "{raw}"
    );
}

#[test]
fn reply_all_copies_everyone_but_the_user() {
    let original = metadata(
        &[
            ("From", "Ana <ana@example.com>"),
            ("To", "You <YOU@example.com>, bo@example.com"),
            ("Cc", "ana@example.com, cy@example.com"),
            ("Subject", "Plan"),
        ],
        &["INBOX"],
    );
    let mut transport = FakeTransport::answering([
        (200, original.as_str()),
        (200, r#"{"emailAddress":"you@example.com"}"#),
        (200, SENT),
    ]);
    answer(
        "replyToEmail",
        &json!({ "messageId": "m1", "body": "ok", "replyAll": true, "cc": ["Cy <CY@example.com>", "dee@example.com"] }),
        &mut transport,
    );
    assert_eq!(transport.sent[1].url, format!("{B}profile"));
    let raw = raw_of(&transport, 2);
    assert!(
        raw.starts_with("To: Ana <ana@example.com>\r\nCc: bo@example.com,\r\n cy@example.com,\r\n dee@example.com\r\nSubject: Re: Plan\r\nMIME-Version"),
        "{raw}"
    );
}

#[test]
fn replying_to_own_mail_goes_to_its_recipients() {
    let original = metadata(
        &[
            ("From", "you@example.com"),
            ("To", "ana@example.com"),
            ("Cc", "bo@example.com"),
            ("Subject", "Plan"),
        ],
        &["SENT"],
    );
    let mut transport = FakeTransport::answering([(200, original.as_str()), (200, SENT)]);
    answer(
        "replyToEmail",
        &json!({ "messageId": "m1", "body": "ping" }),
        &mut transport,
    );
    assert!(raw_of(&transport, 1).starts_with("To: ana@example.com\r\nSubject: Re: Plan\r\n"));

    // A note to self: replying to all keeps the user as the recipient.
    let to_self = metadata(
        &[
            ("From", "you@example.com"),
            ("To", "you@example.com"),
            ("Cc", "bo@example.com"),
        ],
        &["SENT", "INBOX"],
    );
    let mut transport = FakeTransport::answering([
        (200, to_self.as_str()),
        (200, r#"{"emailAddress":"you@example.com"}"#),
        (200, SENT),
    ]);
    answer(
        "replyToEmail",
        &json!({ "messageId": "m1", "body": "ping", "replyAll": true }),
        &mut transport,
    );
    assert!(
        raw_of(&transport, 2)
            .starts_with("To: you@example.com\r\nCc: bo@example.com\r\nSubject: Re: \r\n"),
        "{}",
        raw_of(&transport, 2)
    );
}

#[test]
fn reply_without_anyone_to_answer_is_a_tool_error() {
    let original = metadata(&[("From", "undisclosed-recipients:;")], &[]);
    let mut transport = FakeTransport::answering([(200, original.as_str())]);
    let answer = call(
        "replyToEmail",
        &json!({ "messageId": "m1", "body": "x" }),
        &mut transport,
    )
    .unwrap();
    assert_eq!(
        tool_error(&answer),
        "message m1 names no sender or recipient to reply to: use sendEmail"
    );
}

#[test]
fn reply_refuses_bad_input_before_sending() {
    for (body, expected) in [
        (
            json!({ "messageId": " ", "body": "x" }),
            "messageId must not be empty",
        ),
        (
            json!({ "messageId": "m1", "body": "x", "cc": ["x"] }),
            "cc[0] \"x\" is not an email address",
        ),
        (
            json!({ "messageId": "m1", "body": "x", "bcc": ["x"] }),
            "bcc[0] \"x\" is not an email address",
        ),
        (
            json!({ "messageId": "m1", "body": "x", "attachment": { "filename": "a", "contentBase64": "%%" } }),
            "attachment.contentBase64 is not base64",
        ),
    ] {
        let message = invalid_input(call("replyToEmail", &body, &mut FakeTransport::default()));
        assert!(message.starts_with(expected), "{message}");
    }
}

#[test]
fn forward_carries_the_text_html_and_files() {
    let mut original = full_message();
    original["payload"]["headers"]
        .as_array_mut()
        .unwrap()
        .push(json!({ "name": "Cc", "value": "bo@example.com" }));
    let original = original.to_string();
    let pdf = json!({ "size": 5, "data": b64url("%PDF-") }).to_string();
    let mut transport =
        FakeTransport::answering([(200, original.as_str()), (200, &pdf), (200, SENT)]);
    answer(
        "forwardEmail",
        &json!({ "messageId": "m1", "to": ["fin@example.com"], "body": "FYI <see below>\nThanks" }),
        &mut transport,
    );
    assert_eq!(transport.sent[0].url, format!("{B}messages/m1?format=full"));
    assert_eq!(
        transport.sent[1].url,
        format!("{B}messages/m1/attachments/att1")
    );
    assert_eq!(metadata_of(&transport, 2), json!({}));
    let raw = raw_of(&transport, 2);
    assert!(
        raw.starts_with("To: fin@example.com\r\nSubject: Fwd: Q3 report\r\n"),
        "{raw}"
    );
    assert!(
        raw.contains(
            "FYI <see below>\r\nThanks\r\n\r\n---------- Forwarded message ---------\r\n\
         From: Ana Ruiz <ana@example.com>\r\nDate: Tue, 15 Dec 2026 09:12:03 +0100\r\n\
         Subject: Q3 report\r\nTo: you@example.com\r\nCc: bo@example.com\r\n\r\nHi there"
        ),
        "{raw}"
    );
    assert!(raw.contains(
        "<div>FYI &lt;see below&gt;<br>Thanks</div><br><div>---------- Forwarded message ---------<br>\
         From: Ana Ruiz &lt;ana@example.com&gt;<br>"
    ), "{raw}");
    assert!(
        raw.contains("Cc: bo@example.com<br></div><br><p>Hi there</p>"),
        "{raw}"
    );
    assert!(raw.contains("Content-Type: application/pdf; name=\"q3.pdf\"\r\nContent-Disposition: attachment; filename=\"q3.pdf\"\r\nContent-Transfer-Encoding: base64\r\n\r\nJVBERi0=\r\n"));
    assert!(raw.contains("Content-Type: text/csv; name=\"t.csv\"\r\nContent-Disposition: attachment; filename=\"t.csv\"\r\nContent-Transfer-Encoding: base64\r\n\r\nYSxi\r\n"));
}

#[test]
fn forward_can_leave_the_files_and_keeps_fw() {
    let original = json!({ "id": "m1", "threadId": "t1", "payload": {
        "mimeType": "multipart/mixed",
        "headers": [{ "name": "Subject", "value": "FW: offer" }],
        "parts": [
            { "mimeType": "text/plain", "body": { "data": b64url("Offer inside") } },
            { "mimeType": "application/pdf", "filename": "o.pdf", "body": { "attachmentId": "a9", "size": 9 } }
        ]
    } })
    .to_string();
    let mut transport = FakeTransport::answering([(200, original.as_str()), (200, SENT)]);
    answer(
        "forwardEmail",
        &json!({ "messageId": "m1", "to": [], "cc": ["a@b.co"], "bcc": ["c@d.co"], "includeAttachments": false }),
        &mut transport,
    );
    assert_eq!(transport.sent.len(), 2);
    let raw = raw_of(&transport, 1);
    assert!(
        raw.starts_with("Cc: a@b.co\r\nBcc: c@d.co\r\nSubject: FW: offer\r\n"),
        "{raw}"
    );
    assert!(raw.contains("Content-Type: text/plain; charset=\"UTF-8\"\r\nContent-Transfer-Encoding: 7bit\r\n\r\n---------- Forwarded message ---------\r\nFrom: \r\n"), "{raw}");
    assert!(!raw.contains("multipart"));
}

#[test]
fn forward_refuses_a_file_it_cannot_carry() {
    let original = json!({ "id": "m1", "threadId": "t1", "payload": {
        "mimeType": "multipart/mixed",
        "parts": [{ "mimeType": "not a type", "filename": "x.bin", "body": { "data": "AA" } }]
    } })
    .to_string();
    let mut transport = FakeTransport::answering([(200, original.as_str())]);
    let message = invalid_input(call(
        "forwardEmail",
        &json!({ "messageId": "m1", "to": ["a@b.co"] }),
        &mut transport,
    ));
    assert_eq!(
        message,
        "a forwarded attachment.mimeType \"not a type\" is not a media type such as application/pdf"
    );
}

#[test]
fn forward_refuses_bad_input_before_sending() {
    for (body, expected) in [
        (
            json!({ "messageId": "", "to": ["a@b.co"] }),
            "messageId must not be empty",
        ),
        (
            json!({ "messageId": "m1", "to": [] }),
            "give at least one recipient in to, cc or bcc",
        ),
    ] {
        let message = invalid_input(call("forwardEmail", &body, &mut FakeTransport::default()));
        assert_eq!(message, expected);
    }
}
