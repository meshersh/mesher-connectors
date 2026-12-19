// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use mesher_connectors_kit::fake::FakeTransport;
use serde_json::json;

use crate::tests::{COMMENT, PAGE, PAGE_TOKEN, POST, answer_of, field, param, refuses, sent};

const COMMENTS: &str = r#"{"data":[{"id":"122101234567890123_987654321098777","message":"Is there a gluten-free one?","created_time":"2026-12-17T10:02:40+0000","from":{"id":"7301234567890123","name":"Ana Muster"},"like_count":2,"comment_count":0,"is_hidden":false,"can_hide":true,"can_remove":true,"can_reply_privately":true,"permalink_url":"https://www.facebook.com/x?comment_id=987654321098777","parent":{"id":"122101234567890123_987654321098700"},"attachment":{"type":"photo","url":"https://www.facebook.com/photo"}},{"id":"122101234567890123_987654321098765"}],"paging":{"cursors":{"after":"D"},"next":"https://graph.facebook.com/next"},"summary":{"order":"reverse_chronological","total_count":14}}"#;

#[test]
fn list_comments_reads_one_post() {
    let mut transport = FakeTransport::answering([(200, PAGE_TOKEN), (200, COMMENTS)]);
    let body = json!({ "pageId": PAGE, "objectId": POST, "filter": "toplevel", "order": "chronological", "limit": 2 });
    let answer = answer_of("listComments", &body, &mut transport);
    assert_eq!(
        answer,
        json!({
            "pageId": PAGE,
            "objectId": POST,
            "filter": "toplevel",
            "order": "chronological",
            "count": 2,
            "comments": [
                {
                    "id": "122101234567890123_987654321098777",
                    "message": "Is there a gluten-free one?",
                    "createdTime": "2026-12-17T10:02:40+0000",
                    "from": { "id": "7301234567890123", "name": "Ana Muster" },
                    "likes": 2,
                    "replies": 0,
                    "hidden": false,
                    "canHide": true,
                    "canRemove": true,
                    "canReplyPrivately": true,
                    "parentId": "122101234567890123_987654321098700",
                    "attachment": { "type": "photo", "url": "https://www.facebook.com/photo" },
                    "permalinkUrl": "https://www.facebook.com/x?comment_id=987654321098777"
                },
                { "id": "122101234567890123_987654321098765", "message": "" }
            ],
            "next": "D"
        })
    );
    assert_eq!(
        sent(&transport, 1),
        format!("Get https://graph.facebook.com/v27.0/{POST}/comments")
    );
    assert_eq!(param(&transport, 1, "filter").as_deref(), Some("toplevel"));
    assert_eq!(
        param(&transport, 1, "order").as_deref(),
        Some("chronological")
    );
    assert_eq!(param(&transport, 1, "limit").as_deref(), Some("2"));
    assert_eq!(
        param(&transport, 1, "access_token").as_deref(),
        Some("EAAPage")
    );
    assert!(
        param(&transport, 1, "fields")
            .unwrap()
            .contains("from{id,name}")
    );
}

