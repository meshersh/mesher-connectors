// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use mesher_connectors_kit::fake::FakeTransport;
use mesher_sdk::http::Method;
use serde_json::json;

use super::{API, CHANNELS, GUILDS, REFUSED, call, error_of, invalid_of, structured_of};

const CHANNEL: &str = "1100000000000000001";
const MESSAGE: &str = "1300000000000000001";

/// A public thread started from MESSAGE.
const FROM_MESSAGE: &str = r#"{"id":"1300000000000000001","type":11,"name":"Release notes discussion",
    "parent_id":"1100000000000000001","guild_id":"1000000000000000001",
    "thread_metadata":{"archived":false,"auto_archive_duration":1440,"locked":false}}"#;

const POSTED: &str = r#"{"id":"1300000000000000009","type":0,"author":{"id":"1","username":"bot","bot":true},
    "content":"First!","timestamp":"t"}"#;

#[test]
fn starts_a_thread_from_a_message() {
    let mut transport = FakeTransport::answering([(200, FROM_MESSAGE)]);
    let body = json!({ "channelId": CHANNEL, "messageId": MESSAGE, "name": " Release notes discussion ", "autoArchiveMinutes": 1440 });
    let answer = structured_of(&call("createThread", &body, &mut transport).unwrap());
    assert_eq!(transport.sent[0].method, Method::Post);
    assert_eq!(
        transport.sent[0].url,
        format!("{API}/channels/{CHANNEL}/messages/{MESSAGE}/threads")
    );
    assert_eq!(
        transport.body(0),
        json!({ "name": "Release notes discussion", "auto_archive_duration": 1440 })
    );
    assert_eq!(
        answer,
        json!({
            "id": MESSAGE, "name": "Release notes discussion", "type": "public-thread", "parentId": CHANNEL,
            "url": "https://discord.com/channels/1000000000000000001/1300000000000000001"
        })
    );
}

#[test]
fn a_thread_from_a_message_can_open_with_a_message() {
    let mut transport = FakeTransport::answering([(200, FROM_MESSAGE), (200, POSTED)]);
    let body =
        json!({ "channelId": CHANNEL, "messageId": MESSAGE, "name": "t", "content": "First!" });
    let answer = structured_of(&call("createThread", &body, &mut transport).unwrap());
    assert_eq!(
        transport.sent[1].url,
        format!("{API}/channels/{MESSAGE}/messages")
    );
    assert_eq!(transport.body(1)["content"], "First!");
    assert_eq!(answer["messageId"], "1300000000000000009");
}

#[test]
fn starts_a_private_thread_in_a_channel_named_by_name() {
    let thread = r#"{"id":"1700000000000000002","type":12,"parent_id":"1100000000000000001"}"#;
    let mut transport = FakeTransport::answering([(200, GUILDS), (200, CHANNELS), (200, thread)]);
    let body = json!({ "guild": "Acme", "channel": "general", "name": "Hiring", "private": true });
    let answer = structured_of(&call("createThread", &body, &mut transport).unwrap());
    assert_eq!(
        transport.sent[2].url,
        format!("{API}/channels/{CHANNEL}/threads")
    );
    assert_eq!(transport.body(2), json!({ "name": "Hiring", "type": 12 }));
    assert_eq!(
        answer,
        json!({
            "id": "1700000000000000002", "name": "Hiring", "type": "private-thread", "parentId": CHANNEL,
            "url": "https://discord.com/channels/1000000000000000001/1700000000000000002"
        })
    );
}

#[test]
fn starts_a_public_thread_with_a_first_message_in_a_channel_by_id() {
    let channel = r#"{"id":"1100000000000000001","type":0,"name":"general"}"#;
    let thread = r#"{"id":"1700000000000000003","type":11,"name":"Standup"}"#;
    let mut transport = FakeTransport::answering([(200, channel), (200, thread), (200, POSTED)]);
    let body = json!({ "channelId": CHANNEL, "name": "Standup", "content": "First!" });
    let answer = structured_of(&call("createThread", &body, &mut transport).unwrap());
    assert_eq!(transport.sent[0].url, format!("{API}/channels/{CHANNEL}"));
    assert_eq!(transport.body(1), json!({ "name": "Standup", "type": 11 }));
    assert_eq!(
        transport.sent[2].url,
        format!("{API}/channels/1700000000000000003/messages")
    );
    assert_eq!(
        answer,
        json!({ "id": "1700000000000000003", "name": "Standup", "type": "public-thread", "messageId": "1300000000000000009" })
    );
}

