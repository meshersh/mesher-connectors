// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use mesher_connectors_kit::fake::FakeTransport;
use mesher_sdk::http::Method;
use serde_json::{Value, json};

use super::{API, CHANNELS, GUILDS, REFUSED, call, error_of, invalid_of, structured_of};

const CHANNEL: &str = "1100000000000000001";

/// A reply with reactions, and an older message with a file, an embed and
/// a thread.
const PAGE: &str = r#"[
    {"id":"1300000000000000002","type":19,"channel_id":"1100000000000000001",
     "author":{"id":"1400000000000000001","username":"ada","global_name":"Ada","bot":false},
     "content":"Same here, thanks!","timestamp":"2026-12-18T09:15:00.000000+00:00","edited_timestamp":null,
     "message_reference":{"type":0,"message_id":"1300000000000000001","channel_id":"1100000000000000001"},
     "reactions":[{"count":2,"me":false,"emoji":{"id":null,"name":"👍"}},
                  {"count":1,"me":true,"emoji":{"id":"1600000000000000001","name":"shipit"}}],
     "attachments":[],"embeds":[],"tts":false,"pinned":false},
    {"id":"1300000000000000001","type":0,
     "author":{"id":"1400000000000000002","username":"grace","global_name":null},
     "content":"The release notes are up","timestamp":"2026-12-18T09:10:00.000000+00:00",
     "edited_timestamp":"2026-12-18T09:11:00.000000+00:00",
     "attachments":[{"id":"1500000000000000001","filename":"notes.pdf","url":"https://cdn.discordapp.com/notes.pdf",
                     "content_type":"application/pdf","size":48213}],
     "embeds":[{"type":"rich","title":"Notes","url":"https://example.com/notes"}],
     "message_reference":{"message_id":"9"},
     "thread":{"id":"1300000000000000001","type":11}}]"#;

/// `n` messages with ids counting down from `newest`, newest first.
fn messages(newest: u64, n: u64) -> String {
    let list: Vec<Value> = (0..n)
        .map(|i| {
            json!({ "id": (newest - i).to_string(), "type": 0, "author": { "id": "1", "username": "bot", "bot": true },
                    "content": "x", "timestamp": "t" })
        })
        .collect();
    json!(list).to_string()
}

#[test]
fn reads_the_latest_messages_flattened() {
    let mut transport = FakeTransport::answering([(200, PAGE)]);
    let answer = call(
        "readMessages",
        &json!({ "channelId": CHANNEL }),
        &mut transport,
    )
    .unwrap();
    assert_eq!(
        transport.sent[0].url,
        format!("{API}/channels/{CHANNEL}/messages?limit=50")
    );
    assert_eq!(
        structured_of(&answer),
        json!({
            "channelId": CHANNEL,
            "messages": [
                {
                    "id": "1300000000000000002",
                    "author": { "id": "1400000000000000001", "username": "ada", "globalName": "Ada", "bot": false },
                    "content": "Same here, thanks!",
                    "timestamp": "2026-12-18T09:15:00.000000+00:00",
                    "replyTo": "1300000000000000001",
                    "reactions": [
                        { "emoji": "👍", "count": 2, "me": false },
                        { "emoji": "shipit:1600000000000000001", "count": 1, "me": true }
                    ]
                },
                {
                    "id": "1300000000000000001",
                    "author": { "id": "1400000000000000002", "username": "grace", "bot": false },
                    "content": "The release notes are up",
                    "timestamp": "2026-12-18T09:10:00.000000+00:00",
                    "edited": "2026-12-18T09:11:00.000000+00:00",
                    "attachments": [{ "filename": "notes.pdf", "url": "https://cdn.discordapp.com/notes.pdf", "contentType": "application/pdf", "size": 48213 }],
                    "embeds": [{ "title": "Notes", "url": "https://example.com/notes" }],
                    "threadId": "1300000000000000001"
                }
            ],
            "more": false,
            "oldestId": "1300000000000000001",
            "newestId": "1300000000000000002"
        })
    );
}

