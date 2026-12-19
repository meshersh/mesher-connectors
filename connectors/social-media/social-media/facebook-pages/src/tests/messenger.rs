// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use mesher_connectors_kit::fake::FakeTransport;
use serde_json::json;

use crate::tests::{COMMENT, PAGE, PAGE_TOKEN, POST, answer_of, param, refuses, sent};

#[test]
fn list_conversations_reads_the_inbox_with_its_newest_messages() {
    let mut transport = FakeTransport::answering([
        (200, PAGE_TOKEN),
        (
            200,
            r#"{"data":[{"id":"t_10161234567890123","updated_time":"2026-12-18T09:41:07+0000","link":"/examplebakery/inbox/10161234567890123","snippet":"Do you deliver?","message_count":4,"unread_count":1,"can_reply":true,"participants":{"data":[{"id":"104729381234567","name":"Example Bakery","email":"104729381234567@facebook.com"},{"id":"7301234567890123","name":"Ana Muster","email":"7301234567890123@facebook.com"}]},"messages":{"data":[{"id":"m_1","message":"Do you deliver?","created_time":"2026-12-18T09:41:07+0000","from":{"id":"7301234567890123","name":"Ana Muster"}},{"id":"m_0","message":"Hi Ana","created_time":"2026-12-18T09:30:55+0000","from":{"id":"104729381234567","name":"Example Bakery"}},{"id":"m_x"}],"paging":{"cursors":{"after":"M"}}}},{"id":"t_2","participants":{"data":[{"id":"104729381234567"}]}}],"paging":{"cursors":{"after":"E"},"next":"https://graph.facebook.com/next"}}"#,
        ),
    ]);
    let body = json!({ "pageId": PAGE, "limit": 2, "messages": 3, "userId": "7301234567890123" });
    let answer = answer_of("listConversations", &body, &mut transport);
    assert_eq!(
        answer,
        json!({
            "pageId": PAGE,
            "count": 2,
            "conversations": [
                {
                    "id": "t_10161234567890123",
                    "customer": { "id": "7301234567890123", "name": "Ana Muster" },
                    "updatedTime": "2026-12-18T09:41:07+0000",
                    "snippet": "Do you deliver?",
                    "messageCount": 4,
                    "unreadCount": 1,
                    "canReply": true,
                    "link": "/examplebakery/inbox/10161234567890123",
                    "messages": [
                        {
                            "id": "m_1",
                            "createdTime": "2026-12-18T09:41:07+0000",
                            "from": { "id": "7301234567890123", "name": "Ana Muster" },
                            "fromPage": false,
                            "text": "Do you deliver?"
                        },
                        {
                            "id": "m_0",
                            "createdTime": "2026-12-18T09:30:55+0000",
                            "from": { "id": "104729381234567", "name": "Example Bakery" },
                            "fromPage": true,
                            "text": "Hi Ana"
                        },
                        { "id": "m_x", "fromPage": false, "text": "" }
                    ]
                },
                { "id": "t_2" }
            ],
            "next": "E"
        })
    );
    assert_eq!(
        sent(&transport, 1),
        "Get https://graph.facebook.com/v27.0/104729381234567/conversations"
    );
    assert_eq!(
        param(&transport, 1, "platform").as_deref(),
        Some("messenger")
    );
    assert_eq!(
        param(&transport, 1, "fields").as_deref(),
        Some(
            "id,updated_time,link,snippet,message_count,unread_count,can_reply,participants,messages.limit(3){id,message,created_time,from}"
        )
    );
    assert_eq!(
        param(&transport, 1, "user_id").as_deref(),
        Some("7301234567890123")
    );
    assert_eq!(param(&transport, 1, "limit").as_deref(), Some("2"));
    assert_eq!(
        param(&transport, 1, "access_token").as_deref(),
        Some("EAAPage")
    );
}

