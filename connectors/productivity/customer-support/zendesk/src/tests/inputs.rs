// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! Input Zendesk would refuse is refused before anything is sent.

use mesher_connectors_kit::fake::{FakeSettings, FakeTransport};
use serde_json::{Value, json};

use super::{call_with, invalid_of, refused};

/// `(tool, body, what the refusal says)`.
const CASES: &[(&str, &str, &str)] = &[
    ("findTickets", r#"{"limit": 0}"#, "limit must be 1 to 100"),
    ("findTickets", r#"{"limit": 101}"#, "limit must be 1 to 100"),
    ("findTickets", r#"{"page": 0}"#, "page counts from 1"),
    (
        "findTickets",
        r#"{"page": 11, "limit": 100}"#,
        "first 1,000",
    ),
    (
        "findTickets",
        r#"{"page": 18446744073709551615}"#,
        "first 1,000",
    ),
    (
        "findTickets",
        r#"{"status": "done"}"#,
        "status \"done\" is not one of",
    ),
    ("findTickets", r#"{"priority": "p1"}"#, "priority \"p1\""),
    (
        "findTickets",
        r#"{"createdSince": "yesterday"}"#,
        "createdSince \"yesterday\"",
    ),
    (
        "findTickets",
        r#"{"updatedSince": "4fortnights"}"#,
        "updatedSince \"4fortnights\"",
    ),
    (
        "findTickets",
        r#"{"updatedSince": "1797552000"}"#,
        "updatedSince \"1797552000\"",
    ),
    (
        "findTickets",
        r#"{"sortBy": "subject"}"#,
        "sortBy \"subject\"",
    ),
    (
        "findTickets",
        r#"{"view": 360012, "status": "open"}"#,
        "view lists the view's own",
    ),
    (
        "findTickets",
        r#"{"view": 360012, "sortBy": "priority"}"#,
        "leave out the search",
    ),
    (
        "findTickets",
        r#"{"view": "x", "tags": ["a"]}"#,
        "leave out the search",
    ),
    (
        "getTicket",
        r#"{"ticketId": 1, "comments": 101}"#,
        "comments must be 0 to 100",
    ),
    ("getTicket", r#"{"ticketId": -1}"#, "expected u64"),
    (
        "createTicket",
        r#"{"subject": " ", "body": "b"}"#,
        "a subject and a body",
    ),
    (
        "createTicket",
        r#"{"subject": "s", "body": ""}"#,
        "a subject and a body",
    ),
    (
        "createTicket",
        r#"{"subject": "s", "body": "b", "requesterName": "Jo"}"#,
        "requesterName needs requesterEmail",
    ),
    (
        "createTicket",
        r#"{"subject": "s", "body": "b", "status": "closed"}"#,
        "status \"closed\"",
    ),
    (
        "createTicket",
        r#"{"subject": "s", "body": "b", "type": "bug"}"#,
        "type \"bug\"",
    ),
    (
        "createTicket",
        r#"{"subject": "s", "body": "b", "priority": "p1"}"#,
        "priority \"p1\"",
    ),
    (
        "createTicket",
        r#"{"subject": "s", "body": "b", "dueAt": "next week"}"#,
        "dueAt \"next week\"",
    ),
    (
        "createTicket",
        r#"{"subject": "s", "body": "b", "customFields": [{"id": 1}]}"#,
        "value",
    ),
    ("updateTicket", r#"{"ticketId": 1}"#, "nothing to change"),
    (
        "updateTicket",
        r#"{"ticketId": 1, "reply": "a", "note": "b"}"#,
        "a reply or a note, not both",
    ),
    (
        "updateTicket",
        r#"{"ticketId": 1, "tags": ["a"], "addTags": ["b"]}"#,
        "not both",
    ),
    (
        "updateTicket",
        r#"{"ticketId": 1, "tags": ["a"], "removeTags": ["b"]}"#,
        "not both",
    ),
    (
        "updateTicket",
        r#"{"ticketId": 1, "status": "gone"}"#,
        "status \"gone\"",
    ),
    (
        "updateTicket",
        r#"{"ticketId": 1, "priority": "p1"}"#,
        "priority \"p1\"",
    ),
    (
        "updateTicket",
        r#"{"ticketId": 1, "type": "bug"}"#,
        "type \"bug\"",
    ),
    (
        "updateTicket",
        r#"{"ticketId": 1, "dueAt": "soon"}"#,
        "dueAt \"soon\"",
    ),
    ("findUsers", r"{}", "give a query"),
    (
        "findUsers",
        r#"{"query": "a", "ids": [1]}"#,
        "one way to find users",
    ),
    (
        "findUsers",
        r#"{"role": "agent", "externalId": "x"}"#,
        "one way to find users",
    ),
    (
        "findUsers",
        r#"{"ids": [1], "externalId": "x"}"#,
        "one way to find users",
    ),
    ("findUsers", r#"{"ids": []}"#, "ids takes 1 to 100 ids"),
    ("findUsers", r#"{"role": "owner"}"#, "role \"owner\""),
    (
        "findUsers",
        r#"{"query": "a", "limit": 500}"#,
        "limit must be 1 to 100",
    ),
    ("saveUser", r"{}", "give userId"),
    ("saveUser", r#"{"name": "Jo"}"#, "give userId"),
    ("saveUser", r#"{"userId": 9}"#, "nothing to change"),
    (
        "saveUser",
        r#"{"email": "a@b.c", "role": "owner"}"#,
        "role \"owner\"",
    ),
    (
        "findOrganizations",
        r#"{"name": " a "}"#,
        "at least 2 characters",
    ),
    (
        "findOrganizations",
        r#"{"name": "acme", "ids": [1]}"#,
        "one of them",
    ),
    (
        "findOrganizations",
        r#"{"ids": [1], "externalId": "x"}"#,
        "one of them",
    ),
    (
        "findOrganizations",
        r#"{"ids": []}"#,
        "ids takes 1 to 100 ids",
    ),
    ("findOrganizations", r#"{"page": 0}"#, "page counts from 1"),
    ("searchArticles", r"{}", "give a query, categoryId"),
    (
        "searchArticles",
        r#"{"locale": "de"}"#,
        "give a query, categoryId",
    ),
    (
        "searchArticles",
        r#"{"query": "a", "page": 41}"#,
        "first 1,000 articles",
    ),
    (
        "searchArticles",
        r#"{"query": "a", "limit": 0}"#,
        "limit must be 1 to 100",
    ),
    ("getTalkStats", r#"{"phoneNumberIds": []}"#, "1 to 100 ids"),
    (
        "getTalkStats",
        r#"{"agents": true, "groupIds": []}"#,
        "1 to 100 ids",
    ),
    (
        "getTalkStats",
        r#"{"groupIds": [302]}"#,
        "give agents: true",
    ),
    (
        "findCalls",
        r#"{"since": "last week"}"#,
        "since \"last week\"",
    ),
    (
        "findCalls",
        r#"{"since": "2026-12-18", "direction": "sideways"}"#,
        "direction \"sideways\"",
    ),
    (
        "findCalls",
        r#"{"since": "2026-12-18", "completionStatus": "dropped"}"#,
        "completionStatus \"dropped\"",
    ),
    (
        "findCalls",
        r#"{"since": "2026-12-18", "limit": 0}"#,
        "limit must be 1 to 1000",
    ),
    (
        "findCalls",
        r#"{"since": "2026-12-18", "limit": 1001}"#,
        "limit must be 1 to 1000",
    ),
];

#[test]
fn refuses_what_zendesk_would_refuse_before_sending() {
    for (tool, body, part) in CASES {
        let body: Value = serde_json::from_str(body).unwrap();
        refused(tool, &body, part);
    }
}

#[test]
fn more_than_a_hundred_ids_are_refused() {
    let many: Vec<u64> = (1..=101).collect();
    refused("findUsers", &json!({ "ids": many }), "1 to 100 ids");
    refused("findOrganizations", &json!({ "ids": many }), "1 to 100 ids");
    refused(
        "getTalkStats",
        &json!({ "phoneNumberIds": many }),
        "1 to 100 ids",
    );
}

#[test]
fn the_subdomain_input_is_needed_and_checked() {
    for (subdomain, part) in [
        (None, "the subdomain input is not set"),
        (Some("-acme"), "is not a Zendesk subdomain"),
        (Some("acme-"), "is not a Zendesk subdomain"),
        (Some("ac_me"), "is not a Zendesk subdomain"),
        (Some("https://"), "is not a Zendesk subdomain"),
        (Some(&*"a".repeat(64)), "is not a Zendesk subdomain"),
    ] {
        let settings = FakeSettings::new(subdomain.map(|value| ("subdomain", value)));
        let mut transport = FakeTransport::default();
        let message = invalid_of(call_with(
            "getTalkStats",
            &json!({}),
            &mut transport,
            &settings,
        ));
        assert!(message.contains(part), "{subdomain:?}: {message}");
    }
}
