// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use serde_json::json;

use super::*;

#[test]
fn your_uploads_are_listed_with_their_statistics() {
    let page = json!({
        "items": [
            { "id": "i1", "contentDetails": { "videoId": V1 } },
            { "id": "i2", "contentDetails": {} },
            { "id": "i3", "contentDetails": { "videoId": V2 } },
        ],
        "pageInfo": { "totalResults": 87 },
        "nextPageToken": "NEXT",
    });
    let mut second = video_item(V2);
    second["statistics"]["likeCount"] = json!("hidden");
    let videos = json!({ "items": [video_item(V1), second] });
    let (out, transport) = ok(
        "listVideos",
        &json!({ "pageToken": "P2" }),
        &[channels_answer(), page, videos],
    );
    assert_eq!(param(&transport, 0, "mine").as_deref(), Some("true"));
    assert_eq!(sent(&transport, 1).0, format!("{DATA}/playlistItems"));
    assert_eq!(param(&transport, 1, "playlistId").as_deref(), Some(UP));
    assert_eq!(param(&transport, 1, "maxResults").as_deref(), Some("25"));
    assert_eq!(param(&transport, 1, "pageToken").as_deref(), Some("P2"));
    assert_eq!(
        param(&transport, 2, "id").as_deref(),
        Some(format!("{V1},{V2}").as_str())
    );
    assert_eq!(
        param(&transport, 2, "part").as_deref(),
        Some("snippet,contentDetails,statistics,status")
    );
    assert_eq!(out["playlistId"], UP);
    assert_eq!(out["totalResults"], 87);
    assert_eq!(out["nextPageToken"], "NEXT");
    assert_eq!(out["quotaUnits"], 3);
    assert_eq!(
        out["videos"][0],
        json!({
            "id": V1,
            "title": format!("Video {V1}"),
            "description": "About it.",
            "publishedAt": "2026-12-10T15:00:00Z",
            "channelId": CH,
            "channelTitle": "Mesher Demo",
            "tags": ["agents"],
            "categoryId": "28",
            "liveBroadcastContent": "none",
            "duration": "PT6M41S",
            "definition": "hd",
            "caption": "false",
            "privacyStatus": "public",
            "uploadStatus": "processed",
            "madeForKids": false,
            "embeddable": true,
            "license": "youtube",
            "viewCount": 15230,
            "likeCount": 841,
            "commentCount": 96,
            "thumbnail": format!("https://i.ytimg.com/vi/{V1}/m.jpg"),
            "url": format!("https://www.youtube.com/watch?v={V1}"),
        })
    );
    assert_eq!(out["videos"][1]["likeCount"], "hidden");
}

#[test]
fn a_playlist_or_another_channel_can_be_listed() {
    let (out, transport) = ok(
        "listVideos",
        &json!({ "playlist": format!("https://www.youtube.com/playlist?list={PL}"), "limit": 5 }),
        &[json!({ "items": [] })],
    );
    assert_eq!(param(&transport, 0, "playlistId").as_deref(), Some(PL));
    assert_eq!(param(&transport, 0, "maxResults").as_deref(), Some("5"));
    assert_eq!(
        out,
        json!({ "playlistId": PL, "videos": [], "quotaUnits": 1 })
    );
    let (_, transport) = ok(
        "listVideos",
        &json!({ "channel": "@mesherdemo" }),
        &[channels_answer(), json!({})],
    );
    assert_eq!(
        param(&transport, 0, "forHandle").as_deref(),
        Some("mesherdemo")
    );
}

#[test]
fn a_channel_without_uploads_or_none_at_all_is_said() {
    let mut item = channel_item();
    item["contentDetails"] = json!({});
    let mut transport =
        FakeTransport::answering([(200, json!({ "items": [item] }).to_string().as_str())]);
    let message = invalid_of(call(
        "listVideos",
        &json!({ "channel": CH }),
        &mut transport,
    ));
    assert_eq!(message, "this channel has no uploads playlist");
    let mut transport = FakeTransport::answering([(200, "{}")]);
    let message = invalid_of(call("listVideos", &json!({}), &mut transport));
    assert!(message.contains("has no YouTube channel"), "{message}");
    let mut transport = FakeTransport::answering([(200, "{}")]);
    let message = invalid_of(call(
        "listVideos",
        &json!({ "channel": "@ghost" }),
        &mut transport,
    ));
    assert_eq!(message, "no YouTube channel \"@ghost\"");
}