#[test]
fn reading_back_follows_pages_until_the_limit() {
    let first = messages(1_300_000_000_000_000_500, 100);
    let second = messages(1_300_000_000_000_000_400, 100);
    let mut transport = FakeTransport::answering([(200, first.as_str()), (200, second.as_str())]);
    let body = json!({ "channelId": CHANNEL, "limit": 200, "before": " 1300000000000000501 " });
    let answer = structured_of(&call("readMessages", &body, &mut transport).unwrap());
    assert_eq!(
        transport.sent[0].url,
        format!("{API}/channels/{CHANNEL}/messages?limit=100&before=1300000000000000501")
    );
    assert_eq!(
        transport.sent[1].url,
        format!("{API}/channels/{CHANNEL}/messages?limit=100&before=1300000000000000401")
    );
    assert_eq!(answer["messages"].as_array().unwrap().len(), 200);
    assert_eq!(answer["more"], true);
    assert_eq!(answer["oldestId"], "1300000000000000301");
    assert_eq!(answer["newestId"], "1300000000000000500");
    assert!(answer.get("note").is_none());
}

#[test]
fn reading_stops_at_a_short_page() {
    let first = messages(1_300_000_000_000_000_500, 100);
    let second = messages(1_300_000_000_000_000_400, 20);
    let mut transport = FakeTransport::answering([(200, first.as_str()), (200, second.as_str())]);
    let body = json!({ "channelId": CHANNEL, "limit": 150 });
    let answer = structured_of(&call("readMessages", &body, &mut transport).unwrap());
    assert_eq!(
        transport.sent[1].url,
        format!("{API}/channels/{CHANNEL}/messages?limit=50&before=1300000000000000401")
    );
    assert_eq!(answer["messages"].as_array().unwrap().len(), 120);
    assert_eq!(answer["more"], false);
}

#[test]
fn reading_forward_pages_after_the_newest() {
    let first = messages(1_300_000_000_000_000_100, 100);
    let second = messages(1_300_000_000_000_000_200, 50);
    let mut transport = FakeTransport::answering([(200, first.as_str()), (200, second.as_str())]);
    let body = json!({ "channelId": CHANNEL, "limit": 150, "after": "1300000000000000000" });
    let answer = structured_of(&call("readMessages", &body, &mut transport).unwrap());
    assert_eq!(
        transport.sent[1].url,
        format!("{API}/channels/{CHANNEL}/messages?limit=50&after=1300000000000000100")
    );
    assert_eq!(answer["newestId"], "1300000000000000200");
    assert_eq!(answer["more"], true);
}

#[test]
fn reading_around_a_message_reads_one_page() {
    let page = messages(1_300_000_000_000_000_105, 10);
    let mut transport = FakeTransport::answering([(200, page.as_str())]);
    let body = json!({ "channelId": CHANNEL, "limit": 10, "around": "1300000000000000100" });
    let answer = structured_of(&call("readMessages", &body, &mut transport).unwrap());
    assert_eq!(
        transport.sent[0].url,
        format!("{API}/channels/{CHANNEL}/messages?limit=10&around=1300000000000000100")
    );
    assert_eq!(answer["more"], false);
}

#[test]
fn messages_without_text_say_why() {
    let hidden = r#"[{"id":"1","type":0,"author":{"id":"2","username":"ada"},"content":"","timestamp":"t"},
                     {"id":"2","type":7,"author":{"id":"3","username":"joiner"},"content":"","timestamp":"t"}]"#;
    let mut transport = FakeTransport::answering([(200, hidden), (200, "[]")]);
    let answer = structured_of(
        &call(
            "readMessages",
            &json!({ "channelId": CHANNEL }),
            &mut transport,
        )
        .unwrap(),
    );
    assert!(
        answer["note"]
            .as_str()
            .unwrap()
            .contains("Message Content intent"),
        "{answer}"
    );
    let empty = structured_of(
        &call(
            "readMessages",
            &json!({ "channelId": CHANNEL }),
            &mut transport,
        )
        .unwrap(),
    );
    assert_eq!(
        empty,
        json!({ "channelId": CHANNEL, "messages": [], "more": false })
    );
}

