// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use mesher_connectors_kit::fake::FakeTransport;
use serde_json::json;

use crate::tests::{answer_of, param, refuses, sent};

#[test]
fn list_pages_reads_me_accounts_with_audience_and_tasks() {
    let mut transport = FakeTransport::answering([(
        200,
        r#"{"data":[{"id":"104729381234567","name":"Example Bakery","category":"Bakery","username":"examplebakery","link":"https://www.facebook.com/examplebakery","followers_count":12480,"fan_count":11950,"tasks":["CREATE_CONTENT","MODERATE"]},{"id":"104729381234999"}],"paging":{"cursors":{"after":"B"}}}"#,
    )]);
    let answer = answer_of("listPages", &json!({}), &mut transport);
    assert_eq!(
        answer,
        json!({
            "count": 2,
            "pages": [
                {
                    "id": "104729381234567",
                    "name": "Example Bakery",
                    "category": "Bakery",
                    "username": "examplebakery",
                    "link": "https://www.facebook.com/examplebakery",
                    "followers": 12480,
                    "fans": 11950,
                    "tasks": ["CREATE_CONTENT", "MODERATE"]
                },
                { "id": "104729381234999", "name": "", "tasks": [] }
            ]
        })
    );
    assert_eq!(
        sent(&transport, 0),
        "Get https://graph.facebook.com/v27.0/me/accounts"
    );
    assert_eq!(
        param(&transport, 0, "fields").as_deref(),
        Some("id,name,category,username,link,followers_count,fan_count,tasks")
    );
    assert_eq!(param(&transport, 0, "limit").as_deref(), Some("100"));
    assert_eq!(param(&transport, 0, "access_token"), None);
}

#[test]
fn list_pages_follows_the_cursor_up_to_the_limit() {
    let mut transport = FakeTransport::answering([
        (
            200,
            r#"{"data":[{"id":"1"},{"id":"2"}],"paging":{"cursors":{"after":"A"},"next":"https://graph.facebook.com/next"}}"#,
        ),
        (
            200,
            r#"{"data":[{"id":"3"}],"paging":{"cursors":{"after":"B"},"next":"https://graph.facebook.com/next"}}"#,
        ),
    ]);
    let answer = answer_of(
        "listPages",
        &json!({ "limit": 3, "after": " Z " }),
        &mut transport,
    );
    assert_eq!(answer["count"], 3);
    assert_eq!(answer["next"], "B");
    assert_eq!(param(&transport, 0, "after").as_deref(), Some("Z"));
    assert_eq!(param(&transport, 0, "limit").as_deref(), Some("3"));
    assert_eq!(param(&transport, 1, "after").as_deref(), Some("A"));
    assert_eq!(param(&transport, 1, "limit").as_deref(), Some("1"));

    // An empty page ends the list even when Graph offers a next one; a
    // blank cursor starts from the top.
    let mut transport = FakeTransport::answering([(
        200,
        r#"{"data":[],"paging":{"cursors":{"after":"A"},"next":"https://graph.facebook.com/next"}}"#,
    )]);
    let answer = answer_of("listPages", &json!({ "after": " " }), &mut transport);
    assert_eq!(answer, json!({ "count": 0, "pages": [] }));
    assert_eq!(param(&transport, 0, "after"), None);

    // Paging without cursors ends the list too.
    let mut transport = FakeTransport::answering([(
        200,
        r#"{"data":[{"id":"1"}],"paging":{"next":"https://graph.facebook.com/next"}}"#,
    )]);
    let answer = answer_of("listPages", &json!({}), &mut transport);
    assert_eq!(answer.get("next"), None);
}

#[test]
fn list_pages_checks_its_limit() {
    refuses(
        "listPages",
        &json!({ "limit": 0 }),
        "limit must be 1 to 500",
    );
    refuses(
        "listPages",
        &json!({ "limit": 501 }),
        "limit must be 1 to 500",
    );
}