#[test]
fn videos_are_read_by_id_or_link() {
    let (out, transport) = ok(
        "listVideos",
        &json!({ "videos": [V1, format!("https://youtu.be/{V2}")] }),
        &[videos_answer(&[V1, V2])],
    );
    assert_eq!(
        param(&transport, 0, "id").as_deref(),
        Some(format!("{V1},{V2}").as_str())
    );
    assert_eq!(out["videos"].as_array().unwrap().len(), 2);
    assert_eq!(out["quotaUnits"], 1);
    let many: Vec<String> = (0..51).map(|_| V1.to_owned()).collect();
    assert_eq!(
        refused("listVideos", &json!({ "videos": many })),
        "at most 50 videos a call"
    );
    assert!(refused("listVideos", &json!({ "videos": ["nope"] })).contains("not a video"));
    for extra in [
        json!({ "channel": CH }),
        json!({ "playlist": PL }),
        json!({ "pageToken": "x" }),
    ] {
        let mut body = json!({ "videos": [V1] });
        body.as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        assert!(refused("listVideos", &body).contains("leave out"));
    }
    assert_eq!(
        refused("listVideos", &json!({ "channel": CH, "playlist": PL })),
        "give channel or playlist, not both"
    );
    assert_eq!(
        refused("listVideos", &json!({ "limit": 51 })),
        "limit is 1 to 50"
    );
    assert!(refused("listVideos", &json!({ "playlist": "x" })).contains("not a playlist"));
}

#[test]
fn an_update_keeps_what_it_does_not_change() {
    let mut updated = video_item(V1);
    updated["snippet"]["title"] = json!("New title");
    let (out, transport) = ok(
        "updateVideo",
        &json!({ "video": V1, "title": " New title ", "tags": ["agents", " ", "how to"] }),
        &[videos_answer(&[V1]), updated],
    );
    assert_eq!(
        param(&transport, 0, "part").as_deref(),
        Some("snippet,status")
    );
    assert_eq!(transport.sent[1].method, Method::Put);
    assert_eq!(param(&transport, 1, "part").as_deref(), Some("snippet"));
    assert_eq!(
        transport.body(1),
        json!({
            "id": V1,
            "snippet": {
                "title": "New title",
                "description": "About it.",
                "tags": ["agents", "how to"],
                "categoryId": "28",
                "defaultAudioLanguage": "en",
            }
        })
    );
    assert_eq!(out["changed"], json!(["title", "tags"]));
    assert_eq!(out["video"]["title"], "New title");
    assert_eq!(out["quotaUnits"], 51);
}

