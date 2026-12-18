// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! Reading the messages the API gives.

use serde_json::json;

use super::{b64, b64url, full_message};
use crate::read::{Message, decode_data, email, html_to_text};

fn message(value: serde_json::Value) -> Message {
    serde_json::from_value(value).unwrap()
}

#[test]
fn a_full_message_reads_whole() {
    let read = email(&message(full_message()), true);
    assert_eq!(
        serde_json::to_value(&read).unwrap(),
        json!({
            "id": "m1", "threadId": "t1", "labelIds": ["INBOX", "UNREAD"],
            "from": "Ana Ruiz <ana@example.com>", "to": "you@example.com", "cc": "",
            "subject": "Q3 report", "date": "Tue, 15 Dec 2026 09:12:03 +0100",
            "snippet": "Hi there", "bodyText": "Hi there", "bodyHtml": "<p>Hi there</p>",
            "attachments": [
                { "attachmentId": "att1", "filename": "q3.pdf", "mimeType": "application/pdf", "size": 5 },
                { "filename": "t.csv", "mimeType": "text/csv", "size": 3 }
            ]
        })
    );
    assert_eq!(email(&message(full_message()), false).body_html, None);
}

#[test]
fn a_bare_message_reads_empty() {
    let read = email(&message(json!({ "id": "m", "threadId": "t" })), false);
    assert_eq!(read.body_text, "");
    assert_eq!(read.subject, "");
    assert!(read.attachments.is_empty() && read.label_ids.is_empty());
}

#[test]
fn html_only_mail_gets_its_text_from_the_html() {
    let html = "<html><head><title>x</title><style>p{color:red}</style></head><body>\
        <h1>Sale</h1><p>Up to 50% &amp; more &lt;today&gt;&nbsp;only.</p>\
        <script>alert(1)</script><div>Caf&#233; &#x263A; &quot;q&quot; &apos;a&apos; &bogus; &#xZZ; & x</div>\
        <br/><br><table><tr><td>A</td></tr></table>\n\n\n<p>Bye</p><b unclosed";
    let read = email(
        &message(json!({ "id": "m", "threadId": "t", "payload": {
            "mimeType": "text/html", "body": { "data": b64url(html) }
        } })),
        false,
    );
    assert_eq!(
        read.body_text,
        "Sale\n\nUp to 50% & more <today> only.\n\nCafé ☺ \"q\" 'a' &bogus; &#xZZ; & x\n\nA\n\nBye"
    );
    assert_eq!(read.body_html, None);
    assert_eq!(html_to_text("<STYLE>x</STYLE>a <SCRIPT>y</script>b"), "a b");
    assert_eq!(html_to_text("a<style>b"), "a");
    assert_eq!(
        html_to_text("&amp;&verylongentityname; x"),
        "&&verylongentityname; x"
    );
}

#[test]
fn text_reads_in_its_charset() {
    let part = |charset: &str, data: String| json!({ "mimeType": "text/plain", "headers": [{ "name": "content-type", "value": format!("text/plain; format=flowed; charset={charset}") }], "body": { "data": data } });
    let latin1 = base64::Engine::encode(
        &base64::engine::general_purpose::URL_SAFE_NO_PAD,
        [b'c', b'a', b'f', 0xE9],
    );
    for (charset, data, text) in [
        ("\"ISO-8859-1\"", latin1.clone(), "café"),
        ("windows-1252", latin1.clone(), "café"),
        ("utf-8", b64url("café"), "café"),
        ("utf-8", latin1, "caf\u{FFFD}"),
    ] {
        let read = email(
            &message(json!({ "id": "m", "threadId": "t", "payload": part(charset, data) })),
            false,
        );
        assert_eq!(read.body_text, text, "{charset}");
    }
    let read = email(
        &message(json!({ "id": "m", "threadId": "t", "payload": {
            "mimeType": "text/plain", "body": { "data": b64url("no header") }
        } })),
        false,
    );
    assert_eq!(read.body_text, "no header");
}

#[test]
fn the_first_text_wins_and_attachments_are_not_bodies() {
    let read = email(
        &message(json!({ "id": "m", "threadId": "t", "payload": {
            "mimeType": "multipart/mixed",
            "parts": [
                { "mimeType": "text/plain", "filename": "notes.txt", "body": { "data": b64url("file") } },
                { "mimeType": "image/png", "body": { "data": b64url("png") } },
                { "mimeType": "TEXT/PLAIN", "body": { "data": b64url("first") } },
                { "mimeType": "text/plain", "body": { "data": b64url("second") } },
                { "mimeType": "text/html", "body": { "size": 0 } }
            ]
        } })),
        true,
    );
    assert_eq!(read.body_text, "first");
    assert_eq!(read.body_html, None);
    assert_eq!(read.attachments.len(), 1);
}

#[test]
fn data_decodes_padded_unpadded_or_standard() {
    assert_eq!(decode_data(&b64url("a?>")), b"a?>");
    assert_eq!(decode_data("YT8-"), b"a?>");
    assert_eq!(decode_data("YQ=="), b"a");
    assert_eq!(decode_data(&b64("a?>")), b"a?>");
    assert_eq!(decode_data("YT8+"), b"a?>");
    assert_eq!(decode_data("!!"), Vec::<u8>::new());
}