#[test]
fn reading_refuses_bad_paging() {
    let mut transport = FakeTransport::default();
    for (body, message) in [
        (
            json!({ "channelId": CHANNEL, "limit": 0 }),
            "limit must be 1 to 500",
        ),
        (
            json!({ "channelId": CHANNEL, "limit": 501 }),
            "limit must be 1 to 500",
        ),
        (
            json!({ "channelId": CHANNEL, "before": "1", "after": "2" }),
            "give at most one of before, after and around",
        ),
        (
            json!({ "channelId": CHANNEL, "around": "1", "limit": 101 }),
            "with around, limit must be 1 to 100",
        ),
        (
            json!({ "channelId": CHANNEL, "after": "x" }),
            "after must be a Discord id (a snowflake of digits, such as 1234567890123456789), not \"x\"",
        ),
    ] {
        assert_eq!(
            invalid_of(call("readMessages", &body, &mut transport)),
            message
        );
    }
    assert_eq!(transport.sent.len(), 0, "nothing is sent");
}

#[test]
fn reading_reports_the_api_refusing() {
    let mut transport = FakeTransport::answering([(403, REFUSED)]);
    assert_eq!(
        error_of(call(
            "readMessages",
            &json!({ "channelId": CHANNEL }),
            &mut transport
        )),
        "Discord answered 403: Missing Permissions (code 50013)"
    );
}

const SENT: &str = r#"{"id":"1300000000000000003","channel_id":"1100000000000000002","type":0,
    "author":{"id":"1","username":"bot","bot":true},"content":"v2.4.1 is live",
    "timestamp":"2026-12-18T09:20:00.000000+00:00","edited_timestamp":null}"#;

#[test]
fn sends_text_with_safe_mentions() {
    let mut transport = FakeTransport::answering([(200, SENT)]);
    let body = json!({ "channelId": CHANNEL, "content": "v2.4.1 is live" });
    let answer = structured_of(&call("sendMessage", &body, &mut transport).unwrap());
    assert_eq!(transport.sent[0].method, Method::Post);
    assert_eq!(
        transport.sent[0].url,
        format!("{API}/channels/{CHANNEL}/messages")
    );
    assert_eq!(
        transport.header(0, "content-type"),
        Some("application/json")
    );
    assert_eq!(
        transport.body(0),
        json!({ "content": "v2.4.1 is live", "allowed_mentions": { "parse": ["users", "roles"], "replied_user": false } })
    );
    assert_eq!(
        answer,
        json!({ "id": "1300000000000000003", "channelId": CHANNEL, "timestamp": "2026-12-18T09:20:00.000000+00:00" })
    );
}

#[test]
fn sends_a_silent_reply_with_embeds_to_a_channel_named_by_name() {
    let mut transport = FakeTransport::answering([(200, GUILDS), (200, CHANNELS), (200, SENT)]);
    let embeds = json!([{ "title": "Deploy", "fields": [{ "name": "Took", "value": "4m" }] }]);
    let body = json!({
        "guild": "Acme", "channel": "deploys", "content": "@everyone done", "embeds": embeds,
        "replyTo": "1300000000000000001", "pingReply": true, "silent": true, "mentions": ["everyone"]
    });
    let answer = structured_of(&call("sendMessage", &body, &mut transport).unwrap());
    assert_eq!(
        transport.body(2),
        json!({
            "content": "@everyone done",
            "embeds": embeds,
            "allowed_mentions": { "parse": ["everyone"], "replied_user": true },
            "message_reference": { "message_id": "1300000000000000001", "fail_if_not_exists": true },
            "flags": 4096
        })
    );
    assert_eq!(
        answer["url"],
        "https://discord.com/channels/1000000000000000001/1100000000000000002/1300000000000000003"
    );
}

#[test]
fn a_channel_id_with_its_server_id_gives_a_link() {
    let mut transport = FakeTransport::answering([(200, SENT)]);
    let body = json!({ "channelId": CHANNEL, "guild": "1000000000000000001", "content": "a" });
    let answer = structured_of(&call("sendMessage", &body, &mut transport).unwrap());
    assert_eq!(
        answer["url"],
        format!("https://discord.com/channels/1000000000000000001/{CHANNEL}/1300000000000000003")
    );
}