#[test]
fn list_conversations_can_skip_messages() {
    let mut transport = FakeTransport::answering([(200, PAGE_TOKEN), (200, r#"{"data":[]}"#)]);
    let body = json!({ "pageId": PAGE, "messages": 0 });
    let answer = answer_of("listConversations", &body, &mut transport);
    assert_eq!(
        answer,
        json!({ "pageId": PAGE, "count": 0, "conversations": [] })
    );
    assert_eq!(
        param(&transport, 1, "fields").as_deref(),
        Some("id,updated_time,link,snippet,message_count,unread_count,can_reply,participants")
    );
    assert_eq!(param(&transport, 1, "user_id"), None);
    assert_eq!(param(&transport, 1, "limit").as_deref(), Some("20"));
}

#[test]
fn list_conversations_checks_its_input() {
    let cases = [
        (
            json!({ "pageId": PAGE, "messages": 21 }),
            "messages must be 0 to 20",
        ),
        (
            json!({ "pageId": PAGE, "limit": 101 }),
            "limit must be 1 to 100",
        ),
        (json!({ "pageId": PAGE, "userId": "ana" }), "userId"),
        (json!({ "pageId": "x" }), "pageId"),
    ];
    for (body, needle) in cases {
        refuses("listConversations", &body, needle);
    }
}

#[test]
fn send_message_answers_a_person() {
    let mut transport = FakeTransport::answering([
        (200, PAGE_TOKEN),
        (
            200,
            r#"{"recipient_id":"7301234567890123","message_id":"m_2"}"#,
        ),
    ]);
    let body =
        json!({ "pageId": PAGE, "recipientId": "7301234567890123", "text": " Yes, on Tuesdays. " });
    let answer = answer_of("sendMessage", &body, &mut transport);
    assert_eq!(
        answer,
        json!({ "pageId": PAGE, "recipientId": "7301234567890123", "messageId": "m_2", "messagingType": "RESPONSE" })
    );
    assert_eq!(
        sent(&transport, 1),
        "Post https://graph.facebook.com/v27.0/104729381234567/messages"
    );
    assert_eq!(
        param(&transport, 1, "access_token").as_deref(),
        Some("EAAPage")
    );
    assert_eq!(
        transport.header(1, "content-type"),
        Some("application/json")
    );
    assert_eq!(
        transport.body(1),
        json!({
            "recipient": { "id": "7301234567890123" },
            "messaging_type": "RESPONSE",
            "message": { "text": "Yes, on Tuesdays." }
        })
    );
}

#[test]
fn send_message_replies_privately_or_as_a_human_agent() {
    let sent_body = r#"{"message_id":"m_3"}"#;
    let mut transport = FakeTransport::answering([(200, PAGE_TOKEN), (200, sent_body)]);
    let body = json!({ "pageId": PAGE, "commentId": COMMENT, "text": "Hi", "humanAgent": true });
    let answer = answer_of("sendMessage", &body, &mut transport);
    assert_eq!(
        answer,
        json!({ "pageId": PAGE, "messageId": "m_3", "messagingType": "MESSAGE_TAG" })
    );
    assert_eq!(
        transport.body(1),
        json!({
            "recipient": { "comment_id": COMMENT },
            "messaging_type": "MESSAGE_TAG",
            "tag": "HUMAN_AGENT",
            "message": { "text": "Hi" }
        })
    );

    let mut transport = FakeTransport::answering([(200, PAGE_TOKEN), (200, sent_body)]);
    let body = json!({ "pageId": PAGE, "postId": POST, "text": "Hi", "humanAgent": false });
    answer_of("sendMessage", &body, &mut transport);
    assert_eq!(transport.body(1)["recipient"], json!({ "post_id": POST }));
    assert_eq!(transport.body(1)["messaging_type"], "RESPONSE");
}

#[test]
fn send_message_checks_its_input() {
    let cases = [
        (
            json!({ "pageId": PAGE, "text": "Hi" }),
            "name one recipient",
        ),
        (
            json!({ "pageId": PAGE, "recipientId": "7", "commentId": COMMENT, "text": "Hi" }),
            "name one recipient",
        ),
        (
            json!({ "pageId": PAGE, "recipientId": "ana", "text": "Hi" }),
            "recipientId",
        ),
        (
            json!({ "pageId": PAGE, "recipientId": "7", "text": "  " }),
            "text is empty",
        ),
        (
            json!({ "pageId": "x", "recipientId": "7", "text": "Hi" }),
            "pageId",
        ),
    ];
    for (body, needle) in cases {
        refuses("sendMessage", &body, needle);
    }
}
