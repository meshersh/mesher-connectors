// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use mesher_connectors_kit::fake::FakeTransport;
use serde_json::json;

use crate::tests::{ACCOUNT, MEDIA, answer_of, field, param, refuses, sent};

#[test]
fn list_media_reads_posts_and_reels_with_their_engagement() {
    let mut transport = FakeTransport::answering([(
        200,
        r#"{"data":[{"id":"17918920912340654","caption":"Stollen season is here #stollen #berlin","media_type":"CAROUSEL_ALBUM","media_product_type":"FEED","permalink":"https://www.instagram.com/p/DSx1AbCdEfG/","timestamp":"2026-12-17T08:00:12+0000","like_count":418,"comments_count":23,"is_comment_enabled":true,"children":{"data":[{"id":"17918920912340655","media_type":"IMAGE","media_url":"https://scontent.cdninstagram.com/v/t51/stollen-1.jpg"},{"id":"17918920912340656","media_type":"VIDEO","media_url":"https://scontent.cdninstagram.com/v/t51/stollen-2.mp4","thumbnail_url":"https://scontent.cdninstagram.com/v/t51/stollen-2.jpg"}]}}],"paging":{"cursors":{"after":"QVFIUmlwbnFsM3N2cV9lZAFdC"},"next":"https://graph.facebook.com/next"}}"#,
    )]);
    let answer = answer_of(
        "listMedia",
        &json!({ "accountId": ACCOUNT, "limit": 1 }),
        &mut transport,
    );
    assert_eq!(
        answer,
        json!({
            "accountId": ACCOUNT,
            "source": "media",
            "count": 1,
            "media": [{
                "id": MEDIA,
                "caption": "Stollen season is here #stollen #berlin",
                "mediaType": "CAROUSEL_ALBUM",
                "productType": "FEED",
                "permalink": "https://www.instagram.com/p/DSx1AbCdEfG/",
                "timestamp": "2026-12-17T08:00:12+0000",
                "likes": 418,
                "comments": 23,
                "commentsEnabled": true,
                "children": [
                    { "id": "17918920912340655", "mediaType": "IMAGE", "mediaUrl": "https://scontent.cdninstagram.com/v/t51/stollen-1.jpg" },
                    { "id": "17918920912340656", "mediaType": "VIDEO", "mediaUrl": "https://scontent.cdninstagram.com/v/t51/stollen-2.mp4", "thumbnailUrl": "https://scontent.cdninstagram.com/v/t51/stollen-2.jpg" }
                ]
            }],
            "next": "QVFIUmlwbnFsM3N2cV9lZAFdC"
        })
    );
    assert_eq!(
        sent(&transport, 0),
        "Get https://graph.facebook.com/v27.0/17841405822304914/media"
    );
    assert_eq!(param(&transport, 0, "limit").as_deref(), Some("1"));
    assert!(
        param(&transport, 0, "fields")
            .unwrap()
            .ends_with("children{id,media_type,media_url,thumbnail_url}")
    );
}

#[test]
fn list_media_pages_through_a_range() {
    let mut transport = FakeTransport::answering([
        (
            200,
            r#"{"data":[{"id":"1"},{"id":"2"}],"paging":{"cursors":{"after":"A"},"next":"https://graph.facebook.com/next"}}"#,
        ),
        (
            200,
            r#"{"data":[{"id":"3"}],"paging":{"cursors":{"after":"B"}}}"#,
        ),
    ]);
    let answer = answer_of(
        "listMedia",
        &json!({ "accountId": ACCOUNT, "since": "2026-12-01", "until": 1_798_000_000, "limit": 60, "after": "Z" }),
        &mut transport,
    );
    assert_eq!(answer["count"], 3);
    assert_eq!(answer.get("next"), None);
    assert_eq!(param(&transport, 0, "since").as_deref(), Some("1796083200"));
    assert_eq!(param(&transport, 0, "until").as_deref(), Some("1798000000"));
    assert_eq!(param(&transport, 0, "after").as_deref(), Some("Z"));
    assert_eq!(param(&transport, 0, "limit").as_deref(), Some("50"));
    assert_eq!(param(&transport, 1, "after").as_deref(), Some("A"));
    assert_eq!(param(&transport, 1, "limit").as_deref(), Some("50"));
}

#[test]
fn list_media_stops_at_the_limit_or_an_empty_page() {
    // Tags give cursors without a next link: a full page means more.
    let mut transport = FakeTransport::answering([(
        200,
        r#"{"data":[{"id":"1","username":"hamburg.foodie"},{"id":"2"}],"paging":{"cursors":{"after":"A"}}}"#,
    )]);
    let answer = answer_of(
        "listMedia",
        &json!({ "accountId": ACCOUNT, "source": "tagged", "limit": 2 }),
        &mut transport,
    );
    assert_eq!(answer["source"], "tagged");
    assert_eq!(answer["media"][0]["username"], "hamburg.foodie");
    assert_eq!(answer["next"], "A");
    assert_eq!(
        sent(&transport, 0),
        "Get https://graph.facebook.com/v27.0/17841405822304914/tags"
    );

    let mut transport = FakeTransport::answering([(
        200,
        r#"{"data":[],"paging":{"cursors":{"after":"A"},"next":"https://graph.facebook.com/next"}}"#,
    )]);
    let answer = answer_of(
        "listMedia",
        &json!({ "accountId": ACCOUNT, "source": "stories" }),
        &mut transport,
    );
    assert_eq!(answer["count"], 0);
    assert_eq!(answer.get("next"), None);
    assert_eq!(
        sent(&transport, 0),
        "Get https://graph.facebook.com/v27.0/17841405822304914/stories"
    );

    let mut transport = FakeTransport::answering([(200, r#"{"data":[{"id":"1"}],"paging":{}}"#)]);
    let answer = answer_of(
        "listMedia",
        &json!({ "accountId": ACCOUNT, "limit": 1 }),
        &mut transport,
    );
    assert_eq!(answer.get("next"), None);

    refuses(
        "listMedia",
        &json!({ "source": "stories", "since": "2026-12-01" }),
        "since and until narrow source media only",
    );
}

#[test]
fn manage_media_turns_comments_on_or_off_and_deletes() {
    for (action, enabled) in [("enableComments", "true"), ("disableComments", "false")] {
        let mut transport = FakeTransport::answering([(200, r#"{"success":true}"#)]);
        let answer = answer_of(
            "manageMedia",
            &json!({ "mediaId": MEDIA, "action": action }),
            &mut transport,
        );
        assert_eq!(
            answer,
            json!({ "mediaId": MEDIA, "action": action, "success": true })
        );
        assert_eq!(
            sent(&transport, 0),
            "Post https://graph.facebook.com/v27.0/17918920912340654"
        );
        assert_eq!(
            field(&transport, 0, "comment_enabled").as_deref(),
            Some(enabled)
        );
        assert_eq!(
            transport.header(0, "content-type"),
            Some("application/x-www-form-urlencoded")
        );
    }
    let mut transport =
        FakeTransport::answering([(200, r#"{"success":true,"deleted_id":"17918920912340654"}"#)]);
    let answer = answer_of(
        "manageMedia",
        &json!({ "mediaId": MEDIA, "action": "delete" }),
        &mut transport,
    );
    assert_eq!(answer["action"], "delete");
    assert_eq!(
        sent(&transport, 0),
        "Delete https://graph.facebook.com/v27.0/17918920912340654"
    );
}