#[test]
fn sends_a_direct_message_with_a_file() {
    let dm = r#"{"id":"1900000000000000001","type":1,"recipients":[]}"#;
    let mut transport = FakeTransport::answering([(200, dm), (200, SENT)]);
    let body = json!({
        "userId": "1400000000000000001", "content": "Your report",
        "files": [{ "filename": "report.csv", "data": "aWQsdG90YWwK", "description": "totals", "spoiler": true },
                  { "filename": "b.png", "data": "data:image/png;base64,iVBO" }]
    });
    let answer = structured_of(&call("sendMessage", &body, &mut transport).unwrap());
    assert_eq!(transport.sent[0].url, format!("{API}/users/@me/channels"));
    assert_eq!(
        transport.body(0),
        json!({ "recipient_id": "1400000000000000001" })
    );
    assert_eq!(
        transport.sent[1].url,
        format!("{API}/channels/1900000000000000001/messages")
    );
    let content_type = transport.header(1, "content-type").unwrap();
    assert!(
        content_type.starts_with("multipart/form-data; boundary="),
        "{content_type}"
    );
    let form = String::from_utf8_lossy(&transport.sent[1].body);
    assert!(form.contains("name=\"payload_json\""), "{form}");
    assert!(
        form.contains(r#""attachments":[{"id":0,"filename":"report.csv","description":"totals","is_spoiler":true},{"id":1,"filename":"b.png"}]"#),
        "{form}"
    );
    assert!(
        form.contains(
            "name=\"files[0]\"; filename=\"report.csv\"\r\ncontent-type: text/csv\r\n\r\nid,total\n"
        ),
        "{form}"
    );
    assert!(
        form.contains("name=\"files[1]\"; filename=\"b.png\"\r\ncontent-type: image/png"),
        "{form}"
    );
    assert_eq!(
        answer["url"],
        "https://discord.com/channels/@me/1900000000000000001/1300000000000000003"
    );
}

#[test]
fn sending_refuses_what_discord_would() {
    let long = "x".repeat(2001);
    let field = json!({ "name": "n", "value": "v" });
    let big_embed = json!({ "description": "d".repeat(4000) });
    let file = json!({ "filename": "a.txt", "data": "YQ==" });
    let mut transport = FakeTransport::default();
    for (body, message) in [
        (
            json!({ "channelId": CHANNEL, "content": long }),
            "content has 2001 characters; Discord takes at most 2000 in one message: shorten it, or send it as several messages or as a file",
        ),
        (
            json!({ "channelId": CHANNEL }),
            "give content, embeds or files: the message is empty",
        ),
        (
            json!({ "channelId": CHANNEL, "content": "", "embeds": [], "files": [] }),
            "give content, embeds or files: the message is empty",
        ),
        (
            json!({ "channelId": CHANNEL, "embeds": vec![json!({}); 11] }),
            "11 embeds; a message takes at most 10",
        ),
        (
            json!({ "channelId": CHANNEL, "embeds": ["x"] }),
            "embeds[0] must be an object",
        ),
        (
            json!({ "channelId": CHANNEL, "embeds": [{ "title": "t".repeat(257) }] }),
            "embeds[0].title has 257 characters; at most 256",
        ),
        (
            json!({ "channelId": CHANNEL, "embeds": [{ "footer": { "text": "f".repeat(2049) } }] }),
            "embeds[0].footer.text has 2049 characters; at most 2048",
        ),
        (
            json!({ "channelId": CHANNEL, "embeds": [{ "fields": vec![field.clone(); 26] }] }),
            "embeds[0] has 26 fields; an embed takes at most 25",
        ),
        (
            json!({ "channelId": CHANNEL, "embeds": [{ "fields": [field, { "name": "n", "value": "v".repeat(1025) }] }] }),
            "embeds[0].fields[1].value has 1025 characters; at most 1024",
        ),
        (
            json!({ "channelId": CHANNEL, "embeds": [big_embed.clone(), big_embed] }),
            "the embeds have 8000 characters of text in all; Discord takes at most 6000",
        ),
        (
            json!({ "channelId": CHANNEL, "files": vec![file; 11] }),
            "11 files; a message takes at most 10",
        ),
        (
            json!({ "channelId": CHANNEL, "files": [{ "filename": " ", "data": "YQ==" }] }),
            "files[0].filename is empty",
        ),
        (
            json!({ "channelId": CHANNEL, "content": "a", "replyTo": "latest" }),
            "replyTo must be a Discord id (a snowflake of digits, such as 1234567890123456789), not \"latest\"",
        ),
        (
            json!({ "userId": "1", "channelId": CHANNEL, "content": "a" }),
            "give userId or a channel, not both",
        ),
        (
            json!({ "userId": "1", "channel": "general", "content": "a" }),
            "give userId or a channel, not both",
        ),
        (
            json!({ "userId": "ada", "content": "a" }),
            "userId must be a Discord id (a snowflake of digits, such as 1234567890123456789), not \"ada\"",
        ),
    ] {
        assert_eq!(
            invalid_of(call("sendMessage", &body, &mut transport)),
            message,
            "{body}"
        );
    }
    let not_base64 = json!({ "channelId": CHANNEL, "files": [{ "filename": "a", "data": "!!" }] });
    assert!(
        invalid_of(call("sendMessage", &not_base64, &mut transport))
            .starts_with("files[0].data is not base64")
    );
    assert_eq!(transport.sent.len(), 0, "nothing is sent");
}

#[test]
fn sending_refuses_more_than_25_mib_of_files() {
    let data = "A".repeat(26 * 1024 * 1024 / 3 * 4);
    let body = json!({ "channelId": CHANNEL, "files": [{ "filename": "big.bin", "data": data }] });
    let message = invalid_of(call("sendMessage", &body, &mut FakeTransport::default()));
    assert!(
        message.ends_with("Discord takes at most 25 MiB in one message"),
        "{message}"
    );
}

#[test]
fn sending_reports_the_api_refusing() {
    let error = "Discord answered 403: Missing Permissions (code 50013)";
    for (body, answers) in [
        (
            json!({ "userId": "1", "content": "a" }),
            vec![(403, REFUSED)],
        ),
        (
            json!({ "channelId": CHANNEL, "content": "a" }),
            vec![(403, REFUSED)],
        ),
        (
            json!({ "channel": "general", "content": "a" }),
            vec![(403, REFUSED)],
        ),
    ] {
        let mut transport = FakeTransport::answering(answers);
        assert_eq!(error_of(call("sendMessage", &body, &mut transport)), error);
    }
}

#[test]
fn edits_the_bots_message() {
    let edited = r#"{"id":"1300000000000000003","content":"v2.4.2 is live","timestamp":"t",
        "edited_timestamp":"2026-12-18T09:25:00.000000+00:00"}"#;
    let mut transport = FakeTransport::answering([(200, edited)]);
    let body = json!({ "channelId": CHANNEL, "messageId": "1300000000000000003", "content": "v2.4.2 is live", "embeds": [] });
    let answer = structured_of(&call("editMessage", &body, &mut transport).unwrap());
    assert_eq!(transport.sent[0].method, Method::Patch);
    assert_eq!(
        transport.sent[0].url,
        format!("{API}/channels/{CHANNEL}/messages/1300000000000000003")
    );
    assert_eq!(
        transport.body(0),
        json!({ "content": "v2.4.2 is live", "embeds": [], "allowed_mentions": { "parse": ["users", "roles"], "replied_user": false } })
    );
    assert_eq!(
        answer,
        json!({ "id": "1300000000000000003", "channelId": CHANNEL, "content": "v2.4.2 is live", "edited": "2026-12-18T09:25:00.000000+00:00" })
    );
}

