// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use mesher_connectors_kit::fake::FakeTransport;
use serde_json::json;

use crate::tests::{PAGE, PAGE_TOKEN, POST, answer_of, field, param, refuses, sent};

#[test]
fn list_posts_reads_published_posts_with_engagement() {
    let mut transport = FakeTransport::answering([
        (200, PAGE_TOKEN),
        (
            200,
            r#"{"data":[{"id":"104729381234567_122101234567890123","message":"Stollen is back","created_time":"2026-12-17T08:00:12+0000","updated_time":"2026-12-17T08:00:12+0000","permalink_url":"https://www.facebook.com/examplebakery/posts/pfbid02Xyz","full_picture":"https://scontent.test/stollen.jpg","status_type":"added_photos","is_published":true,"shares":{"count":9},"comments":{"data":[],"summary":{"order":"ranked","total_count":14,"can_comment":true}},"reactions":{"data":[],"summary":{"total_count":212,"viewer_reaction":"NONE"}}},{"id":"104729381234567_2","story":"Example Bakery updated its cover photo.","shares":{},"comments":{"data":[]},"reactions":{"summary":{}}}],"paging":{"cursors":{"after":"C"},"next":"https://graph.facebook.com/next"}}"#,
        ),
    ]);
    let answer = answer_of(
        "listPosts",
        &json!({ "pageId": PAGE, "limit": 2 }),
        &mut transport,
    );
    assert_eq!(
        answer,
        json!({
            "pageId": PAGE,
            "which": "published",
            "count": 2,
            "posts": [
                {
                    "id": POST,
                    "message": "Stollen is back",
                    "createdTime": "2026-12-17T08:00:12+0000",
                    "updatedTime": "2026-12-17T08:00:12+0000",
                    "permalinkUrl": "https://www.facebook.com/examplebakery/posts/pfbid02Xyz",
                    "picture": "https://scontent.test/stollen.jpg",
                    "type": "added_photos",
                    "published": true,
                    "comments": 14,
                    "reactions": 212,
                    "shares": 9
                },
                { "id": "104729381234567_2", "story": "Example Bakery updated its cover photo." }
            ],
            "next": "C"
        })
    );
    assert_eq!(
        sent(&transport, 1),
        "Get https://graph.facebook.com/v27.0/104729381234567/published_posts"
    );
    assert_eq!(
        param(&transport, 1, "access_token").as_deref(),
        Some("EAAPage")
    );
    assert_eq!(param(&transport, 1, "limit").as_deref(), Some("2"));
    assert!(
        param(&transport, 1, "fields")
            .unwrap()
            .contains("comments.summary(true).limit(0),reactions.summary(true).limit(0)")
    );
}

#[test]
fn list_posts_reads_scheduled_posts_or_the_feed() {
    let mut transport = FakeTransport::answering([
        (200, PAGE_TOKEN),
        (
            200,
            r#"{"data":[{"id":"104729381234567_3","message":"Merry Christmas","is_published":false,"scheduled_publish_time":1798092000.0}]}"#,
        ),
    ]);
    let answer = answer_of(
        "listPosts",
        &json!({ "pageId": PAGE, "which": "scheduled" }),
        &mut transport,
    );
    assert_eq!(answer["which"], "scheduled");
    assert_eq!(
        answer["posts"][0],
        json!({ "id": "104729381234567_3", "message": "Merry Christmas", "published": false, "scheduledPublishTime": 1_798_092_000 })
    );
    assert_eq!(
        sent(&transport, 1),
        "Get https://graph.facebook.com/v27.0/104729381234567/scheduled_posts"
    );
    assert!(
        param(&transport, 1, "fields")
            .unwrap()
            .ends_with("is_published,scheduled_publish_time")
    );

    let mut transport = FakeTransport::answering([(200, PAGE_TOKEN), (200, "{}")]);
    let answer = answer_of(
        "listPosts",
        &json!({ "pageId": PAGE, "which": "feed" }),
        &mut transport,
    );
    assert_eq!(answer["count"], 0);
    assert_eq!(
        sent(&transport, 1),
        "Get https://graph.facebook.com/v27.0/104729381234567/feed"
    );
}

#[test]
fn list_posts_checks_its_input() {
    refuses("listPosts", &json!({ "pageId": PAGE, "limit": 0 }), "limit");
    refuses(
        "listPosts",
        &json!({ "pageId": PAGE, "which": "drafts" }),
        "drafts",
    );
}

