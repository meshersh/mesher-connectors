// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! `searchEmails` and `readThread`.

use mesher_connectors_kit::fake::FakeTransport;
use serde_json::json;

use super::{B, answer, call, full_message, invalid_input};

#[test]
fn search_lists_then_reads_each_message() {
    let listed = r#"{"messages":[{"id":"m1","threadId":"t1"},{"id":"m2","threadId":"t2"}],"nextPageToken":"p2","resultSizeEstimate":40}"#;
    let message = full_message().to_string();
    let second = json!({ "id": "m2", "threadId": "t2" }).to_string();
    let mut transport =
        FakeTransport::answering([(200, listed), (200, message.as_str()), (200, &second)]);
    let found = answer(
        "searchEmails",
        &json!({ "query": "from:ana is:unread", "maxResults": 2, "pageToken": "p1", "includeHtml": true }),
        &mut transport,
    );
    assert_eq!(
        transport.sent[0].url,
        format!("{B}messages?q=from%3Aana%20is%3Aunread&maxResults=2&pageToken=p1")
    );
    assert_eq!(transport.sent[1].url, format!("{B}messages/m1?format=full"));
    assert_eq!(transport.sent[2].url, format!("{B}messages/m2?format=full"));
    assert_eq!(transport.header(0, "accept"), Some("application/json"));
    assert_eq!(found["nextPageToken"], "p2");
    assert_eq!(found["resultSizeEstimate"], 40);
    assert_eq!(found["messages"][0]["bodyHtml"], "<p>Hi there</p>");
    assert_eq!(found["messages"][1]["id"], "m2");
}

#[test]
fn search_without_matches_answers_empty() {
    let mut transport = FakeTransport::answering([(200, r#"{"resultSizeEstimate":0}"#)]);
    let found = answer("searchEmails", &json!({ "query": "" }), &mut transport);
    assert_eq!(found, json!({ "messages": [], "resultSizeEstimate": 0 }));
    assert_eq!(
        transport.sent[0].url,
        format!("{B}messages?q=&maxResults=10")
    );
}

#[test]
fn search_refuses_too_many_results() {
    for max in [0, 51] {
        let message = invalid_input(call(
            "searchEmails",
            &json!({ "query": "x", "maxResults": max }),
            &mut FakeTransport::default(),
        ));
        assert_eq!(message, "maxResults must be between 1 and 50");
    }
}

#[test]
fn read_thread_returns_every_message() {
    let thread =
        json!({ "id": "t1", "messages": [full_message(), { "id": "m2", "threadId": "t1" }] })
            .to_string();
    let mut transport = FakeTransport::answering([(200, thread.as_str())]);
    let read = answer("readThread", &json!({ "threadId": " t1 " }), &mut transport);
    assert_eq!(transport.sent[0].url, format!("{B}threads/t1?format=full"));
    assert_eq!(read["id"], "t1");
    assert_eq!(read["subject"], "Q3 report");
    assert_eq!(read["messages"].as_array().unwrap().len(), 2);
    assert!(read["messages"][0].get("bodyHtml").is_none());

    let mut transport = FakeTransport::answering([(200, r#"{"id":"t2"}"#)]);
    let read = answer(
        "readThread",
        &json!({ "threadId": "t2", "includeHtml": true }),
        &mut transport,
    );
    assert_eq!(read, json!({ "id": "t2", "subject": "", "messages": [] }));
}

#[test]
fn read_thread_needs_an_id() {
    let message = invalid_input(call(
        "readThread",
        &json!({ "threadId": " " }),
        &mut FakeTransport::default(),
    ));
    assert_eq!(message, "threadId must not be empty");
}