#[test]
fn editing_refuses_what_discord_would() {
    let mut transport = FakeTransport::default();
    for (body, message) in [
        (
            json!({ "channelId": CHANNEL, "messageId": "1" }),
            "give content or embeds to change",
        ),
        (
            json!({ "channelId": "x", "messageId": "1", "content": "a" }),
            "channelId must be a Discord id (a snowflake of digits, such as 1234567890123456789), not \"x\"",
        ),
        (
            json!({ "channelId": CHANNEL, "messageId": "", "content": "a" }),
            "messageId must be a Discord id (a snowflake of digits, such as 1234567890123456789), not \"\"",
        ),
    ] {
        assert_eq!(
            invalid_of(call("editMessage", &body, &mut transport)),
            message
        );
    }
    let long = json!({ "channelId": CHANNEL, "messageId": "1", "content": "é".repeat(2001) });
    assert!(
        invalid_of(call("editMessage", &long, &mut transport))
            .starts_with("content has 2001 characters")
    );
    let mut transport = FakeTransport::answering([(403, REFUSED)]);
    let body = json!({ "channelId": CHANNEL, "messageId": "1", "content": "a" });
    assert_eq!(
        error_of(call("editMessage", &body, &mut transport)),
        "Discord answered 403: Missing Permissions (code 50013)"
    );
}