#[test]
fn publish_post_posts_text_and_links_now() {
    let mut transport =
        FakeTransport::answering([(200, PAGE_TOKEN), (200, r#"{"id":"104729381234567_9"}"#)]);
    let body = json!({ "pageId": PAGE, "message": "  Holiday hours  ", "link": " https://example.com/hours " });
    let answer = answer_of("publishPost", &body, &mut transport);
    assert_eq!(
        answer,
        json!({
            "pageId": PAGE,
            "postId": "104729381234567_9",
            "scheduled": false,
            "permalinkUrl": "https://www.facebook.com/104729381234567_9"
        })
    );
    assert_eq!(
        sent(&transport, 1),
        "Post https://graph.facebook.com/v27.0/104729381234567/feed"
    );
    assert_eq!(
        param(&transport, 1, "access_token").as_deref(),
        Some("EAAPage")
    );
    assert_eq!(
        field(&transport, 1, "message").as_deref(),
        Some("Holiday hours")
    );
    assert_eq!(
        field(&transport, 1, "link").as_deref(),
        Some("https://example.com/hours")
    );
    assert_eq!(field(&transport, 1, "published"), None);
    assert_eq!(
        transport.header(1, "content-type"),
        Some("application/x-www-form-urlencoded")
    );
}

#[test]
fn publish_post_schedules_a_post() {
    let mut transport =
        FakeTransport::answering([(200, PAGE_TOKEN), (200, r#"{"id":"104729381234567_9"}"#)]);
    let body = json!({ "pageId": PAGE, "message": "Merry Christmas", "scheduledTime": "2026-12-24T07:00:00+01:00" });
    let answer = answer_of("publishPost", &body, &mut transport);
    assert_eq!(
        answer,
        json!({
            "pageId": PAGE,
            "postId": "104729381234567_9",
            "scheduled": true,
            "scheduledPublishTime": 1_798_092_000
        })
    );
    assert_eq!(field(&transport, 1, "published").as_deref(), Some("false"));
    assert_eq!(
        field(&transport, 1, "scheduled_publish_time").as_deref(),
        Some("1798092000")
    );
    assert_eq!(field(&transport, 1, "unpublished_content_type"), None);
}

#[test]
fn publish_post_posts_one_photo_with_its_caption() {
    let mut transport = FakeTransport::answering([
        (200, PAGE_TOKEN),
        (200, r#"{"id":"555","post_id":"104729381234567_556"}"#),
    ]);
    let body = json!({ "pageId": PAGE, "message": "Fresh", "photoUrls": ["https://example.com/a.jpg"], "scheduledTime": 1_798_092_000 });
    let answer = answer_of("publishPost", &body, &mut transport);
    assert_eq!(
        answer,
        json!({
            "pageId": PAGE,
            "postId": "104729381234567_556",
            "photoIds": ["555"],
            "scheduled": true,
            "scheduledPublishTime": 1_798_092_000
        })
    );
    assert_eq!(
        sent(&transport, 1),
        "Post https://graph.facebook.com/v27.0/104729381234567/photos"
    );
    assert_eq!(
        field(&transport, 1, "url").as_deref(),
        Some("https://example.com/a.jpg")
    );
    assert_eq!(field(&transport, 1, "caption").as_deref(), Some("Fresh"));
    assert_eq!(field(&transport, 1, "published").as_deref(), Some("false"));
    assert_eq!(
        field(&transport, 1, "scheduled_publish_time").as_deref(),
        Some("1798092000")
    );

    // A photo published now without a caption; Graph may leave out post_id.
    let mut transport = FakeTransport::answering([(200, PAGE_TOKEN), (200, r#"{"id":"555"}"#)]);
    let body = json!({ "pageId": PAGE, "photoUrls": ["http://example.com/a.jpg"] });
    let answer = answer_of("publishPost", &body, &mut transport);
    assert_eq!(
        answer,
        json!({ "pageId": PAGE, "photoIds": ["555"], "scheduled": false })
    );
    assert_eq!(field(&transport, 1, "caption"), None);
    assert_eq!(field(&transport, 1, "published"), None);
}

#[test]
fn publish_post_makes_one_post_of_several_photos() {
    let mut transport = FakeTransport::answering([
        (200, PAGE_TOKEN),
        (200, r#"{"id":"701"}"#),
        (200, r#"{"id":"702"}"#),
        (200, r#"{"id":"104729381234567_703"}"#),
    ]);
    let body = json!({
        "pageId": PAGE,
        "message": "Two stollen",
        "photoUrls": ["https://example.com/1.jpg", "https://example.com/2.jpg"],
        "scheduledTime": "2026-12-24T06:00:00Z"
    });
    let answer = answer_of("publishPost", &body, &mut transport);
    assert_eq!(
        answer,
        json!({
            "pageId": PAGE,
            "postId": "104729381234567_703",
            "photoIds": ["701", "702"],
            "scheduled": true,
            "scheduledPublishTime": 1_798_092_000
        })
    );
    for n in [1, 2] {
        assert_eq!(
            sent(&transport, n),
            "Post https://graph.facebook.com/v27.0/104729381234567/photos"
        );
        assert_eq!(field(&transport, n, "published").as_deref(), Some("false"));
        assert_eq!(field(&transport, n, "temporary").as_deref(), Some("true"));
    }
    assert_eq!(
        field(&transport, 2, "url").as_deref(),
        Some("https://example.com/2.jpg")
    );
    assert_eq!(
        sent(&transport, 3),
        "Post https://graph.facebook.com/v27.0/104729381234567/feed"
    );
    assert_eq!(
        field(&transport, 3, "attached_media[0]").as_deref(),
        Some(r#"{"media_fbid":"701"}"#)
    );
    assert_eq!(
        field(&transport, 3, "attached_media[1]").as_deref(),
        Some(r#"{"media_fbid":"702"}"#)
    );
    assert_eq!(
        field(&transport, 3, "unpublished_content_type").as_deref(),
        Some("SCHEDULED")
    );
    assert_eq!(field(&transport, 3, "published").as_deref(), Some("false"));

    // Published now: the photos are not temporary.
    let mut transport = FakeTransport::answering([
        (200, PAGE_TOKEN),
        (200, r#"{"id":"701"}"#),
        (200, r#"{"id":"702"}"#),
        (200, r#"{"id":"104729381234567_703"}"#),
    ]);
    let body = json!({ "pageId": PAGE, "photoUrls": ["https://example.com/1.jpg", "https://example.com/2.jpg"] });
    let answer = answer_of("publishPost", &body, &mut transport);
    assert_eq!(
        answer["permalinkUrl"],
        "https://www.facebook.com/104729381234567_703"
    );
    assert_eq!(field(&transport, 1, "temporary"), None);
    assert_eq!(field(&transport, 3, "published"), None);
    assert_eq!(field(&transport, 3, "message"), None);
}

#[test]
fn publish_post_checks_its_input() {
    let photos: Vec<String> = (0..11)
        .map(|n| format!("https://example.com/{n}.jpg"))
        .collect();
    let cases = [
        (
            json!({ "pageId": PAGE }),
            "give a message, a link or photoUrls",
        ),
        (json!({ "pageId": PAGE, "message": "  " }), "give a message"),
        (
            json!({ "pageId": PAGE, "link": "example.com" }),
            "link \"example.com\"",
        ),
        (
            json!({ "pageId": PAGE, "photoUrls": ["https://a b"] }),
            "photoUrls",
        ),
        (
            json!({ "pageId": PAGE, "photoUrls": photos }),
            "at most 10 photos",
        ),
        (
            json!({ "pageId": PAGE, "link": "https://a.test", "photoUrls": ["https://a.test/1.jpg"] }),
            "not both",
        ),
        (
            json!({ "pageId": PAGE, "message": "x", "scheduledTime": "soon" }),
            "scheduledTime",
        ),
        (json!({ "pageId": "x", "message": "x" }), "pageId"),
    ];
    for (body, needle) in cases {
        refuses("publishPost", &body, needle);
    }
}

#[test]
fn manage_post_edits_or_deletes() {
    let ok = r#"{"success":true}"#;
    let mut transport = FakeTransport::answering([(200, PAGE_TOKEN), (200, ok)]);
    let body = json!({ "pageId": PAGE, "postId": POST, "action": "edit", "message": "New text", "isAiGenerated": false });
    let answer = answer_of("managePost", &body, &mut transport);
    assert_eq!(
        answer,
        json!({ "pageId": PAGE, "postId": POST, "action": "edit", "success": true })
    );
    assert_eq!(
        sent(&transport, 1),
        format!("Post https://graph.facebook.com/v27.0/{POST}")
    );
    assert_eq!(field(&transport, 1, "message").as_deref(), Some("New text"));
    assert_eq!(
        field(&transport, 1, "is_ai_generated").as_deref(),
        Some("false")
    );

    let mut transport = FakeTransport::answering([(200, PAGE_TOKEN), (200, ok)]);
    let body = json!({ "pageId": PAGE, "postId": POST, "action": "delete" });
    let answer = answer_of("managePost", &body, &mut transport);
    assert_eq!(answer["action"], "delete");
    assert_eq!(
        sent(&transport, 1),
        format!("Delete https://graph.facebook.com/v27.0/{POST}")
    );
    assert_eq!(
        param(&transport, 1, "access_token").as_deref(),
        Some("EAAPage")
    );
}

#[test]
fn manage_post_checks_its_input() {
    let cases = [
        (
            json!({ "pageId": PAGE, "postId": POST, "action": "edit" }),
            "edit needs a message or isAiGenerated",
        ),
        (
            json!({ "pageId": PAGE, "postId": POST, "action": "delete", "message": "x" }),
            "delete takes no message",
        ),
        (
            json!({ "pageId": PAGE, "postId": "abc", "action": "delete" }),
            "postId",
        ),
        (
            json!({ "pageId": "abc", "postId": POST, "action": "delete" }),
            "pageId",
        ),
        (
            json!({ "pageId": PAGE, "postId": POST, "action": "pin" }),
            "pin",
        ),
    ];
    for (body, needle) in cases {
        refuses("managePost", &body, needle);
    }
}
