// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! Inputs every tool refuses before anything is sent.

use mesher_connectors_kit::fake::{FakeSettings, FakeTransport};
use serde_json::{Value, json};

use crate::tests::{call, call_with, error_of, invalid_of, refused};

/// `(tool, body, part of the refusal)`.
const CASES: &[(&str, &str, &str)] = &[
    (
        "findTickets",
        r#"{"status": "open", "requester": 1}"#,
        "cannot also filter",
    ),
    (
        "findTickets",
        r#"{"status": "bogus"}"#,
        "status \"bogus\" is not one of open, pending, resolved, closed, or a custom status's number",
    ),
    ("findTickets", r#"{"status": 1}"#, "status 1 is not one of"),
    (
        "findTickets",
        r#"{"priority": 9}"#,
        "priority 9 is not one of low, medium, high, urgent",
    ),
    (
        "findTickets",
        r#"{"priority": "6"}"#,
        "priority \"6\" is not one of",
    ),
    (
        "findTickets",
        r#"{"status": "open", "limit": 5}"#,
        "limit applies to lists only: filtered tickets come 30 a page",
    ),
    (
        "findTickets",
        r#"{"status": "open", "page": 11}"#,
        "page must be 1 to 10",
    ),
    (
        "findTickets",
        r#"{"status": "open", "page": 0}"#,
        "page must be 1 to 10",
    ),
    (
        "findTickets",
        r#"{"createdSince": "last week"}"#,
        "createdSince \"last week\" is not a date",
    ),
    (
        "findTickets",
        r#"{"dueBefore": "2026-13-01"}"#,
        "dueBefore \"2026-13-01\" is not a date",
    ),
    (
        "findTickets",
        r#"{"view": "mine"}"#,
        "view \"mine\" is not one of new_and_my_open, watching, spam, deleted",
    ),
    (
        "findTickets",
        r#"{"sortBy": "priority"}"#,
        "sortBy \"priority\" is not one of createdAt",
    ),
    ("findTickets", r#"{"limit": 101}"#, "limit must be 1 to 100"),
    ("findTickets", r#"{"limit": 0}"#, "limit must be 1 to 100"),
    ("findTickets", r#"{"page": 0}"#, "page counts from 1"),
    (
        "findTickets",
        r#"{"updatedSince": "soon"}"#,
        "updatedSince \"soon\" is not a date",
    ),
    ("getTicket", r#"{"id": "4812"}"#, "invalid type"),
    (
        "createTicket",
        r#"{"subject": " ", "description": "x", "email": "a@b.co"}"#,
        "needs a subject and a description",
    ),
    (
        "createTicket",
        r#"{"subject": "x", "description": "", "email": "a@b.co"}"#,
        "needs a subject and a description",
    ),
    (
        "createTicket",
        r#"{"subject": "x", "description": "y"}"#,
        "name the requester",
    ),
    (
        "createTicket",
        r#"{"subject": "x", "description": "y", "phone": "+1 555"}"#,
        "needs a name too",
    ),
    (
        "createTicket",
        r#"{"subject": "x", "description": "y", "email": "a@b.co", "status": "new"}"#,
        "status \"new\" is not one of",
    ),
    (
        "createTicket",
        r#"{"subject": "x", "description": "y", "email": "a@b.co", "priority": "normal"}"#,
        "priority \"normal\" is not one of",
    ),
    (
        "createTicket",
        r#"{"subject": "x", "description": "y", "email": "a@b.co", "source": "twitter"}"#,
        "source \"twitter\" is not one of email, portal, phone, chat, feedback_widget",
    ),
    (
        "updateTicket",
        r#"{"id": 1, "tags": ["a"], "addTags": ["b"]}"#,
        "not both",
    ),
    (
        "updateTicket",
        r#"{"id": 1, "tags": ["a"], "removeTags": ["b"]}"#,
        "not both",
    ),
    (
        "updateTicket",
        r#"{"id": 1, "replyCc": ["a@b.co"]}"#,
        "replyCc and replyBcc go with a reply",
    ),
    (
        "updateTicket",
        r#"{"id": 1, "replyBcc": ["a@b.co"]}"#,
        "replyCc and replyBcc go with a reply",
    ),
    (
        "updateTicket",
        r#"{"id": 1, "notePublic": true}"#,
        "notePublic and notifyEmails go with a note",
    ),
    (
        "updateTicket",
        r#"{"id": 1, "notifyEmails": ["a@b.co"]}"#,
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
    ("updateTicket", r#"{"id": 1}"#, "nothing to change"),
    (
        "updateTicket",
        r#"{"id": 1, "status": "solved"}"#,
        "status \"solved\" is not one of",
    ),
    (
        "updateTicket",
        r#"{"id": 1, "priority": 0}"#,
        "priority 0 is not one of",
    ),
    (
        "findContacts",
        r#"{"id": 1, "email": "a@b.co"}"#,
        "give one way to find",
    ),
    (
        "findContacts",
        r#"{"name": "Maya", "query": "active:true"}"#,
        "give one way to find",
    ),
    (
        "findContacts",
        r#"{"id": 1, "limit": 2}"#,
        "an id finds one contact",
    ),
    (
        "findContacts",
        r#"{"id": 1, "page": 2}"#,
        "an id finds one contact",
    ),
    (
        "findContacts",
        r#"{"name": "Maya", "page": 2}"#,
        "a name lookup has no pages",
    ),
    (
        "findContacts",
        r#"{"name": "Maya", "limit": 11}"#,
        "limit must be 1 to 10",
    ),
    (
        "findContacts",
        r#"{"query": "active:true", "limit": 5}"#,
        "filtered contacts come 30 a page",
    ),
    (
        "findContacts",
        r#"{"state": "active"}"#,
        "state \"active\" is not one of verified",
    ),
    (
        "findContacts",
        r#"{"updatedSince": "Monday"}"#,
        "updatedSince \"Monday\" is not a date",
    ),
    (
        "findContacts",
        r#"{"limit": 500}"#,
        "limit must be 1 to 100",
    ),
    ("saveContact", r#"{"id": 1}"#, "nothing to save"),
    (
        "saveContact",
        r#"{"name": "Jordan Lee"}"#,
        "a new contact needs a name and an email",
    ),
    (
        "findCompanies",
        r#"{"id": 1, "name": "Acme"}"#,
        "give one way to find",
    ),
    (
        "findCompanies",
        r#"{"domain": "acme.com", "updatedSince": "today"}"#,
        "give one way to find",
    ),
    (
        "findCompanies",
        r#"{"id": 1, "limit": 2}"#,
        "an id finds one company",
    ),
    (
        "findCompanies",
        r#"{"name": "Acme", "page": 2}"#,
        "a name lookup has no pages",
    ),
    (
        "findCompanies",
        r#"{"domain": "acme.com", "page": 12}"#,
        "page must be 1 to 10",
    ),
    (
        "findCompanies",
        r#"{"updatedSince": "someday"}"#,
        "updatedSince \"someday\" is not a date",
    ),
    ("findCompanies", r#"{"page": 0}"#, "page counts from 1"),
    ("searchSolutions", r"{}", "give a term"),
    ("searchSolutions", r#"{"term": "  "}"#, "give a term"),
    (
        "searchSolutions",
        r#"{"term": "refund", "id": 1}"#,
        "not both",
    ),
    (
        "searchSolutions",
        r#"{"id": 1, "limit": 2}"#,
        "limit goes with a term",
    ),
    (
        "searchSolutions",
        r#"{"term": "refund", "limit": 31}"#,
        "limit must be 1 to 30",
    ),
];

#[test]
fn every_tool_refuses_what_freshdesk_would_refuse_before_sending() {
    for (tool, body, part) in CASES {
        let body: Value = serde_json::from_str(body).unwrap();
        refused(tool, &body, part);
    }
}

#[test]
fn a_filter_longer_than_freshdesk_takes_is_refused() {
    refused(
        "findTickets",
        &json!({ "query": "x".repeat(509) }),
        "the tickets filter is 511 characters long, and Freshdesk takes 510 at most",
    );
}

#[test]
fn the_subdomain_input_is_checked_and_trimmed_to_a_label() {
    let refusal = r#"{"code": "invalid_credentials", "message": "You have to be logged in to perform this action."}"#;
    for (value, base) in [
        ("acme", "https://acme.freshdesk.com"),
        ("Acme.Freshdesk.com", "https://acme.freshdesk.com"),
        (
            "https://acme.freshdesk.com/a/tickets/4812",
            "https://acme.freshdesk.com",
        ),
        ("http://acme-eu", "https://acme-eu.freshdesk.com"),
    ] {
        let mut transport = FakeTransport::answering([(401, refusal)]);
        let settings = FakeSettings::new([("subdomain", value)]);
        error_of(call_with(
            "getAccount",
            &json!({}),
            &mut transport,
            &settings,
        ));
        assert_eq!(
            transport.sent[0].url,
            format!("{base}/api/v2/agents/me"),
            "{value}"
        );
    }
    let long = "a".repeat(64);
    for value in ["acme corp", "-acme", "acme-", "", "help.acme.com", &long] {
        let mut transport = FakeTransport::default();
        let settings = FakeSettings::new([("subdomain", value)]);
        let message = invalid_of(call_with(
            "getAccount",
            &json!({}),
            &mut transport,
            &settings,
        ));
        let expected = if value.is_empty() {
            "the subdomain input is not set"
        } else {
            "is not a Freshdesk subdomain"
        };
        assert!(message.contains(expected), "{value:?}: {message}");
    }
    let mut transport = FakeTransport::answering([(401, refusal)]);
    let settings = FakeSettings::new([("base_url", "https://acme.freshdesk.com/")]);
    error_of(call_with(
        "getAccount",
        &json!({}),
        &mut transport,
        &settings,
    ));
    assert_eq!(
        transport.sent[0].url,
        "https://acme.freshdesk.com/api/v2/agents/me"
    );
}

#[test]
fn a_new_contact_without_a_name_is_refused_after_the_email_lookup() {
    let mut transport = FakeTransport::answering([(200, "[]")]);
    let message = invalid_of(call(
        "saveContact",
        &json!({ "email": "new@harborfresh.co", "jobTitle": "Buyer" }),
        &mut transport,
    ));
    assert!(message.contains("a new contact needs a name"), "{message}");
    assert_eq!(transport.sent.len(), 1);
}
