// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use mesher_connectors_kit::fake::FakeTransport;
use serde_json::json;

use crate::tests::{ACCOUNT, answer_of, param, refuses, sent, tool_error_of};

#[test]
fn search_hashtag_finds_the_hashtag_and_reads_its_recent_posts() {
    let mut transport = FakeTransport::answering([
        (200, r#"{"data":[{"id":"17843857450040591"}]}"#),
        (
            200,
            r#"{"data":[{"id":"17880997618081620","caption":"First stollen of the year #stollen","media_type":"IMAGE","media_url":"https://scontent.cdninstagram.com/v/t51/first-stollen.jpg","permalink":"https://www.instagram.com/p/DSyQ2xYzAbC/","timestamp":"2026-12-18T07:31:09+0000","like_count":57,"comments_count":4}],"paging":{"cursors":{"after":"NTAyYmE4"},"next":"https://graph.facebook.com/next"}}"#,
        ),
    ]);
    let answer = answer_of(
        "searchHashtag",
        &json!({ "accountId": ACCOUNT, "hashtag": "#stollen", "sort": "recent", "limit": 1 }),
        &mut transport,
    );
    assert_eq!(
        answer,
        json!({
            "accountId": ACCOUNT,
            "hashtag": "stollen",
            "hashtagId": "17843857450040591",
            "sort": "recent",
            "count": 1,
            "media": [{
                "id": "17880997618081620",
                "caption": "First stollen of the year #stollen",
                "mediaType": "IMAGE",
                "mediaUrl": "https://scontent.cdninstagram.com/v/t51/first-stollen.jpg",
                "permalink": "https://www.instagram.com/p/DSyQ2xYzAbC/",
                "timestamp": "2026-12-18T07:31:09+0000",
                "likes": 57,
                "comments": 4
            }],
            "next": "NTAyYmE4"
        })
    );
    assert_eq!(
        sent(&transport, 0),
        "Get https://graph.facebook.com/v27.0/ig_hashtag_search"
    );
    assert_eq!(param(&transport, 0, "user_id").as_deref(), Some(ACCOUNT));
    assert_eq!(param(&transport, 0, "q").as_deref(), Some("stollen"));
    assert_eq!(
        sent(&transport, 1),
        "Get https://graph.facebook.com/v27.0/17843857450040591/recent_media"
    );
    assert_eq!(param(&transport, 1, "user_id").as_deref(), Some(ACCOUNT));
    assert_eq!(param(&transport, 1, "limit").as_deref(), Some("1"));
}

#[test]
fn search_hashtag_reads_top_posts_by_default() {
    let mut transport = FakeTransport::answering([
        (200, r#"{"data":[{"id":"17843857450040591"}]}"#),
        (200, r#"{"data":[]}"#),
    ]);
    let answer = answer_of(
        "searchHashtag",
        &json!({ "accountId": ACCOUNT, "hashtag": "Weihnachtsbäckerei_2026" }),
        &mut transport,
    );
    assert_eq!(answer["sort"], "top");
    assert_eq!(
        sent(&transport, 1),
        "Get https://graph.facebook.com/v27.0/17843857450040591/top_media"
    );
    assert_eq!(
        param(&transport, 0, "q").as_deref(),
        Some("Weihnachtsbäckerei_2026")
    );
}

#[test]
fn search_hashtag_says_when_instagram_has_no_such_hashtag() {
    let answer = tool_error_of(
        "searchHashtag",
        &json!({ "accountId": ACCOUNT, "hashtag": "qqqzzz" }),
        &[(200, r#"{"data":[]}"#)],
    );
    assert_eq!(answer, "Instagram found no hashtag #qqqzzz");
    let long = "a".repeat(101);
    for bad in ["", "#", "two words", "🎄", "a#b", long.as_str()] {
        refuses("searchHashtag", &json!({ "hashtag": bad }), "hashtag");
    }
    refuses(
        "searchHashtag",
        &json!({ "hashtag": "stollen", "limit": 201 }),
        "limit must be 1 to 200",
    );
}