#[test]
fn deletes_a_message() {
    let mut transport = FakeTransport::answering([
        (204, ""),
        (404, r#"{"message":"Unknown Message","code":10008}"#),
    ]);
    let body = json!({ "channelId": CHANNEL, "messageId": "1300000000000000003" });
    let answer = structured_of(&call("deleteMessage", &body, &mut transport).unwrap());
    assert_eq!(transport.sent[0].method, Method::Delete);
    assert_eq!(
        transport.sent[0].url,
        format!("{API}/channels/{CHANNEL}/messages/1300000000000000003")
    );
    assert_eq!(
        answer,
        json!({ "deleted": "1300000000000000003", "channelId": CHANNEL })
    );
    assert_eq!(
        error_of(call("deleteMessage", &body, &mut transport)),
        "Discord answered 404: Unknown Message (code 10008)"
    );
    let bad = json!({ "channelId": "a", "messageId": "1" });
    assert!(
        invalid_of(call("deleteMessage", &bad, &mut transport)).starts_with("channelId must be")
    );
    let bad = json!({ "channelId": "1", "messageId": "b" });
    assert!(
        invalid_of(call("deleteMessage", &bad, &mut transport)).starts_with("messageId must be")
    );
}

#[test]
fn reacts_with_unicode_and_custom_emoji() {
    let mut transport = FakeTransport::answering([(204, ""), (204, ""), (204, "")]);
    let base = format!("{API}/channels/{CHANNEL}/messages/1300000000000000001/reactions");
    let answer = structured_of(
        &call(
            "react",
            &json!({ "channelId": CHANNEL, "messageId": "1300000000000000001", "emoji": " ✅ " }),
            &mut transport,
        )
        .unwrap(),
    );
    assert_eq!(transport.sent[0].method, Method::Put);
    assert_eq!(transport.sent[0].url, format!("{base}/%E2%9C%85/@me"));
    assert_eq!(
        answer,
        json!({ "channelId": CHANNEL, "messageId": "1300000000000000001", "emoji": "✅", "reacted": true })
    );
    let answer = structured_of(
        &call(
            "react",
            &json!({ "channelId": CHANNEL, "messageId": "1300000000000000001", "emoji": "<a:shipit:1600000000000000001>", "remove": true }),
            &mut transport,
        )
        .unwrap(),
    );
    assert_eq!(transport.sent[1].method, Method::Delete);
    assert_eq!(
        transport.sent[1].url,
        format!("{base}/shipit%3A1600000000000000001/@me")
    );
    assert_eq!(answer["reacted"], false);
    call(
        "react",
        &json!({ "channelId": CHANNEL, "messageId": "1300000000000000001", "emoji": "<:shipit:1600000000000000001>" }),
        &mut transport,
    )
    .unwrap();
    assert_eq!(
        transport.sent[2].url,
        format!("{base}/shipit%3A1600000000000000001/@me")
    );
}

#[test]
fn reacting_refuses_what_is_not_an_emoji() {
    let mut transport = FakeTransport::default();
    for emoji in ["", ":thumbsup:", "shipit:abc", ":1600000000000000001", "<>"] {
        let body = json!({ "channelId": CHANNEL, "messageId": "1", "emoji": emoji });
        assert!(
            invalid_of(call("react", &body, &mut transport))
                .starts_with("emoji must be the emoji itself"),
            "{emoji}"
        );
    }
    for body in [
        json!({ "channelId": "x", "messageId": "1", "emoji": "✅" }),
        json!({ "channelId": "1", "messageId": "x", "emoji": "✅" }),
    ] {
        assert!(invalid_of(call("react", &body, &mut transport)).contains("must be a Discord id"));
    }
    let mut transport =
        FakeTransport::answering([(404, r#"{"message":"Unknown Emoji","code":10014}"#)]);
    let body = json!({ "channelId": CHANNEL, "messageId": "1", "emoji": "✅" });
    assert_eq!(
        error_of(call("react", &body, &mut transport)),
        "Discord answered 404: Unknown Emoji (code 10014)"
    );
}
