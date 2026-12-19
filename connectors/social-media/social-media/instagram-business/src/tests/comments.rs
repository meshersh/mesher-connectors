// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use mesher_connectors_kit::fake::FakeTransport;
use serde_json::json;

use crate::tests::{ACCOUNT, COMMENT, MEDIA, answer_of, field, form, param, refuses, sent};

#[test]
fn list_comments_reads_the_newest_posts_comments_in_one_request() {
    let mut transport = FakeTransport::answering([(
        200,
        r#"{"data":[{"id":"17918920912340654","caption":"Stollen season is here #stollen #berlin","permalink":"https://www.instagram.com/p/DSx1AbCdEfG/","timestamp":"2026-12-17T08:00:12+0000","comments_count":2,"comments":{"data":[{"id":"17870913679156914","text":"Do you ship to Hamburg?","timestamp":"2026-12-17T09:12:44+0000","from":{"id":"17841400000000001","username":"hamburg.foodie"},"like_count":2,"hidden":false,"replies":{"data":[{"id":"17873440459141021","text":"@hamburg.foodie Yes, every Tuesday!","timestamp":"2026-12-17T09:40:02+0000","from":{"id":"17841405822304914","username":"examplebakery"},"like_count":0,"hidden":false,"parent_id":"17870913679156914"}]}}]}},{"id":"2","comments_count":80,"comments":{"data":[{"id":"3"}],"paging":{"cursors":{"after":"C"},"next":"https://graph.facebook.com/next"}}},{"id":"4"}]}"#,
    )]);
    let answer = answer_of(
        "listComments",
        &json!({ "accountId": ACCOUNT, "posts": 3, "limit": 25 }),
        &mut transport,
    );
    assert_eq!(
        answer,
        json!({
            "accountId": ACCOUNT,
            "count": 2,
            "comments": [
                {
                    "id": COMMENT,
                    "mediaId": MEDIA,
                    "text": "Do you ship to Hamburg?",
                    "timestamp": "2026-12-17T09:12:44+0000",
                    "from": { "id": "17841400000000001", "username": "hamburg.foodie" },
                    "likes": 2,
                    "hidden": false,
                    "replies": [{
                        "id": "17873440459141021",
                        "text": "@hamburg.foodie Yes, every Tuesday!",
                        "timestamp": "2026-12-17T09:40:02+0000",
                        "from": { "id": ACCOUNT, "username": "examplebakery" },
                        "likes": 0,
                        "hidden": false,
                        "parentId": COMMENT
                    }]
                },
                { "id": "3", "mediaId": "2", "text": "" }
            ],
            "media": [
                {
                    "id": MEDIA,
                    "caption": "Stollen season is here #stollen #berlin",
                    "permalink": "https://www.instagram.com/p/DSx1AbCdEfG/",
                    "timestamp": "2026-12-17T08:00:12+0000",
                    "totalComments": 2,
                    "moreComments": false
                },
                { "id": "2", "totalComments": 80, "moreComments": true },
                { "id": "4", "moreComments": false }
            ]
        })
    );
    assert_eq!(
        sent(&transport, 0),
        "Get https://graph.facebook.com/v27.0/17841405822304914/media"
    );
    assert_eq!(param(&transport, 0, "limit").as_deref(), Some("3"));
    let fields = param(&transport, 0, "fields").unwrap();
    assert!(
        fields.starts_with(
            "id,caption,permalink,timestamp,comments_count,comments.limit(25){id,text,"
        ),
        "{fields}"
    );
}

