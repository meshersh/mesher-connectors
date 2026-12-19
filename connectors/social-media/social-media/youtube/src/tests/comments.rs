// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use serde_json::json;

use super::*;

const TH: &str = "UgzKp3wQ8mesher1AaABAg";

fn comment(id: &str, text: &str) -> Value {
    json!({
        "id": id,
        "snippet": {
            "authorDisplayName": "@ada",
            "authorChannelId": { "value": "UCada" },
            "textDisplay": text,
            "textOriginal": text,
            "likeCount": 4,
            "publishedAt": "2026-12-11T08:12:00Z",
            "updatedAt": "2026-12-11T08:12:00Z",
            "videoId": V1
        }
    })
}

fn threads_answer() -> Value {
    let mut reply = comment("r1", "Yes");
    reply["snippet"]["parentId"] = json!(TH);
    json!({
        "items": [
            {
                "id": TH,
                "snippet": { "videoId": V1, "totalReplyCount": 1, "canReply": true, "topLevelComment": comment(TH, "Question?") },
                "replies": { "comments": [reply] }
            },
            { "id": "t2", "snippet": { "topLevelComment": comment("t2", "Spam") } }
        ],
        "nextPageToken": "N"
    })
}

#[test]
fn comments_across_your_channel_come_with_their_replies() {
    let (out, transport) = ok(
        "listComments",
        &json!({ "status": "heldForReview", "order": "time", "search": "price", "limit": 5 }),
        &[channels_answer(), threads_answer()],
    );
    assert_eq!(sent(&transport, 1).0, format!("{DATA}/commentThreads"));
    let (_, pairs) = sent(&transport, 1);
    assert_eq!(
        pairs,
        [
            ("part", "snippet,replies"),
            ("allThreadsRelatedToChannelId", CH),
            ("moderationStatus", "heldForReview"),
            ("searchTerms", "price"),
            ("order", "time"),
            ("maxResults", "5"),
            ("textFormat", "plainText"),
        ]
        .map(|(k, v)| (k.to_owned(), v.to_owned()))
    );
    assert_eq!(
        out["threads"][0],
        json!({
            "threadId": TH,
            "commentId": TH,
            "author": "@ada",
            "authorChannelId": "UCada",
            "text": "Question?",
            "likeCount": 4,
            "publishedAt": "2026-12-11T08:12:00Z",
            "updatedAt": "2026-12-11T08:12:00Z",
            "videoId": V1,
            "replyCount": 1,
            "canReply": true,
            "replies": [{
                "commentId": "r1",
                "author": "@ada",
                "authorChannelId": "UCada",
                "text": "Yes",
                "likeCount": 4,
                "publishedAt": "2026-12-11T08:12:00Z",
                "updatedAt": "2026-12-11T08:12:00Z",
                "parentId": TH,
                "videoId": V1,
            }],
        })
    );
    assert_eq!(out["threads"][1]["replies"], json!([]));
    assert_eq!(out["nextPageToken"], "N");
    assert_eq!(out["quotaUnits"], 2);
}

#[test]
fn comments_on_a_video_or_another_channel_need_no_lookup() {
    let (out, transport) = ok(
        "listComments",
        &json!({ "video": format!("https://youtu.be/{V1}"), "status": "likelySpam", "order": "relevance" }),
        &[json!({})],
    );
    assert_eq!(param(&transport, 0, "videoId").as_deref(), Some(V1));
    assert_eq!(
        param(&transport, 0, "moderationStatus").as_deref(),
        Some("likelySpam")
    );
    assert_eq!(param(&transport, 0, "order").as_deref(), Some("relevance"));
    assert_eq!(param(&transport, 0, "maxResults").as_deref(), Some("20"));
    assert_eq!(out, json!({ "threads": [], "quotaUnits": 1 }));
    let (_, transport) = ok(
        "listComments",
        &json!({ "channel": CH, "status": "published" }),
        &[json!({})],
    );
    assert_eq!(
        param(&transport, 0, "allThreadsRelatedToChannelId").as_deref(),
        Some(CH)
    );
}