#[test]
fn a_thread_in_an_announcement_channel_is_an_announcement_thread() {
    let channel = r#"{"id":"1100000000000000005","type":5,"name":"news"}"#;
    let thread = r#"{"id":"1700000000000000004","type":10,"name":"Launch"}"#;
    let mut transport = FakeTransport::answering([(200, channel), (200, thread), (200, channel)]);
    let body = json!({ "channelId": "1100000000000000005", "name": "Launch" });
    let answer = structured_of(&call("createThread", &body, &mut transport).unwrap());
    assert_eq!(transport.body(1)["type"], 10);
    assert_eq!(answer["type"], "announcement-thread");
    let private = json!({ "channelId": "1100000000000000005", "name": "Launch", "private": true });
    assert_eq!(
        invalid_of(call("createThread", &private, &mut transport)),
        "a thread in an announcement channel cannot be private"
    );
}

#[test]
fn posts_in_a_forum_with_tags() {
    let post = r#"{"id":"1700000000000000001","type":11,"name":"Dark mode","parent_id":"1100000000000000003",
        "guild_id":"1000000000000000001","message":{"id":"1700000000000000001","content":"Who else wants it?"}}"#;
    let mut transport = FakeTransport::answering([(200, GUILDS), (200, CHANNELS), (200, post)]);
    let body = json!({
        "guild": "Acme", "channel": "ideas", "name": "Dark mode", "content": "Who else wants it?",
        "tags": ["Feature", "1800000000000000002"], "autoArchiveMinutes": 10080
    });
    let answer = structured_of(&call("createThread", &body, &mut transport).unwrap());
    assert_eq!(
        transport.sent[2].url,
        format!("{API}/channels/1100000000000000003/threads")
    );
    assert_eq!(
        transport.body(2),
        json!({
            "name": "Dark mode", "auto_archive_duration": 10080,
            "applied_tags": ["1800000000000000001", "1800000000000000002"],
            "message": { "content": "Who else wants it?", "allowed_mentions": { "parse": ["users", "roles"], "replied_user": false } }
        })
    );
    assert_eq!(
        answer,
        json!({
            "id": "1700000000000000001", "name": "Dark mode", "type": "public-thread", "parentId": "1100000000000000003",
            "messageId": "1700000000000000001", "url": "https://discord.com/channels/1000000000000000001/1700000000000000001"
        })
    );
}