#[test]
fn list_comments_pages_through_one_posts_comments() {
    let mut transport = FakeTransport::answering([
        (
            200,
            r#"{"data":[{"id":"1","text":"a"}],"paging":{"cursors":{"after":"A"},"next":"https://graph.facebook.com/next"}}"#,
        ),
        (200, r#"{"data":[{"id":"2","text":"b"}]}"#),
    ]);
    let answer = answer_of(
        "listComments",
        &json!({ "mediaId": MEDIA, "limit": 100 }),
        &mut transport,
    );
    assert_eq!(
        answer,
        json!({
            "mediaId": MEDIA,
            "count": 2,
            "comments": [
                { "id": "1", "mediaId": MEDIA, "text": "a" },
                { "id": "2", "mediaId": MEDIA, "text": "b" }
            ]
        })
    );
    assert_eq!(
        sent(&transport, 0),
        "Get https://graph.facebook.com/v27.0/17918920912340654/comments"
    );
    assert_eq!(param(&transport, 0, "limit").as_deref(), Some("50"));
    assert_eq!(param(&transport, 1, "after").as_deref(), Some("A"));
}

#[test]
fn list_comments_checks_its_input() {
    refuses(
        "listComments",
        &json!({ "mediaId": MEDIA, "posts": 2 }),
        "posts reads the account's newest posts",
    );
    refuses(
        "listComments",
        &json!({ "after": "A" }),
        "after reads on through one post's comments",
    );
    refuses(
        "listComments",
        &json!({ "posts": 26 }),
        "posts must be 1 to 25",
    );
    refuses(
        "listComments",
        &json!({ "limit": 51 }),
        "limit must be 1 to 50",
    );
    refuses(
        "listComments",
        &json!({ "mediaId": MEDIA, "limit": 501 }),
        "limit must be 1 to 500",
    );
}

#[test]
fn manage_comment_replies_to_a_comment_or_comments_on_a_post() {
    let mut transport = FakeTransport::answering([(200, r#"{"id":"17873440459141021"}"#)]);
    let answer = answer_of(
        "manageComment",
        &json!({ "action": "reply", "commentId": COMMENT, "message": " @hamburg.foodie Yes, every Tuesday! " }),
        &mut transport,
    );
    assert_eq!(
        answer,
        json!({ "action": "reply", "commentId": COMMENT, "success": true, "replyId": "17873440459141021" })
    );
    assert_eq!(
        sent(&transport, 0),
        "Post https://graph.facebook.com/v27.0/17870913679156914/replies"
    );
    assert_eq!(
        form(&transport, 0),
        vec![(
            "message".to_owned(),
            "@hamburg.foodie Yes, every Tuesday!".to_owned()
        )]
    );

    let mut transport = FakeTransport::answering([(200, r#"{"id":"17873440459141099"}"#)]);
    let answer = answer_of(
        "manageComment",
        &json!({ "action": "reply", "mediaId": MEDIA, "message": "Thanks, all!" }),
        &mut transport,
    );
    assert_eq!(answer["mediaId"], MEDIA);
    assert_eq!(answer.get("commentId"), None);
    assert_eq!(
        sent(&transport, 0),
        "Post https://graph.facebook.com/v27.0/17918920912340654/comments"
    );
}

#[test]
fn manage_comment_hides_unhides_and_deletes() {
    for (action, method, hide) in [
        ("hide", "Post", Some("true")),
        ("unhide", "Post", Some("false")),
        ("delete", "Delete", None),
    ] {
        let mut transport = FakeTransport::answering([(200, r#"{"success":true}"#)]);
        let answer = answer_of(
            "manageComment",
            &json!({ "action": action, "commentId": COMMENT, "message": " " }),
            &mut transport,
        );
        assert_eq!(
            answer,
            json!({ "action": action, "commentId": COMMENT, "success": true })
        );
        assert_eq!(
            sent(&transport, 0),
            format!("{method} https://graph.facebook.com/v27.0/17870913679156914")
        );
        assert_eq!(field(&transport, 0, "hide").as_deref(), hide);
    }
}

#[test]
fn manage_comment_checks_its_input() {
    let long = "x".repeat(2201);
    for (body, needle) in [
        (
            json!({ "action": "reply", "commentId": COMMENT }),
            "reply needs a message",
        ),
        (
            json!({ "action": "reply", "commentId": COMMENT, "message": long }),
            "message is too long",
        ),
        (
            json!({ "action": "reply", "message": "x" }),
            "reply takes a commentId",
        ),
        (
            json!({ "action": "reply", "commentId": COMMENT, "mediaId": MEDIA, "message": "x" }),
            "not both",
        ),
        (json!({ "action": "hide" }), "take a commentId alone"),
        (
            json!({ "action": "hide", "commentId": COMMENT, "mediaId": MEDIA }),
            "alone",
        ),
        (
            json!({ "action": "delete", "commentId": COMMENT, "message": "x" }),
            "alone",
        ),
        (json!({ "action": "hide", "commentId": "x" }), "commentId"),
        (
            json!({ "action": "reply", "mediaId": "x", "message": "x" }),
            "mediaId",
        ),
    ] {
        refuses("manageComment", &body, needle);
    }
}