#[test]
fn a_thread_is_read_with_all_its_replies() {
    let thread = json!({ "items": [threads_answer()["items"][0].clone()] });
    let replies =
        json!({ "items": [comment("r1", "Yes"), comment("r2", "And")], "nextPageToken": "R" });
    let (out, transport) = ok(
        "listComments",
        &json!({ "thread": format!(" {TH} ") }),
        &[thread, replies],
    );
    assert_eq!(param(&transport, 0, "id").as_deref(), Some(TH));
    assert_eq!(sent(&transport, 1).0, format!("{DATA}/comments"));
    assert_eq!(param(&transport, 1, "parentId").as_deref(), Some(TH));
    assert_eq!(param(&transport, 1, "maxResults").as_deref(), Some("100"));
    assert_eq!(out["threads"][0]["replies"].as_array().unwrap().len(), 2);
    assert_eq!(out["nextPageToken"], "R");
    let mut transport = FakeTransport::answering([(200, r#"{"items":[]}"#)]);
    let message = invalid_of(call(
        "listComments",
        &json!({ "thread": "gone" }),
        &mut transport,
    ));
    assert_eq!(message, "no comment thread \"gone\"");
}

#[test]
fn bad_listings_are_refused_before_anything_is_sent() {
    let cases = [
        (json!({ "video": V1, "channel": CH }), "give one of"),
        (
            json!({ "thread": TH, "status": "heldForReview" }),
            "read whole",
        ),
        (json!({ "thread": TH, "search": "x" }), "read whole"),
        (json!({ "thread": TH, "order": "time" }), "read whole"),
        (json!({ "search": "x", "order": "relevance" }), "by time"),
        (json!({ "video": "x" }), "not a video"),
        (json!({ "limit": 101 }), "limit is 1 to 100"),
        (json!({ "thread": TH, "limit": 0 }), "limit is 1 to 100"),
    ];
    for (body, wanted) in cases {
        let message = refused("listComments", &body);
        assert!(message.contains(wanted), "{body}: {message}");
    }
}

#[test]
fn every_action_is_made_and_reported() {
    let created = json!({ "id": "c9", "snippet": { "topLevelComment": comment("c9", "First!") } });
    let gone = refusal(
        403,
        "The comment could not be updated due to insufficient permissions.",
    );
    let answers = [
        (200, comment("r9", "Thanks").to_string()),
        (200, created.to_string()),
        (403, gone),
        (204, String::new()),
        (204, String::new()),
        (204, String::new()),
        (204, String::new()),
    ];
    let mut transport = FakeTransport::answering(answers.iter().map(|(s, b)| (*s, b.as_str())));
    let body = json!({ "actions": [
        { "action": "reply", "commentId": TH, "text": " Thanks " },
        { "action": "comment", "video": format!("https://www.youtube.com/shorts/{V1}"), "text": "First!" },
        { "action": "edit", "commentId": "c1", "text": "Edited" },
        { "action": "delete", "commentId": " c1 " },
        { "action": "publish", "commentIds": ["a", " b "] },
        { "action": "hold", "commentIds": ["c"] },
        { "action": "reject", "commentIds": ["d"], "banAuthor": true },
    ] });
    let out = structured_of(&call("manageComments", &body, &mut transport).unwrap());
    assert_eq!(transport.sent[0].method, Method::Post);
    assert_eq!(sent(&transport, 0).0, format!("{DATA}/comments"));
    assert_eq!(
        transport.body(0),
        json!({ "snippet": { "parentId": TH, "textOriginal": "Thanks" } })
    );
    assert_eq!(sent(&transport, 1).0, format!("{DATA}/commentThreads"));
    assert_eq!(
        transport.body(1),
        json!({ "snippet": { "videoId": V1, "topLevelComment": { "snippet": { "textOriginal": "First!" } } } })
    );
    assert_eq!(transport.sent[2].method, Method::Put);
    assert_eq!(
        transport.body(2),
        json!({ "id": "c1", "snippet": { "textOriginal": "Edited" } })
    );
    assert_eq!(transport.sent[3].method, Method::Delete);
    assert_eq!(param(&transport, 3, "id").as_deref(), Some("c1"));
    let moderation = format!("{DATA}/comments/setModerationStatus");
    assert_eq!(sent(&transport, 4).0, moderation);
    assert_eq!(param(&transport, 4, "id").as_deref(), Some("a,b"));
    assert_eq!(
        param(&transport, 4, "moderationStatus").as_deref(),
        Some("published")
    );
    assert_eq!(param(&transport, 4, "banAuthor"), None);
    assert_eq!(
        param(&transport, 5, "moderationStatus").as_deref(),
        Some("heldForReview")
    );
    assert_eq!(
        param(&transport, 6, "moderationStatus").as_deref(),
        Some("rejected")
    );
    assert_eq!(param(&transport, 6, "banAuthor").as_deref(), Some("true"));
    assert_eq!(out["failed"], 1);
    assert_eq!(out["quotaUnits"], 350);
    let results = out["results"].as_array().unwrap();
    assert_eq!(results[0]["comment"]["commentId"], "r9");
    assert_eq!(results[1]["target"], V1);
    assert_eq!(results[1]["comment"]["commentId"], "c9");
    assert!(
        results[2]["error"]
            .as_str()
            .unwrap()
            .contains("insufficient permissions")
    );
    assert_eq!(
        results[3],
        json!({ "action": "delete", "target": "c1", "ok": true })
    );
    assert_eq!(results[4]["target"], "a,b");
    assert_eq!(results[6]["action"], "reject");
}

#[test]
fn bad_actions_are_refused_before_anything_is_sent() {
    let many: Vec<Value> = (0..21)
        .map(|_| json!({ "action": "delete", "commentId": "c" }))
        .collect();
    let ids: Vec<String> = (0..51).map(|n| format!("c{n}")).collect();
    let cases = [
        (json!({ "actions": [] }), "nothing to do"),
        (json!({ "actions": many }), "at most 20"),
        (
            json!({ "actions": [{ "action": "reply", "commentId": "c", "text": " " }] }),
            "text is empty",
        ),
        (
            json!({ "actions": [{ "action": "edit", "commentId": "c", "text": "x".repeat(10_001) }] }),
            "at most 10000",
        ),
        (
            json!({ "actions": [{ "action": "comment", "video": "x", "text": "hi" }] }),
            "not a video",
        ),
        (
            json!({ "actions": [{ "action": "comment", "video": V1, "text": "" }] }),
            "text is empty",
        ),
        (
            json!({ "actions": [{ "action": "publish", "commentIds": [] }] }),
            "1 to 50",
        ),
        (
            json!({ "actions": [{ "action": "hold", "commentIds": ids }] }),
            "1 to 50",
        ),
    ];
    for (body, wanted) in cases {
        let message = refused("manageComments", &body);
        assert!(message.contains(wanted), "{body}: {message}");
    }
    let message = refused(
        "manageComments",
        &json!({ "actions": [{ "action": "delete", "commentId": "c", "text": "x" }] }),
    );
    assert!(message.contains("text"), "{message}");
}
