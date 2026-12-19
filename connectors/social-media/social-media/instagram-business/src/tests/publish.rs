// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use mesher_connectors_kit::fake::{FakeSettings, FakeTransport};
use serde_json::{Value, json};

use crate::tests::{
    ACCOUNT, MEDIA, Paused, call_with, field, form, param, refuses, sent, structured_of,
    tool_error_of,
};

const FINISHED: &str = r#"{"status_code":"FINISHED","id":"1"}"#;
const IN_PROGRESS: &str = r#"{"status_code":"IN_PROGRESS","id":"1"}"#;
const LINK: &str =
    r#"{"permalink":"https://www.instagram.com/p/DSx1AbCdEfG/","id":"17918920912340654"}"#;

/// Publishes `body` with `answers`: the answer and the pauses taken.
fn publish(body: &Value, transport: &mut FakeTransport) -> (Value, Vec<u64>) {
    let mut paused = Paused::default();
    let answer = call_with(
        "publishPost",
        body,
        transport,
        &FakeSettings::default(),
        &mut paused,
    )
    .expect("the call");
    (structured_of(&answer), paused.0)
}

fn pairs(fields: &[(&str, &str)]) -> Vec<(String, String)> {
    fields
        .iter()
        .map(|(key, value)| ((*key).to_owned(), (*value).to_owned()))
        .collect()
}

