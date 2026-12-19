// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use mesher_connectors_kit::fake::{FakeSettings, FakeTransport};
use mesher_sdk::http::Method;
use serde_json::{Value, json};

use super::{SITE, answering, fails_at_every_step, ok, param, path_of, query_of, refused};

/// A conversation.
fn chat() -> Value {
    json!({ "id": "user-123", "person": { "name": "Ada Lovelace" }, "unread": 1, "agent": null })
}

#[test]
fn list_chats_reads_active_or_archived_conversations() {
    let mut transport = answering(&[json!({ "list": [chat()], "cardinality": 1 })]);
    let args = json!({ "from": "7daysAgo", "to": "today", "limit": 5, "offset": 0 });
    let answer = ok("listChats", &args, &mut transport);
    assert_eq!(path_of(&transport, 0), "chat/v1/chats");
    assert_eq!(
        query_of(&transport, 0),
        vec![
            ("site_token".into(), SITE.into()),
            ("from".into(), "2026-12-12".into()),
            ("to".into(), "2026-12-19".into()),
            ("limit".into(), "0,5".into()),
        ]
    );
    assert_eq!(
        answer,
        json!({
            "siteToken": SITE, "archived": false, "total": 1, "count": 1,
            "chats": [{ "id": "user-123", "person": { "name": "Ada Lovelace" }, "unread": 1 }]
        })
    );

    let mut transport = answering(&[json!([chat(), chat()])]);
    let answer = ok(
        "listChats",
        &json!({ "archived": true, "limit": 2 }),
        &mut transport,
    );
    assert_eq!(path_of(&transport, 0), "chat/v1/archivedChats");
    assert_eq!(answer["archived"], true);
    assert_eq!(answer["nextOffset"], 2);

    refused(
        "listChats",
        &json!({ "limit": 0 }),
        "limit must be from 1 to 250",
    );
    refused("listChats", &json!({ "from": "soon" }), "from \"soon\"");
}

#[test]
fn get_chat_reads_the_conversation_and_its_messages_or_feed() {
    let messages = json!({ "list": [{ "id": "m-1", "content": "Hi", "from": "client" }] });
    let mut transport = answering(&[chat(), messages]);
    let answer = ok("getChat", &json!({ "chatId": "user-123" }), &mut transport);
    assert_eq!(path_of(&transport, 0), "chat/v1/chats/user-123");
    assert_eq!(path_of(&transport, 1), "chat/v1/chats/user-123/messages");
    assert_eq!(param(&transport, 1, "limit").unwrap(), "0,50");
    assert_eq!(
        answer,
        json!({
            "siteToken": SITE,
            "chat": { "id": "user-123", "person": { "name": "Ada Lovelace" }, "unread": 1 },
            "messages": [{ "id": "m-1", "content": "Hi", "from": "client" }]
        })
    );

    let mut transport = answering(&[chat(), json!([])]);
    let args = json!({ "chatId": "email:ada@example.com", "events": true, "messages": 3 });
    ok("getChat", &args, &mut transport);
    assert_eq!(
        path_of(&transport, 1),
        "chat/v1/chats/email%3Aada%40example.com/feed"
    );
    assert_eq!(param(&transport, 1, "limit").unwrap(), "0,3");

    refused("getChat", &json!({ "chatId": "" }), "chatId is empty");
    refused(
        "getChat",
        &json!({ "chatId": "a", "messages": 0 }),
        "messages must be",
    );
}

#[test]
fn reply_to_chat_sends_notes_and_archives_in_order() {
    let mut transport = FakeTransport::answering([
        (200, r#"{"id":"m-9","content":"Yes","from":"agent"}"#),
        (200, ""),
        (200, ""),
    ]);
    let args = json!({ "chatId": "user-123", "message": " Yes ", "note": "Plan", "archive": true });
    let answer = ok("replyToChat", &args, &mut transport);
    let paths: Vec<String> = (0..3).map(|n| path_of(&transport, n)).collect();
    assert_eq!(
        paths,
        [
            "chat/v1/chats/user-123/messages",
            "chat/v1/chats/user-123/notes",
            "chat/v1/chats/user-123/archive",
        ]
    );
    assert!(
        transport
            .sent
            .iter()
            .all(|sent| sent.method == Method::Post)
    );
    assert_eq!(transport.body(0), json!({ "content": "Yes" }));
    assert_eq!(transport.body(1), json!({ "content": "Plan" }));
    assert_eq!(transport.body(2), json!({}));
    assert_eq!(
        answer,
        json!({
            "siteToken": SITE, "chatId": "user-123",
            "message": { "id": "m-9", "content": "Yes", "from": "agent" },
            "note": { "content": "Plan" },
            "archived": true
        })
    );

    let mut transport = answering(&[json!({})]);
    let answer = ok(
        "replyToChat",
        &json!({ "chatId": "user-123", "archive": false }),
        &mut transport,
    );
    assert_eq!(path_of(&transport, 0), "chat/v1/chats/user-123/unarchive");
    assert_eq!(
        answer,
        json!({ "siteToken": SITE, "chatId": "user-123", "archived": false })
    );

    let mut transport = answering(&[json!({})]);
    let answer = ok(
        "replyToChat",
        &json!({ "chatId": "user-123", "note": "VIP" }),
        &mut transport,
    );
    assert_eq!(path_of(&transport, 0), "chat/v1/chats/user-123/notes");
    assert_eq!(answer["note"], json!({}));
    assert!(answer.get("archived").is_none());

    refused(
        "replyToChat",
        &json!({ "chatId": "a" }),
        "give a message, a note or archive",
    );
    refused(
        "replyToChat",
        &json!({ "chatId": " ", "archive": true }),
        "chatId is empty",
    );
    refused(
        "replyToChat",
        &json!({ "chatId": "a", "message": "" }),
        "message is empty",
    );
    refused(
        "replyToChat",
        &json!({ "chatId": "a", "note": " " }),
        "note is empty",
    );
}

#[test]
fn chat_tools_stop_at_the_step_that_fails() {
    let none = FakeSettings::default();
    let one_site = json!([{ "site_token": SITE, "name": "Wiki" }]);
    fails_at_every_step(
        "listChats",
        &json!({}),
        &[one_site.clone(), json!([])],
        &none,
    );
    fails_at_every_step(
        "getChat",
        &json!({ "chatId": "a" }),
        &[one_site.clone(), chat(), json!([])],
        &none,
    );
    let args = json!({ "chatId": "a", "message": "m", "note": "n", "archive": true });
    fails_at_every_step(
        "replyToChat",
        &args,
        &[one_site, json!({}), json!({}), json!({})],
        &none,
    );
}