#[test]
fn list_comments_reads_the_newest_posts_at_once() {
    let mut transport = FakeTransport::answering([
        (200, PAGE_TOKEN),
        (
            200,
            r#"{"data":[{"id":"104729381234567_122101234567890123","message":"Stollen","created_time":"2026-12-17T08:00:12+0000","permalink_url":"https://www.facebook.com/p"},{"id":"104729381234567_2"}]}"#,
        ),
        (200, COMMENTS),
        (200, r#"{"data":[]}"#),
    ]);
    let answer = answer_of(
        "listComments",
        &json!({ "pageId": PAGE, "posts": 2, "limit": 150 }),
        &mut transport,
    );
    assert_eq!(answer["filter"], "stream");
    assert_eq!(answer["order"], "reverse_chronological");
    assert_eq!(answer["count"], 2);
    assert_eq!(answer["comments"][0]["postId"], POST);
    assert_eq!(answer.get("next"), None);
    assert_eq!(answer.get("objectId"), None);
    assert_eq!(
        answer["posts"],
        json!([
            {
                "id": POST,
                "message": "Stollen",
                "createdTime": "2026-12-17T08:00:12+0000",
                "permalinkUrl": "https://www.facebook.com/p",
                "totalComments": 14,
                "moreComments": true
            },
            { "id": "104729381234567_2", "moreComments": false }
        ])
    );
    assert_eq!(
        sent(&transport, 1),
        "Get https://graph.facebook.com/v27.0/104729381234567/published_posts"
    );
    assert_eq!(param(&transport, 1, "limit").as_deref(), Some("2"));
    assert_eq!(param(&transport, 2, "limit").as_deref(), Some("100"));
    assert_eq!(param(&transport, 2, "summary").as_deref(), Some("true"));
    assert_eq!(param(&transport, 2, "filter").as_deref(), Some("stream"));
    assert_eq!(
        param(&transport, 2, "order").as_deref(),
        Some("reverse_chronological")
    );
    assert_eq!(
        sent(&transport, 3),
        "Get https://graph.facebook.com/v27.0/104729381234567_2/comments"
    );
}

#[test]
fn list_comments_checks_its_input() {
    let cases = [
        (
            json!({ "pageId": PAGE, "objectId": POST, "posts": 3 }),
            "leave it out with objectId",
        ),
        (
            json!({ "pageId": PAGE, "posts": 26 }),
            "posts must be 1 to 25",
        ),
        (
            json!({ "pageId": PAGE, "limit": 501 }),
            "limit must be 1 to 500",
        ),
        (json!({ "pageId": PAGE, "objectId": "x" }), "objectId"),
        (json!({ "pageId": PAGE, "filter": "all" }), "all"),
        (json!({ "pageId": PAGE, "order": "newest" }), "newest"),
        (json!({ "pageId": "x" }), "pageId"),
    ];
    for (body, needle) in cases {
        refuses("listComments", &body, needle);
    }
}

#[test]
fn manage_comment_replies_as_the_page() {
    let mut transport = FakeTransport::answering([
        (200, PAGE_TOKEN),
        (200, r#"{"id":"122101234567890123_987654321099001"}"#),
    ]);
    let body =
        json!({ "pageId": PAGE, "commentId": COMMENT, "action": "reply", "message": " Yes! " });
    let answer = answer_of("manageComment", &body, &mut transport);
    assert_eq!(
        answer,
        json!({
            "pageId": PAGE,
            "commentId": COMMENT,
            "action": "reply",
            "success": true,
            "replyId": "122101234567890123_987654321099001"
        })
    );
    assert_eq!(
        sent(&transport, 1),
        format!("Post https://graph.facebook.com/v27.0/{COMMENT}/comments")
    );
    assert_eq!(field(&transport, 1, "message").as_deref(), Some("Yes!"));
    assert_eq!(
        param(&transport, 1, "access_token").as_deref(),
        Some("EAAPage")
    );
}

#[test]
fn manage_comment_hides_unhides_and_deletes() {
    let ok = r#"{"success":true}"#;
    for (action, hidden) in [("hide", "true"), ("unhide", "false")] {
        let mut transport = FakeTransport::answering([(200, PAGE_TOKEN), (200, ok)]);
        let body = json!({ "pageId": PAGE, "commentId": COMMENT, "action": action });
        let answer = answer_of("manageComment", &body, &mut transport);
        assert_eq!(
            answer,
            json!({ "pageId": PAGE, "commentId": COMMENT, "action": action, "success": true })
        );
        assert_eq!(
            sent(&transport, 1),
            format!("Post https://graph.facebook.com/v27.0/{COMMENT}")
        );
        assert_eq!(field(&transport, 1, "is_hidden").as_deref(), Some(hidden));
    }

    let mut transport = FakeTransport::answering([(200, PAGE_TOKEN), (200, ok)]);
    let body = json!({ "pageId": PAGE, "commentId": COMMENT, "action": "delete", "message": " " });
    answer_of("manageComment", &body, &mut transport);
    assert_eq!(
        sent(&transport, 1),
        format!("Delete https://graph.facebook.com/v27.0/{COMMENT}")
    );
}

#[test]
fn manage_comment_checks_its_input() {
    let cases = [
        (
            json!({ "pageId": PAGE, "commentId": COMMENT, "action": "reply" }),
            "reply needs a message",
        ),
        (
            json!({ "pageId": PAGE, "commentId": COMMENT, "action": "hide", "message": "x" }),
            "only reply takes a message",
        ),
        (
            json!({ "pageId": PAGE, "commentId": "x", "action": "hide" }),
            "commentId",
        ),
        (
            json!({ "pageId": "x", "commentId": COMMENT, "action": "hide" }),
            "pageId",
        ),
        (
            json!({ "pageId": PAGE, "commentId": COMMENT, "action": "like" }),
            "like",
        ),
    ];
    for (body, needle) in cases {
        refuses("manageComment", &body, needle);
    }
}