#[test]
fn publish_post_makes_publishes_and_links_a_carousel() {
    let mut transport = FakeTransport::answering([
        (200, r#"{"id":"17889455560051442"}"#),
        (200, r#"{"id":"17889455560051443"}"#),
        (200, FINISHED),
        (200, FINISHED),
        (200, r#"{"id":"17889455560051444"}"#),
        (200, IN_PROGRESS),
        (200, FINISHED),
        (200, r#"{"id":"17918920912340654"}"#),
        (200, LINK),
    ]);
    let (answer, pauses) = publish(
        &json!({
            "accountId": ACCOUNT,
            "media": [
                {
                    "imageUrl": " https://examplebakery.test/img/stollen-1.jpg ",
                    "altText": "A sliced stollen on a board",
                    "userTags": [{ "username": "@hamburg.foodie", "x": 0.5, "y": 0.25 }]
                },
                { "videoUrl": "https://examplebakery.test/video/shaping.mp4", "userTags": [{ "username": "baker.jo" }] }
            ],
            "caption": "Stollen season is here #stollen #berlin",
            "locationId": "110843418940484",
            "collaborators": ["berlin.eats"],
            "isAiGenerated": false
        }),
        &mut transport,
    );
    assert_eq!(
        answer,
        json!({
            "accountId": ACCOUNT,
            "kind": "feed",
            "status": "PUBLISHED",
            "mediaId": MEDIA,
            "permalink": "https://www.instagram.com/p/DSx1AbCdEfG/",
            "containerId": "17889455560051444",
            "childContainerIds": ["17889455560051442", "17889455560051443"],
            "waitedSeconds": 3
        })
    );
    assert_eq!(pauses, vec![3]);
    assert_eq!(
        sent(&transport, 0),
        "Post https://graph.facebook.com/v27.0/17841405822304914/media"
    );
    assert_eq!(
        form(&transport, 0),
        pairs(&[
            ("image_url", "https://examplebakery.test/img/stollen-1.jpg"),
            ("is_carousel_item", "true"),
            ("alt_text", "A sliced stollen on a board"),
            (
                "user_tags",
                r#"[{"username":"hamburg.foodie","x":0.5,"y":0.25}]"#
            ),
        ])
    );
    assert_eq!(
        form(&transport, 1),
        pairs(&[
            ("video_url", "https://examplebakery.test/video/shaping.mp4"),
            ("media_type", "VIDEO"),
            ("is_carousel_item", "true"),
            ("user_tags", r#"[{"username":"baker.jo"}]"#),
        ])
    );
    assert_eq!(
        sent(&transport, 2),
        "Get https://graph.facebook.com/v27.0/17889455560051442"
    );
    assert_eq!(
        param(&transport, 2, "fields").as_deref(),
        Some("status_code,status")
    );
    assert_eq!(
        form(&transport, 4),
        pairs(&[
            ("media_type", "CAROUSEL"),
            ("caption", "Stollen season is here #stollen #berlin"),
            ("location_id", "110843418940484"),
            ("collaborators", r#"["berlin.eats"]"#),
            ("is_ai_generated", "false"),
            ("children", "17889455560051442,17889455560051443"),
        ])
    );
    assert_eq!(
        sent(&transport, 7),
        "Post https://graph.facebook.com/v27.0/17841405822304914/media_publish"
    );
    assert_eq!(
        field(&transport, 7, "creation_id").as_deref(),
        Some("17889455560051444")
    );
    assert_eq!(
        sent(&transport, 8),
        "Get https://graph.facebook.com/v27.0/17918920912340654"
    );
    assert_eq!(param(&transport, 8, "fields").as_deref(), Some("permalink"));
}

#[test]
fn publish_post_answers_in_progress_when_a_reel_outlasts_the_wait() {
    let mut transport = FakeTransport::answering([
        (200, r#"{"id":"17889455560051447"}"#),
        (200, IN_PROGRESS),
        (200, IN_PROGRESS),
        (200, IN_PROGRESS),
        (200, IN_PROGRESS),
        (200, IN_PROGRESS),
    ]);
    let (answer, pauses) = publish(
        &json!({
            "accountId": ACCOUNT,
            "kind": "reel",
            "media": [{ "videoUrl": "https://examplebakery.test/video/shaping.mp4", "userTags": [{ "username": "baker.jo" }] }],
            "caption": "How we shape 400 loaves a morning",
            "shareToFeed": false,
            "coverUrl": "https://examplebakery.test/img/cover.jpg",
            "thumbOffset": 1500,
            "audioName": " Morning shift ",
            "isAiGenerated": true,
            "waitSeconds": 20
        }),
        &mut transport,
    );
    assert_eq!(
        answer,
        json!({
            "accountId": ACCOUNT,
            "kind": "reel",
            "status": "IN_PROGRESS",
            "containerId": "17889455560051447",
            "waitedSeconds": 20
        })
    );
    assert_eq!(pauses, vec![3, 5, 10, 2]);
    assert_eq!(
        form(&transport, 0),
        pairs(&[
            ("video_url", "https://examplebakery.test/video/shaping.mp4"),
            ("media_type", "REELS"),
            ("user_tags", r#"[{"username":"baker.jo"}]"#),
            ("caption", "How we shape 400 loaves a morning"),
            ("share_to_feed", "false"),
            ("cover_url", "https://examplebakery.test/img/cover.jpg"),
            ("thumb_offset", "1500"),
            ("audio_name", "Morning shift"),
            ("is_ai_generated", "true"),
        ])
    );
}

#[test]
fn publish_post_finishes_a_container_an_earlier_call_left() {
    let mut transport = FakeTransport::answering([
        (200, FINISHED),
        (
            200,
            r#"{"id":"17918920912340654","config_issue":"USER_TAGGING_FAILURE"}"#,
        ),
        (500, "down"),
    ]);
    let (answer, pauses) = publish(
        &json!({ "accountId": ACCOUNT, "kind": "reel", "containerId": "17889455560051447" }),
        &mut transport,
    );
    assert_eq!(
        answer,
        json!({
            "accountId": ACCOUNT,
            "kind": "reel",
            "status": "PUBLISHED",
            "mediaId": MEDIA,
            "containerId": "17889455560051447",
            "waitedSeconds": 0,
            "configIssue": "USER_TAGGING_FAILURE"
        })
    );
    assert_eq!(pauses, Vec::<u64>::new());
}

#[test]
fn publish_post_finishes_a_carousel_from_its_items_containers() {
    let mut transport = FakeTransport::answering([
        (200, FINISHED),
        (200, FINISHED),
        (200, r#"{"id":"17889455560051444"}"#),
        (200, FINISHED),
        (200, r#"{"id":"17918920912340654"}"#),
        (200, LINK),
    ]);
    let (answer, _) = publish(
        &json!({ "accountId": ACCOUNT, "childContainerIds": ["17889455560051442", "17889455560051443"], "caption": "Two loaves" }),
        &mut transport,
    );
    assert_eq!(answer["status"], "PUBLISHED");
    assert_eq!(
        form(&transport, 2),
        pairs(&[
            ("media_type", "CAROUSEL"),
            ("caption", "Two loaves"),
            ("children", "17889455560051442,17889455560051443"),
        ])
    );

    // An item still processing when the time is spent: the answer names
    // the items' containers.
    let mut transport = FakeTransport::answering([
        (200, r#"{"id":"17889455560051442"}"#),
        (200, r#"{"id":"17889455560051443"}"#),
        (200, FINISHED),
        (200, IN_PROGRESS),
    ]);
    let (answer, _) = publish(
        &json!({
            "accountId": ACCOUNT,
            "media": [{ "imageUrl": "https://a.test/1.jpg" }, { "videoUrl": "https://a.test/2.mp4" }],
            "waitSeconds": 0
        }),
        &mut transport,
    );
    assert_eq!(
        answer,
        json!({
            "accountId": ACCOUNT,
            "kind": "feed",
            "status": "IN_PROGRESS",
            "childContainerIds": ["17889455560051442", "17889455560051443"],
            "waitedSeconds": 0
        })
    );
}

#[test]
fn publish_post_posts_one_feed_video_as_a_reel_and_stories() {
    let done = [
        (200, r#"{"id":"17889455560051447"}"#),
        (200, FINISHED),
        (200, r#"{"id":"17918920912340654"}"#),
        (200, LINK),
    ];
    let mut transport = FakeTransport::answering(done);
    publish(
        &json!({ "accountId": ACCOUNT, "media": [{ "videoUrl": "https://a.test/v.mp4" }] }),
        &mut transport,
    );
    assert_eq!(
        form(&transport, 0),
        pairs(&[
            ("video_url", "https://a.test/v.mp4"),
            ("media_type", "REELS"),
            ("share_to_feed", "true"),
        ])
    );

    let mut transport = FakeTransport::answering(done);
    let (answer, _) = publish(
        &json!({
            "accountId": ACCOUNT,
            "kind": "story",
            "media": [{ "imageUrl": "http://a.test/s.jpg", "userTags": [{ "username": "baker.jo", "x": 0.1, "y": 0.9 }] }],
            "isAiGenerated": true
        }),
        &mut transport,
    );
    assert_eq!(answer["kind"], "story");
    assert_eq!(
        form(&transport, 0),
        pairs(&[
            ("image_url", "http://a.test/s.jpg"),
            ("media_type", "STORIES"),
            ("user_tags", r#"[{"username":"baker.jo","x":0.1,"y":0.9}]"#),
            ("is_ai_generated", "true"),
        ])
    );

    let mut transport = FakeTransport::answering(done);
    publish(
        &json!({ "accountId": ACCOUNT, "kind": "story", "media": [{ "videoUrl": "https://a.test/s.mp4", "userTags": [] }] }),
        &mut transport,
    );
    assert_eq!(
        form(&transport, 0),
        pairs(&[
            ("video_url", "https://a.test/s.mp4"),
            ("media_type", "STORIES")
        ])
    );

    let mut transport = FakeTransport::answering(done);
    publish(
        &json!({ "accountId": ACCOUNT, "media": [{ "imageUrl": "https://a.test/i.jpg" }] }),
        &mut transport,
    );
    assert_eq!(
        form(&transport, 0),
        pairs(&[("image_url", "https://a.test/i.jpg")])
    );
}

#[test]
fn publish_post_says_why_a_container_cannot_be_published() {
    let body = json!({ "accountId": ACCOUNT, "containerId": "17889455560051447" });
    for (status, said) in [
        (
            r#"{"status_code":"ERROR","status":"Error: Media upload has failed with error code 2207026"}"#,
            "Instagram could not process container 17889455560051447 (ERROR): Error: Media upload has failed with error code 2207026",
        ),
        (
            r#"{"id":"17889455560051447"}"#,
            "Instagram could not process container 17889455560051447 (no status): no reason given",
        ),
        (
            r#"{"status_code":"EXPIRED"}"#,
            "Container 17889455560051447 expired (containers last 24 hours): publish again from the media URLs",
        ),
        (
            r#"{"status_code":"PUBLISHED"}"#,
            "Container 17889455560051447 is already published: find the post with listMedia",
        ),
    ] {
        assert_eq!(tool_error_of("publishPost", &body, &[(200, status)]), said);
    }
}

#[test]
fn publish_post_checks_the_post_before_sending() {
    let image = json!([{ "imageUrl": "https://a.test/1.jpg" }]);
    let video = json!([{ "videoUrl": "https://a.test/1.mp4" }]);
    let eleven: Vec<Value> = (0..21)
        .map(|n| json!({ "imageUrl": format!("https://a.test/{n}.jpg") }))
        .collect();
    for (body, needle) in [
        (json!({}), "publishPost needs media"),
        (json!({ "media": [] }), "publishPost needs media"),
        (
            json!({ "media": image, "waitSeconds": 241 }),
            "waitSeconds must be 0 to 240",
        ),
        (
            json!({ "containerId": "1", "caption": "x" }),
            "pass it alone",
        ),
        (
            json!({ "containerId": "1", "media": image }),
            "pass it alone",
        ),
        (
            json!({ "containerId": "1", "childContainerIds": ["2", "3"] }),
            "pass it alone",
        ),
        (
            json!({ "containerId": "1", "isAiGenerated": true }),
            "pass it alone",
        ),
        (json!({ "containerId": "x" }), "containerId"),
        (
            json!({ "childContainerIds": ["2", "3"], "media": image }),
            "finishes a feed carousel",
        ),
        (
            json!({ "childContainerIds": ["2", "3"], "kind": "reel" }),
            "finishes a feed carousel",
        ),
        (
            json!({ "childContainerIds": ["2"] }),
            "a carousel has 2 to 20 items",
        ),
        (
            json!({ "childContainerIds": ["2", "x"] }),
            "childContainerIds",
        ),
        (json!({ "media": eleven }), "a carousel has 2 to 20 items"),
        (
            json!({ "kind": "reel", "media": [image[0], video[0]] }),
            "one media item",
        ),
        (
            json!({ "kind": "story", "media": [] }),
            "publishPost needs media",
        ),
        (
            json!({ "kind": "reel", "media": image }),
            "a reel is a video",
        ),
        (json!({ "media": [{}] }), "imageUrl or a videoUrl"),
        (
            json!({ "media": [{ "imageUrl": "https://a.test/1.jpg", "videoUrl": "https://a.test/1.mp4" }] }),
            "imageUrl or a videoUrl",
        ),
    ] {
        refuses("publishPost", &body, needle);
    }
}

#[test]
fn publish_post_checks_each_item_and_option_before_sending() {
    let image = json!([{ "imageUrl": "https://a.test/1.jpg" }]);
    let video = json!([{ "videoUrl": "https://a.test/1.mp4" }]);
    let long = "x".repeat(2201);
    for (body, needle) in [
        (
            json!({ "media": [{ "imageUrl": "ftp://a.test/1.jpg" }] }),
            "imageUrl",
        ),
        (
            json!({ "media": [{ "videoUrl": "https://a.test/a b.mp4" }] }),
            "videoUrl",
        ),
        (
            json!({ "media": [{ "videoUrl": "https://a.test/1.mp4", "altText": "x" }] }),
            "altText describes feed images only",
        ),
        (
            json!({ "kind": "story", "media": [{ "imageUrl": "https://a.test/1.jpg", "altText": "x" }] }),
            "altText describes feed images only",
        ),
        (
            json!({ "media": [{ "imageUrl": "https://a.test/1.jpg", "altText": long }] }),
            "altText is too long",
        ),
        (
            json!({ "media": [{ "imageUrl": "https://a.test/1.jpg", "userTags": [{ "username": "jo" }] }] }),
            "need x and y",
        ),
        (
            json!({ "media": [{ "imageUrl": "https://a.test/1.jpg", "userTags": [{ "username": "jo", "x": 0.5 }] }] }),
            "go together",
        ),
        (
            json!({ "media": [{ "imageUrl": "https://a.test/1.jpg", "userTags": [{ "username": "jo", "x": 1.5, "y": 0.5 }] }] }),
            "go together",
        ),
        (
            json!({ "media": [{ "imageUrl": "https://a.test/1.jpg", "userTags": [{ "username": "jo", "x": 0.5, "y": -1 }] }] }),
            "go together",
        ),
        (
            json!({ "media": [{ "videoUrl": "https://a.test/1.mp4", "userTags": [{ "username": "jo", "x": 0.5, "y": 0.5 }] }] }),
            "images and stories only",
        ),
        (
            json!({ "media": [{ "imageUrl": "https://a.test/1.jpg", "userTags": [{ "username": "j o", "x": 0.5, "y": 0.5 }] }] }),
            "userTags username",
        ),
        (
            json!({ "kind": "story", "media": image, "caption": "x" }),
            "a story takes no caption",
        ),
        (
            json!({ "media": image, "shareToFeed": true }),
            "are for reels",
        ),
        (
            json!({ "media": image, "caption": long }),
            "caption is too long",
        ),
        (
            json!({ "media": image, "locationId": "Berlin" }),
            "locationId",
        ),
        (
            json!({ "media": image, "collaborators": ["a", "b", "c", "d"] }),
            "at most 3 usernames",
        ),
        (
            json!({ "media": image, "collaborators": ["a b"] }),
            "collaborators",
        ),
        (
            json!({ "kind": "reel", "media": video, "coverUrl": "cover.jpg" }),
            "coverUrl",
        ),
        (json!({ "media": image, "accountId": "me" }), "accountId"),
        (json!({ "media": [image[0], {}] }), "imageUrl or a videoUrl"),
        (
            json!({ "media": [image[0], image[0]], "shareToFeed": true }),
            "are for reels",
        ),
    ] {
        refuses("publishPost", &body, needle);
    }
}
