// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! `organizeEmail`.

use mesher_connectors_kit::fake::FakeTransport;
use mesher_sdk::http::Method;
use serde_json::{Value, json};

use super::{B, answer, call, invalid_input};

#[test]
fn each_action_maps_to_its_labels() {
    for (action, change) in [
        ("archive", json!({ "removeLabelIds": ["INBOX"] })),
        ("moveToInbox", json!({ "addLabelIds": ["INBOX"] })),
        ("trash", json!({ "addLabelIds": ["TRASH"] })),
        ("untrash", json!({ "removeLabelIds": ["TRASH"] })),
        ("markRead", json!({ "removeLabelIds": ["UNREAD"] })),
        ("markUnread", json!({ "addLabelIds": ["UNREAD"] })),
        ("star", json!({ "addLabelIds": ["STARRED"] })),
        ("unstar", json!({ "removeLabelIds": ["STARRED"] })),
    ] {
        let mut transport = FakeTransport::answering([(204, ""), (200, r#"{"id":"t1"}"#)]);
        let done = answer(
            "organizeEmail",
            &json!({ "action": action, "messageIds": ["m1", "m2"], "threadIds": ["t/1"] }),
            &mut transport,
        );
        assert_eq!(
            done,
            json!({ "action": action, "messagesChanged": 2, "threadsChanged": 1, "more": false })
        );
        assert_eq!(transport.sent[0].method, Method::Post);
        assert_eq!(transport.sent[0].url, format!("{B}messages/batchModify"));
        let mut sent = transport.body(0);
        let ids = sent.as_object_mut().unwrap().shift_remove("ids").unwrap();
        assert_eq!(ids, json!(["m1", "m2"]));
        assert_eq!(sent, change, "{action}");
        assert_eq!(transport.sent[1].url, format!("{B}threads/t%2F1/modify"));
        assert_eq!(transport.body(1), change, "{action}");
    }
}

#[test]
fn custom_labels_need_label_ids() {
    let mut transport = FakeTransport::answering([(204, ""), (204, "")]);
    answer(
        "organizeEmail",
        &json!({ "action": "addLabels", "messageIds": ["m1"], "labelIds": ["Label_1", "STARRED"] }),
        &mut transport,
    );
    answer(
        "organizeEmail",
        &json!({ "action": "removeLabels", "messageIds": ["m1"], "labelIds": ["Label_1"] }),
        &mut transport,
    );
    assert_eq!(
        transport.body(0),
        json!({ "ids": ["m1"], "addLabelIds": ["Label_1", "STARRED"] })
    );
    assert_eq!(
        transport.body(1),
        json!({ "ids": ["m1"], "removeLabelIds": ["Label_1"] })
    );
}

#[test]
fn a_query_pages_through_its_matches() {
    let page1 = r#"{"messages":[{"id":"m1","threadId":"t"},{"id":"m2","threadId":"t"}],"nextPageToken":"p2"}"#;
    let page2 = r#"{"messages":[{"id":"m2","threadId":"t"},{"id":"m3","threadId":"t"}]}"#;
    let mut transport = FakeTransport::answering([(200, page1), (200, page2), (204, "")]);
    let done = answer(
        "organizeEmail",
        &json!({ "action": "untrash", "query": "from:ana", "messageIds": ["m1"] }),
        &mut transport,
    );
    assert_eq!(
        transport.sent[0].url,
        format!("{B}messages?q=from%3Aana&maxResults=500&includeSpamTrash=true")
    );
    assert_eq!(
        transport.sent[1].url,
        format!("{B}messages?q=from%3Aana&maxResults=500&pageToken=p2&includeSpamTrash=true")
    );
    assert_eq!(transport.body(2)["ids"], json!(["m1", "m2", "m3"]));
    assert_eq!(done["messagesChanged"], 3);
    assert_eq!(done["more"], false);
}

#[test]
fn a_query_stops_after_5000_and_says_more() {
    let pages: Vec<String> = (0..10)
        .map(|page| {
            let ids: Vec<Value> = (0..500)
                .map(|n| json!({ "id": format!("m{page}-{n}"), "threadId": "t" }))
                .collect();
            json!({ "messages": ids, "nextPageToken": format!("p{}", page + 1) }).to_string()
        })
        .collect();
    let mut answers: Vec<(u16, &str)> = pages.iter().map(|page| (200, page.as_str())).collect();
    answers.extend((0..5).map(|_| (204, "")));
    let mut transport = FakeTransport::answering(answers);
    let done = answer(
        "organizeEmail",
        &json!({ "action": "archive", "query": "in:inbox" }),
        &mut transport,
    );
    assert_eq!(transport.sent.len(), 15);
    assert!(!transport.sent[0].url.contains("includeSpamTrash"));
    assert_eq!(transport.body(10)["ids"].as_array().unwrap().len(), 1000);
    assert_eq!(
        done,
        json!({ "action": "archive", "messagesChanged": 5000, "threadsChanged": 0, "more": true })
    );
}

#[test]
fn a_query_without_matches_changes_nothing() {
    let mut transport = FakeTransport::answering([(200, "{}")]);
    let done = answer(
        "organizeEmail",
        &json!({ "action": "markRead", "query": "label:nothing" }),
        &mut transport,
    );
    assert_eq!(transport.sent.len(), 1);
    assert_eq!(done["messagesChanged"], 0);
}

#[test]
fn organize_refuses_bad_input_before_sending() {
    for (body, expected) in [
        (
            json!({ "action": "archive" }),
            "give messageIds, threadIds or a query",
        ),
        (
            json!({ "action": "archive", "messageIds": [], "threadIds": [], "query": " " }),
            "give messageIds, threadIds or a query",
        ),
        (
            json!({ "action": "archive", "messageIds": ["m1", " "] }),
            "messageIds and threadIds must not hold empty ids",
        ),
        (
            json!({ "action": "addLabels", "messageIds": ["m1"] }),
            "addLabels and removeLabels take 1 to 100 labelIds",
        ),
        (
            json!({ "action": "removeLabels", "messageIds": ["m1"], "labelIds": vec!["L"; 101] }),
            "addLabels and removeLabels take 1 to 100 labelIds",
        ),
        (
            json!({ "action": "trash", "messageIds": ["m1"], "labelIds": ["L"] }),
            "labelIds go only with addLabels or removeLabels",
        ),
    ] {
        let message = invalid_input(call("organizeEmail", &body, &mut FakeTransport::default()));
        assert_eq!(message, expected, "{body}");
    }
    let unknown = invalid_input(call(
        "organizeEmail",
        &json!({ "action": "delete", "messageIds": ["m1"] }),
        &mut FakeTransport::default(),
    ));
    assert!(
        unknown.starts_with("body: unknown variant `delete`"),
        "{unknown}"
    );
}