#[test]
fn posts_files_in_a_media_channel_as_a_form() {
    let channel = r#"{"id":"1100000000000000007","type":16,"name":"shots"}"#;
    let post = r#"{"id":"1700000000000000005","type":11,"name":"Logo"}"#;
    let mut transport = FakeTransport::answering([(200, channel), (200, post)]);
    let body = json!({ "channelId": "1100000000000000007", "name": "Logo", "files": [{ "filename": "logo.png", "data": "iVBO" }] });
    let answer = structured_of(&call("createThread", &body, &mut transport).unwrap());
    let form = String::from_utf8_lossy(&transport.sent[1].body);
    assert!(form.contains(r#""message":{"allowed_mentions""#), "{form}");
    assert!(
        form.contains(r#""attachments":[{"id":0,"filename":"logo.png"}]"#),
        "{form}"
    );
    assert!(
        form.contains("name=\"files[0]\"; filename=\"logo.png\""),
        "{form}"
    );
    assert_eq!(
        transport.sent.len(),
        2,
        "the post's message is not sent again"
    );
    assert!(answer.get("messageId").is_none());
}

#[test]
fn a_forum_post_needs_a_message_and_known_tags() {
    let forum = r#"{"id":"1100000000000000003","type":15,"name":"ideas","available_tags":[{"id":"1","name":"feature"}]}"#;
    let bare = r#"{"id":"1100000000000000003","type":15,"name":"ideas"}"#;
    let mut transport =
        FakeTransport::answering([(200, forum), (200, forum), (200, forum), (200, bare)]);
    let id = "1100000000000000003";
    assert_eq!(
        invalid_of(call(
            "createThread",
            &json!({ "channelId": id, "name": "a" }),
            &mut transport
        )),
        "a forum post needs its first message: give content, embeds or files"
    );
    assert_eq!(
        invalid_of(call(
            "createThread",
            &json!({ "channelId": id, "name": "a", "content": "b", "private": true }),
            &mut transport
        )),
        "a forum post is public: leave out private"
    );
    let tagged = json!({ "channelId": id, "name": "a", "content": "b", "tags": ["bug"] });
    assert_eq!(
        error_of(call("createThread", &tagged, &mut transport)),
        "the forum has no tag \"bug\"; its tags: feature"
    );
    assert_eq!(
        error_of(call("createThread", &tagged, &mut transport)),
        "the forum has no tag \"bug\"; its tags: none"
    );
}

#[test]
fn creating_a_thread_refuses_what_discord_would() {
    let mut transport = FakeTransport::default();
    for (body, message) in [
        (
            json!({ "channelId": CHANNEL, "name": " " }),
            "name must have 1 to 100 characters",
        ),
        (
            json!({ "channelId": CHANNEL, "name": "n".repeat(101) }),
            "name must have 1 to 100 characters",
        ),
        (
            json!({ "channelId": CHANNEL, "name": "a", "autoArchiveMinutes": 30 }),
            "autoArchiveMinutes must be 60, 1440, 4320 or 10080",
        ),
        (
            json!({ "channelId": CHANNEL, "name": "a", "messageId": "first" }),
            "messageId must be a Discord id (a snowflake of digits, such as 1234567890123456789), not \"first\"",
        ),
        (
            json!({ "channelId": CHANNEL, "name": "a", "tags": ["a", "b", "c", "d", "e", "f"] }),
            "a post takes at most 5 tags",
        ),
        (
            json!({ "channelId": CHANNEL, "name": "a", "messageId": MESSAGE, "private": true }),
            "a thread from a message is public and has no tags: leave out private and tags",
        ),
        (
            json!({ "channelId": CHANNEL, "name": "a", "messageId": MESSAGE, "tags": ["x"] }),
            "a thread from a message is public and has no tags: leave out private and tags",
        ),
        (
            json!({ "channelId": CHANNEL, "name": "a", "content": "x".repeat(2001) }),
            "content has 2001 characters; Discord takes at most 2000 in one message: shorten it, or send it as several messages or as a file",
        ),
    ] {
        assert_eq!(
            invalid_of(call("createThread", &body, &mut transport)),
            message,
            "{body}"
        );
    }
    assert_eq!(transport.sent.len(), 0, "nothing is sent");
    let text = r#"{"id":"1100000000000000001","type":0}"#;
    let mut transport = FakeTransport::answering([(200, text)]);
    let body = json!({ "channelId": CHANNEL, "name": "a", "tags": ["x"] });
    assert_eq!(
        invalid_of(call("createThread", &body, &mut transport)),
        "tags are for posts in a forum or media channel"
    );
}

#[test]
fn creating_a_thread_reports_the_api_refusing() {
    let text = r#"{"id":"1100000000000000001","type":0}"#;
    let forum = r#"{"id":"1100000000000000003","type":15}"#;
    let error = "Discord answered 403: Missing Permissions (code 50013)";
    for (body, answers) in [
        (
            json!({ "channel": "general", "name": "a" }),
            vec![(403, REFUSED)],
        ),
        (
            json!({ "channelId": CHANNEL, "name": "a" }),
            vec![(403, REFUSED)],
        ),
        (
            json!({ "channelId": CHANNEL, "name": "a", "messageId": MESSAGE }),
            vec![(403, REFUSED)],
        ),
        (
            json!({ "channelId": CHANNEL, "name": "a" }),
            vec![(200, text), (403, REFUSED)],
        ),
        (
            json!({ "channelId": CHANNEL, "name": "a", "content": "b" }),
            vec![(200, forum), (403, REFUSED)],
        ),
        (
            json!({ "channelId": CHANNEL, "name": "a", "messageId": MESSAGE, "content": "b" }),
            vec![(200, FROM_MESSAGE), (403, REFUSED)],
        ),
    ] {
        let mut transport = FakeTransport::answering(answers);
        assert_eq!(
            error_of(call("createThread", &body, &mut transport)),
            error,
            "{body}"
        );
    }
}

#[test]
fn archives_a_thread() {
    let mut transport = FakeTransport::answering([(
        200,
        r#"{"id":"1700000000000000001","type":11,"name":"Dark mode","guild_id":"1000000000000000001",
            "thread_metadata":{"archived":true,"locked":false}}"#,
    )]);
    let body = json!({ "channelId": "1700000000000000001", "archived": true });
    let answer = structured_of(&call("editChannel", &body, &mut transport).unwrap());
    assert_eq!(transport.sent[0].method, Method::Patch);
    assert_eq!(
        transport.sent[0].url,
        format!("{API}/channels/1700000000000000001")
    );
    assert_eq!(transport.body(0), json!({ "archived": true }));
    assert_eq!(
        answer,
        json!({
            "id": "1700000000000000001", "name": "Dark mode", "type": "public-thread", "archived": true, "locked": false,
            "url": "https://discord.com/channels/1000000000000000001/1700000000000000001"
        })
    );
}

#[test]
fn edits_a_channel_named_by_name() {
    let edited = r#"{"id":"1100000000000000001","type":0,"name":"lobby","topic":"Release day"}"#;
    let mut transport = FakeTransport::answering([(200, GUILDS), (200, CHANNELS), (200, edited)]);
    let body = json!({
        "guild": "Acme", "channel": "general", "name": "lobby", "topic": "Release day",
        "slowmodeSeconds": 30, "locked": false, "autoArchiveMinutes": 60
    });
    let answer = structured_of(&call("editChannel", &body, &mut transport).unwrap());
    assert_eq!(
        transport.body(2),
        json!({ "name": "lobby", "topic": "Release day", "rate_limit_per_user": 30, "locked": false, "auto_archive_duration": 60 })
    );
    assert_eq!(
        answer,
        json!({
            "id": CHANNEL, "name": "lobby", "type": "text", "topic": "Release day",
            "url": "https://discord.com/channels/1000000000000000001/1100000000000000001"
        })
    );
    let bare = r#"{"id":"1100000000000000001","type":0}"#;
    let mut transport = FakeTransport::answering([(200, bare)]);
    let body = json!({ "channelId": CHANNEL, "slowmodeSeconds": 0 });
    assert_eq!(
        structured_of(&call("editChannel", &body, &mut transport).unwrap()),
        json!({ "id": CHANNEL, "name": "", "type": "text" })
    );
}

#[test]
fn editing_a_channel_refuses_what_discord_would() {
    let mut transport = FakeTransport::default();
    for (body, message) in [
        (
            json!({ "channelId": CHANNEL }),
            "give what to change: name, topic, slowmodeSeconds, archived, locked or autoArchiveMinutes",
        ),
        (
            json!({ "channelId": CHANNEL, "name": "" }),
            "name must have 1 to 100 characters",
        ),
        (
            json!({ "channelId": CHANNEL, "topic": "t".repeat(4097) }),
            "topic must have at most 4096 characters",
        ),
        (
            json!({ "channelId": CHANNEL, "slowmodeSeconds": 21601 }),
            "slowmodeSeconds must be 0 to 21600",
        ),
        (
            json!({ "channelId": CHANNEL, "autoArchiveMinutes": 5 }),
            "autoArchiveMinutes must be 60, 1440, 4320 or 10080",
        ),
    ] {
        assert_eq!(
            invalid_of(call("editChannel", &body, &mut transport)),
            message
        );
    }
    assert_eq!(transport.sent.len(), 0, "nothing is sent");
    let error = "Discord answered 403: Missing Permissions (code 50013)";
    for (body, answers) in [
        (
            json!({ "channel": "general", "archived": false }),
            vec![(403, REFUSED)],
        ),
        (
            json!({ "channelId": CHANNEL, "archived": false }),
            vec![(403, REFUSED)],
        ),
    ] {
        let mut transport = FakeTransport::answering(answers);
        assert_eq!(error_of(call("editChannel", &body, &mut transport)), error);
    }
}