#[test]
fn a_schedule_makes_the_video_private_and_publishing_drops_it() {
    let (out, transport) = ok(
        "updateVideo",
        &json!({ "video": V1, "publishAt": "2026-12-24T09:00:00Z", "madeForKids": false, "license": "creativeCommon" }),
        &[videos_answer(&[V1]), video_item(V1)],
    );
    assert_eq!(param(&transport, 1, "part").as_deref(), Some("status"));
    assert_eq!(
        transport.body(1)["status"],
        json!({
            "privacyStatus": "private",
            "license": "creativeCommon",
            "embeddable": true,
            "publicStatsViewable": true,
            "publishAt": "2026-12-24T09:00:00Z",
            "selfDeclaredMadeForKids": false,
        })
    );
    assert_eq!(
        out["changed"],
        json!([
            "publishAt",
            "privacyStatus",
            "selfDeclaredMadeForKids",
            "license"
        ])
    );
    let mut scheduled = videos_answer(&[V1]);
    scheduled["items"][0]["status"]["publishAt"] = json!("2026-12-24T09:00:00Z");
    scheduled["items"][0]["status"]["privacyStatus"] = json!("private");
    let (_, transport) = ok(
        "updateVideo",
        &json!({ "video": V1, "publishAt": "2026-12-24T09:00:00Z", "privacyStatus": "private" }),
        &[videos_answer(&[V1]), video_item(V1)],
    );
    assert_eq!(transport.body(1)["status"]["privacyStatus"], "private");
    let (_, transport) = ok(
        "updateVideo",
        &json!({ "video": V1, "privacyStatus": "public" }),
        &[scheduled.clone(), video_item(V1)],
    );
    assert_eq!(transport.body(1)["status"].get("publishAt"), None);
    assert_eq!(transport.body(1)["status"]["privacyStatus"], "public");
    let (_, transport) = ok(
        "updateVideo",
        &json!({
            "video": V1,
            "embeddable": false,
            "publicStatsViewable": false,
            "containsSyntheticMedia": true,
            "license": "youtube",
            "privacyStatus": "private",
            "description": "",
            "categoryId": " 27 ",
            "defaultLanguage": "en",
        }),
        &[scheduled, video_item(V1)],
    );
    assert_eq!(
        param(&transport, 1, "part").as_deref(),
        Some("snippet,status")
    );
    let body = transport.body(1);
    assert_eq!(body["status"]["publishAt"], "2026-12-24T09:00:00Z");
    assert_eq!(body["status"]["embeddable"], false);
    assert_eq!(body["status"]["containsSyntheticMedia"], true);
    assert_eq!(body["status"]["license"], "youtube");
    assert_eq!(body["snippet"]["description"], "");
    assert_eq!(body["snippet"]["categoryId"], "27");
    assert_eq!(body["snippet"]["defaultLanguage"], "en");
}

#[test]
fn bad_updates_are_refused_before_anything_is_sent() {
    let cases = [
        (json!({ "video": V1 }), "nothing to change"),
        (json!({ "video": "x" }), "not a video"),
        (
            json!({ "video": V1, "title": "a".repeat(101) }),
            "at most 100",
        ),
        (json!({ "video": V1, "title": "<b>" }), "cannot hold"),
        (
            json!({ "video": V1, "description": "d".repeat(5001) }),
            "at most 5000",
        ),
        (
            json!({ "video": V1, "tags": ["t".repeat(250), "u u".repeat(83)] }),
            "at most 500",
        ),
        (
            json!({ "video": V1, "publishAt": "2026-12-24" }),
            "not a date-time",
        ),
        (
            json!({ "video": V1, "publishAt": "soon" }),
            "not a date-time",
        ),
        (
            json!({ "video": V1, "publishAt": "2026-12-24T09:00:00Z", "privacyStatus": "public" }),
            "stays private",
        ),
    ];
    for (body, wanted) in cases {
        let message = refused("updateVideo", &body);
        assert!(message.contains(wanted), "{body}: {message}");
    }
}

#[test]
fn an_update_of_a_missing_video_or_a_refused_one_is_said() {
    let mut transport = FakeTransport::answering([(200, r#"{"items":[]}"#)]);
    let message = invalid_of(call(
        "updateVideo",
        &json!({ "video": V1, "title": "T" }),
        &mut transport,
    ));
    assert_eq!(
        message,
        format!("no video {V1} on YouTube that this account can see")
    );
    let answers = [
        videos_answer(&[V1]).to_string(),
        refusal(
            400,
            "The request metadata specifies an invalid video title.",
        ),
    ];
    let mut transport =
        FakeTransport::answering([(200, answers[0].as_str()), (400, answers[1].as_str())]);
    let answer = call(
        "updateVideo",
        &json!({ "video": V1, "title": "T" }),
        &mut transport,
    )
    .unwrap();
    assert_eq!(
        error_of(&answer),
        "YouTube answered 400: The request metadata specifies an invalid video title."
    );
}
