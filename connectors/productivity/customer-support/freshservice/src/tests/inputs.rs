// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! Input that Freshservice would refuse, refused before anything is sent.

use mesher_connectors_kit::fake::{FakeSettings, FakeTransport};
use serde_json::{Value, json};

use super::{call_with, invalid_of, refused};

/// `(tool, body, what the refusal says)`; `LONG` in a body stands for 600
/// characters.
const CASES: &[(&str, &str, &str)] = &[
    (
        "findTickets",
        r#"{"type": "incident", "status": "open"}"#,
        "type and view read the ticket list",
    ),
    (
        "findTickets",
        r#"{"view": "mine"}"#,
        "view \"mine\" is not one of",
    ),
    (
        "findTickets",
        r#"{"type": "problem"}"#,
        "type \"problem\" is not one of",
    ),
    (
        "findTickets",
        r#"{"type": "incident", "limit": 0}"#,
        "limit must be 1 to 100",
    ),
    (
        "findTickets",
        r#"{"type": "incident", "page": 0}"#,
        "page counts from 1",
    ),
    (
        "findTickets",
        r#"{"type": "incident", "updatedSince": "soon"}"#,
        "updatedSince \"soon\" is not a date",
    ),
    (
        "findTickets",
        r#"{"status": "open", "limit": 10}"#,
        "limit applies to lists only",
    ),
    (
        "findTickets",
        r#"{"status": "open", "page": 0}"#,
        "page counts from 1",
    ),
    (
        "findTickets",
        r#"{"status": "done"}"#,
        "status \"done\" is not one of open, pending, resolved, closed, or a custom status",
    ),
    ("findTickets", r#"{"status": 1}"#, "status 1 is not one of"),
    (
        "findTickets",
        r#"{"status": []}"#,
        "status is an empty list",
    ),
    (
        "findTickets",
        r#"{"priority": ["high", "asap"]}"#,
        "priority \"asap\" is not one of low, medium, high, urgent",
    ),
    (
        "findTickets",
        r#"{"urgency": "urgent"}"#,
        "urgency \"urgent\" is not one of low, medium, high",
    ),
    (
        "findTickets",
        r#"{"requester": "Maya Patel"}"#,
        "requester \"Maya Patel\" is neither an id nor an email",
    ),
    (
        "findTickets",
        r#"{"createdSince": "last week"}"#,
        "createdSince \"last week\" is not a date",
    ),
    (
        "findTickets",
        r#"{"query": "LONG"}"#,
        "the tickets filter is 602 characters long",
    ),
    ("getTicket", "{}", "id"),
    (
        "createTicket",
        r#"{"subject": " ", "description": "x", "email": "a@b.c"}"#,
        "a ticket needs a subject and a description",
    ),
    (
        "createTicket",
        r#"{"subject": "s", "description": "d"}"#,
        "name the requester",
    ),
    (
        "createTicket",
        r#"{"subject": "s", "description": "d", "phone": "+1 555"}"#,
        "a requester given by phone alone needs a name too",
    ),
    (
        "createTicket",
        r#"{"subject": "s", "description": "d", "email": "a@b.c", "status": "new"}"#,
        "status \"new\" is not one of",
    ),
    (
        "createTicket",
        r#"{"subject": "s", "description": "d", "email": "a@b.c", "source": "fax"}"#,
        "source \"fax\" is not one of email, portal, phone, chat, feedback_widget, walkup, slack",
    ),
    ("updateTicket", r#"{"id": 1}"#, "nothing to change"),
    (
        "updateTicket",
        r#"{"id": 1, "tags": ["a"], "addTags": ["b"]}"#,
        "give tags (the whole new list) or addTags/removeTags, not both",
    ),
    (
        "updateTicket",
        r#"{"id": 1, "replyCc": ["a@b.c"]}"#,
        "replyCc and replyBcc go with a reply",
    ),
    (
        "updateTicket",
        r#"{"id": 1, "notePublic": true}"#,
        "notePublic and notifyEmails go with a note",
    ),
    (
        "updateTicket",
        r#"{"id": 1, "reply": "  "}"#,
        "the reply is empty",
    ),
    (
        "updateTicket",
        r#"{"id": 1, "note": ""}"#,
        "the note is empty",
    ),
    (
        "updateTicket",
        r#"{"id": 1, "impact": "huge"}"#,
        "impact \"huge\" is not one of low, medium, high",
    ),
    (
        "findCatalogItems",
        r#"{"id": 12, "term": "mac"}"#,
        "id reads one item",
    ),
    (
        "findCatalogItems",
        r#"{"term": "mac", "category": 3}"#,
        "give term (words) or category, not both",
    ),
    (
        "findCatalogItems",
        r#"{"limit": 31}"#,
        "limit must be 1 to 30",
    ),
    (
        "requestCatalogItem",
        r#"{"item": 12, "quantity": 0}"#,
        "quantity counts from 1",
    ),
    (
        "requestCatalogItem",
        r#"{"item": 12, "requestedFor": "Maya"}"#,
        "requestedFor takes an email address",
    ),
    (
        "requestCatalogItem",
        r#"{"item": 12, "email": "omar"}"#,
        "email takes an email address",
    ),
    (
        "findAssets",
        r#"{"name": "mac", "assetTag": "A-1"}"#,
        "search by one of name, serialNumber or assetTag at a time",
    ),
    (
        "findAssets",
        r#"{"id": 3, "state": "In Use"}"#,
        "id reads one asset",
    ),
    (
        "findAssets",
        r#"{"id": 3, "user": 4}"#,
        "id reads one asset",
    ),
    (
        "findAssets",
        r#"{"id": 3, "query": "agent_id:5"}"#,
        "id reads one asset",
    ),
    (
        "findAssets",
        r#"{"id": 3, "name": "mac"}"#,
        "id reads one asset",
    ),
    (
        "findAssets",
        r#"{"state": "In Use", "limit": 5}"#,
        "limit applies to lists only",
    ),
    (
        "findAssets",
        r#"{"state": "In Use", "page": 41}"#,
        "page must be 1 to 40: Freshservice answers the first 1200 filtered assets only",
    ),
    ("findAssets", r#"{"limit": 101}"#, "limit must be 1 to 100"),
    (
        "findAssets",
        r#"{"user": "Maya"}"#,
        "user \"Maya\" is neither an id nor an email",
    ),
    ("findAssets", r#"{"name": "LONG"}"#, "the assets filter is"),
    ("findAssets", r#"{"query": "LONG"}"#, "the assets filter is"),
    (
        "findPeople",
        r#"{"kind": "vendor"}"#,
        "kind \"vendor\" is not one of requester, agent, any",
    ),
    (
        "findPeople",
        r#"{"id": 3, "email": "a@b.c"}"#,
        "id reads one person",
    ),
    (
        "findPeople",
        r#"{"email": "a@b.c", "page": 41}"#,
        "page must be 1 to 40",
    ),
    ("findPeople", r#"{"limit": 0}"#, "limit must be 1 to 100"),
    (
        "findPeople",
        r#"{"query": "LONG", "kind": "agent"}"#,
        "the people filter is",
    ),
    (
        "findChanges",
        r#"{"kind": "release"}"#,
        "kind \"release\" is not one of change, problem",
    ),
    (
        "findChanges",
        r#"{"id": 5, "status": "open"}"#,
        "id reads one record",
    ),
    (
        "findChanges",
        r#"{"id": 5, "view": "my_open"}"#,
        "id reads one record",
    ),
    (
        "findChanges",
        r#"{"id": 5, "updatedSince": "today"}"#,
        "id reads one record",
    ),
    (
        "findChanges",
        r#"{"kind": "problem", "status": "open"}"#,
        "Freshservice lists problems without filters",
    ),
    (
        "findChanges",
        r#"{"kind": "problem", "view": "x"}"#,
        "Freshservice lists problems without filters",
    ),
    (
        "findChanges",
        r#"{"kind": "problem", "updatedSince": "today"}"#,
        "Freshservice lists problems without filters",
    ),
    (
        "findChanges",
        r#"{"kind": "problem", "limit": 0}"#,
        "limit must be 1 to 100",
    ),
    (
        "findChanges",
        r#"{"risk": "high", "view": "my_open"}"#,
        "view cannot go with field filters",
    ),
    (
        "findChanges",
        r#"{"risk": "high", "limit": 5}"#,
        "limit applies to lists only",
    ),
    (
        "findChanges",
        r#"{"risk": "extreme"}"#,
        "risk \"extreme\" is not one of low, medium, high, very_high",
    ),
    (
        "findChanges",
        r#"{"risk": "high", "updatedSince": "x"}"#,
        "updatedSince \"x\" is not a date",
    ),
    (
        "findChanges",
        r#"{"query": "LONG"}"#,
        "the changes filter is",
    ),
    ("findChanges", r#"{"limit": 0}"#, "limit must be 1 to 100"),
    (
        "findChanges",
        r#"{"updatedSince": "x"}"#,
        "updatedSince \"x\" is not a date",
    ),
    (
        "searchSolutions",
        "{}",
        "give term (words to search for) or id",
    ),
    (
        "searchSolutions",
        r#"{"term": "vpn", "id": 3}"#,
        "give term (words to search for) or id",
    ),
    (
        "searchSolutions",
        r#"{"id": 3, "limit": 3}"#,
        "limit goes with term",
    ),
    (
        "searchSolutions",
        r#"{"term": "vpn", "limit": 31}"#,
        "limit must be 1 to 30",
    ),
];

#[test]
fn input_freshservice_would_refuse_is_refused_before_sending() {
    for (tool, body, part) in CASES {
        let body: Value = serde_json::from_str(&body.replace("LONG", &"x".repeat(600))).unwrap();
        refused(tool, &body, part);
    }
}

#[test]
fn the_subdomain_is_read_from_a_label_a_host_or_a_url() {
    for given in [
        "acme",
        "ACME.freshservice.com",
        "https://acme.freshservice.com/a/tickets",
    ] {
        let settings = FakeSettings::new([("subdomain", given)]);
        let mut transport = FakeTransport::answering([(200, r#"{"article": {"id": 1}}"#)]);
        call_with(
            "searchSolutions",
            &json!({ "id": 1 }),
            &mut transport,
            &settings,
        )
        .unwrap();
        assert_eq!(
            transport.sent[0].url, "https://acme.freshservice.com/api/v2/solutions/articles/1",
            "{given}"
        );
    }
    for given in ["-acme", "acme_it", "acme-", "a.b.example.com"] {
        let settings = FakeSettings::new([("subdomain", given)]);
        let mut transport = FakeTransport::default();
        let message = invalid_of(call_with(
            "getAccount",
            &json!({}),
            &mut transport,
            &settings,
        ));
        assert!(
            message.contains("is not a Freshservice subdomain"),
            "{given}: {message}"
        );
    }
    let mut transport = FakeTransport::default();
    let message = invalid_of(call_with(
        "getAccount",
        &json!({}),
        &mut transport,
        &FakeSettings::new([]),
    ));
    assert!(
        message.contains("the subdomain input is not set"),
        "{message}"
    );
}

#[test]
fn a_base_url_without_the_slot_is_used_as_it_is() {
    let settings = FakeSettings::new([("base_url", "https://help.acme.freshservice.com/")]);
    let mut transport = FakeTransport::answering([(200, r#"{"article": {"id": 1}}"#)]);
    call_with(
        "searchSolutions",
        &json!({ "id": 1 }),
        &mut transport,
        &settings,
    )
    .unwrap();
    assert_eq!(
        transport.sent[0].url,
        "https://help.acme.freshservice.com/api/v2/solutions/articles/1"
    );
}
