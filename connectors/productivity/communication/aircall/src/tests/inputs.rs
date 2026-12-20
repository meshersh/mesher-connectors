// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! Inputs refused before anything is sent.

use super::*;

/// `(tool, body, what the refusal says)`.
const CASES: &[(&str, &str, &str)] = &[
    ("findCalls", r#"{"limit": 0}"#, "limit must be 1 to 50"),
    ("findCalls", r#"{"limit": 51}"#, "limit must be 1 to 50"),
    ("findCalls", r#"{"page": 0}"#, "page counts from 1"),
    (
        "findCalls",
        r#"{"page": 201, "limit": 50}"#,
        "goes past the first 10000 calls",
    ),
    (
        "findCalls",
        r#"{"from": "soon"}"#,
        r#"from "soon" is not a time"#,
    ),
    (
        "findCalls",
        r#"{"to": "2026-13-01"}"#,
        r#"to "2026-13-01" is not a time"#,
    ),
    (
        "findCalls",
        r#"{"from": "2026-12-10", "to": "2026-12-01"}"#,
        "from is after to",
    ),
    ("findCalls", r#"{"tags": []}"#, "tags is empty"),
    ("findCalls", r#"{"phoneNumber": "555-0100"}"#, "E.164"),
    ("findCalls", r#"{"phoneNumber": "+0123456789"}"#, "E.164"),
    ("findCalls", r#"{"phoneNumber": "+1415555abcd"}"#, "E.164"),
    (
        "findCalls",
        r#"{"user": "maya"}"#,
        "neither an id nor an email",
    ),
    ("findCalls", r#"{"direction": "sideways"}"#, "sideways"),
    ("findCalls", r#"{"order": "random"}"#, "random"),
    ("getCall", r#"{"id": "abc"}"#, r#"id "abc" is not an id"#),
    ("getCall", r#"{"id": 1, "include": ["mood"]}"#, "mood"),
    ("getCall", r"{}", "id"),
    (
        "annotateCall",
        r#"{"id": "x", "comment": "a"}"#,
        "is not an id",
    ),
    (
        "annotateCall",
        r#"{"id": 1, "comment": "  "}"#,
        "comment is blank",
    ),
    ("annotateCall", r#"{"id": 1, "tags": []}"#, "tags is empty"),
    (
        "annotateCall",
        r#"{"id": 1}"#,
        "give a comment, tags or both",
    ),
    ("startCall", r#"{"user": 1, "to": "12345"}"#, "E.164"),
    (
        "startCall",
        r#"{"user": "bob", "to": "+14155550142"}"#,
        "neither an id nor an email",
    ),
    ("startCall", r#"{"user": 1}"#, "to"),
    ("findContacts", r#"{"limit": 0}"#, "limit must be 1 to 50"),
    (
        "findContacts",
        r#"{"page": 2, "limit": 5001}"#,
        "limit must be 1 to 50",
    ),
    (
        "findContacts",
        r#"{"page": 1000, "limit": 11}"#,
        "first 10000 contacts",
    ),
    ("findContacts", r#"{"id": "x"}"#, "is not an id"),
    (
        "findContacts",
        r#"{"id": 1, "email": "a@b.co"}"#,
        "id reads one contact",
    ),
    ("findContacts", r#"{"email": " "}"#, "email is blank"),
    (
        "findContacts",
        r#"{"phoneNumber": ""}"#,
        "phoneNumber is blank",
    ),
    (
        "findContacts",
        r#"{"createdSince": "lately"}"#,
        "createdSince",
    ),
    (
        "findContacts",
        r#"{"sort": "alphabetical"}"#,
        "alphabetical",
    ),
    (
        "saveContact",
        r#"{"firstName": " ", "phoneNumbers": ["+1"]}"#,
        "firstName is blank",
    ),
    (
        "saveContact",
        r#"{"information": "", "id": 1}"#,
        "information is blank",
    ),
    (
        "saveContact",
        r#"{"phoneNumbers": [{"value": " "}]}"#,
        "phoneNumbers has a blank",
    ),
    (
        "saveContact",
        r#"{"id": 1, "emails": [{"value": "a@b.co", "label": " "}]}"#,
        "emails has a blank",
    ),
    (
        "saveContact",
        r#"{"id": 1, "emails": [{"value": "a@b.co", "kind": "x"}]}"#,
        "did not match",
    ),
    (
        "saveContact",
        r#"{"lastName": "Lee"}"#,
        "give the contact's id",
    ),
    (
        "saveContact",
        r#"{"phoneNumbers": ["+1"], "removeEmails": ["a@b.co"]}"#,
        "need the contact's id",
    ),
    (
        "saveContact",
        r#"{"phoneNumbers": ["+1"], "removePhoneNumbers": ["+2"]}"#,
        "need the contact's id",
    ),
    ("saveContact", r#"{"id": 1}"#, "nothing to change"),
    (
        "saveContact",
        r#"{"id": "x", "firstName": "a"}"#,
        "is not an id",
    ),
    ("getAccount", r#"{"include": ["calls"]}"#, "calls"),
];

#[test]
fn inputs_aircall_would_refuse_are_refused_before_sending() {
    for (tool, body, part) in CASES {
        refused(tool, &serde_json::from_str(body).unwrap(), part);
    }
}

#[test]
fn long_names_and_too_many_details_are_refused() {
    let long = "x".repeat(256);
    refused(
        "saveContact",
        &json!({ "companyName": long, "phoneNumbers": ["+1"] }),
        "companyName is longer than 255 characters",
    );
    let many: Vec<String> = (0..21).map(|n| format!("+1415555{n:04}")).collect();
    refused(
        "saveContact",
        &json!({ "phoneNumbers": many }),
        "at most 20 phone numbers",
    );
    refused(
        "saveContact",
        &json!({ "id": 1, "emails": many }),
        "at most 20 phone numbers and 20 emails",
    );
    let mut transport = FakeTransport::answering([(401, r#"{"message":"Unauthorized"}"#)]);
    let text = error_of(call(
        "saveContact",
        &json!({ "information": "x".repeat(5000), "id": 1 }),
        &mut transport,
    ));
    assert!(text.starts_with("Aircall answered 401"), "{text}");
}
