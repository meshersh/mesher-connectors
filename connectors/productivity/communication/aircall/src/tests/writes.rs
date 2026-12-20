// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! Writes: what was already done when a later step is refused, and the
//! update paths of `saveContact`.

use super::*;

#[test]
fn annotate_call_says_what_was_done_before_a_refusal() {
    let full =
        r#"{"error": "Bad Request", "troubleshoot": "Maximum of 5 notes can be added to a Call."}"#;
    let mut transport = FakeTransport::answering([(400, full)]);
    let text = error_of(call(
        "annotateCall",
        &json!({ "id": 812, "comment": "Called back" }),
        &mut transport,
    ));
    assert_eq!(
        text,
        "Aircall answered 400: Bad Request: Maximum of 5 notes can be added to a Call"
    );
    let mut transport = FakeTransport::answering([(201, ""), (404, r#"{"error": "Not Found"}"#)]);
    let text = error_of(call(
        "annotateCall",
        &json!({ "id": 812, "comment": "Called back", "tags": [678] }),
        &mut transport,
    ));
    assert_eq!(
        text,
        "Aircall answered 404: Not Found. Check the id. Already done, do not repeat it: the \
         comment was added"
    );
    let mut transport = FakeTransport::answering([(201, ""), (500, "")]);
    let text = error_of(call(
        "annotateCall",
        &json!({ "id": 812, "tags": [678] }),
        &mut transport,
    ));
    assert_eq!(
        text,
        "reading the call back was refused: Aircall answered 500. Already done, do not repeat \
         it: the tags were added"
    );
}

#[test]
fn start_call_quotes_an_unavailable_agent() {
    let busy = r#"{"error": "Method Not Allowed", "troubleshoot": "User not available."}"#;
    let mut transport = FakeTransport::answering([(405, busy)]);
    let text = error_of(call(
        "startCall",
        &json!({ "user": 456, "to": "+14155550142", "numberId": 1234 }),
        &mut transport,
    ));
    assert_eq!(
        text,
        "Aircall answered 405: Method Not Allowed: User not available"
    );
}

/// The contact the update tests start from.
fn gary() -> Value {
    json!({
        "id": 710, "first_name": "Gary", "last_name": "Jennings",
        "phone_numbers": [{ "id": 3367, "label": "Work", "value": "19001112222" }],
        "emails": [],
    })
}

#[test]
fn save_contact_finds_a_contact_by_its_first_number_and_skips_what_it_has() {
    let found = json!({ "contacts": [gary()] }).to_string();
    let mut transport = FakeTransport::answering([(200, found.as_str())]);
    let got = ok(
        "saveContact",
        &json!({ "phoneNumbers": ["+1 900-111-2222"] }),
        &mut transport,
    );
    assert_eq!(got["created"], false);
    assert_eq!(got["contact"]["id"], 710);
    assert_eq!(transport.sent.len(), 1, "nothing to write");
    let read = json!({ "contact": gary() }).to_string();
    let mut transport = FakeTransport::answering([
        (200, found.as_str()),
        (201, r#"{"email_detail": {}}"#),
        (200, read.as_str()),
    ]);
    let got = ok(
        "saveContact",
        &json!({ "phoneNumbers": ["+19001112222"], "emails": ["gary@acme.com", "GARY@acme.com"] }),
        &mut transport,
    );
    assert_eq!(got["created"], false);
    assert_eq!(
        line_of(&transport, 1),
        "POST /v1/contacts/710/email_details"
    );
    assert_eq!(
        transport.body(1),
        json!({ "label": "Work", "value": "gary@acme.com" })
    );
}

#[test]
fn save_contact_refuses_to_remove_what_the_contact_lacks() {
    let read = json!({ "contact": gary() }).to_string();
    let mut transport = FakeTransport::answering([(200, read.as_str())]);
    let text = error_of(call(
        "saveContact",
        &json!({ "id": 710, "removePhoneNumbers": ["+1 555 0100"] }),
        &mut transport,
    ));
    assert_eq!(
        text,
        r#"contact 710 has no "+1 555 0100" to remove; it has: 19001112222"#
    );
    let mut transport = FakeTransport::answering([(200, read.as_str())]);
    let text = error_of(call(
        "saveContact",
        &json!({ "id": 710, "removeEmails": ["gary@acme.com"] }),
        &mut transport,
    ));
    assert!(text.ends_with("to remove; it has: none"), "{text}");
    assert_eq!(transport.sent.len(), 1, "nothing was written");
}

#[test]
fn save_contact_says_what_was_done_before_a_refusal() {
    let read = json!({ "contact": gary() }).to_string();
    let refused = r#"{"error": "Bad Request", "troubleshoot": "Value is invalid"}"#;
    let mut transport = FakeTransport::answering([(200, read.as_str()), (400, refused)]);
    let text = error_of(call(
        "saveContact",
        &json!({ "id": 710, "lastName": "Jennings-Wu" }),
        &mut transport,
    ));
    assert_eq!(text, "Aircall answered 400: Bad Request: Value is invalid");
    let mut transport =
        FakeTransport::answering([(200, read.as_str()), (200, read.as_str()), (400, refused)]);
    let text = error_of(call(
        "saveContact",
        &json!({ "id": 710, "lastName": "Jennings-Wu", "phoneNumbers": ["+1 900 222 3333"], "removePhoneNumbers": ["+19001112222"] }),
        &mut transport,
    ));
    assert_eq!(
        text,
        "Aircall answered 400: Bad Request: Value is invalid. Already done, do not repeat it: \
         updated the fields"
    );
    let mut transport = FakeTransport::answering([(200, read.as_str()), (204, ""), (500, "")]);
    let text = error_of(call(
        "saveContact",
        &json!({ "id": 710, "removePhoneNumbers": ["+19001112222"] }),
        &mut transport,
    ));
    assert_eq!(
        text,
        "reading the contact back was refused: Aircall answered 500. Already done, do not \
         repeat it: removed a detail"
    );
    assert_eq!(
        line_of(&transport, 1),
        "DELETE /v1/contacts/710/phone_details/3367"
    );
}

#[test]
fn annotate_call_with_a_comment_alone_and_refused_tags_alone() {
    let read =
        r#"{"call": {"id": 812, "comments": [{"id": 1, "content": "Called back"}], "tags": []}}"#;
    let mut transport = FakeTransport::answering([(201, ""), (200, read)]);
    let got = ok(
        "annotateCall",
        &json!({ "id": 812, "comment": " Called back " }),
        &mut transport,
    );
    assert_eq!(got["commented"], true);
    assert_eq!(got["tagsAdded"], json!([]));
    assert_eq!(transport.body(0), json!({ "content": "Called back" }));
    let mut transport = FakeTransport::answering([(404, r#"{"error": "Not Found"}"#)]);
    let text = error_of(call(
        "annotateCall",
        &json!({ "id": 812, "tags": [999] }),
        &mut transport,
    ));
    assert_eq!(text, "Aircall answered 404: Not Found. Check the id");
}

#[test]
fn save_contact_creates_one_without_emails() {
    let none = r#"{"contacts": []}"#;
    let made = json!({ "contact": { "id": 720, "first_name": "Ana" } }).to_string();
    let mut transport = FakeTransport::answering([(200, none), (201, made.as_str())]);
    let got = ok(
        "saveContact",
        &json!({ "firstName": "Ana", "phoneNumbers": ["011 5511 98765 4321"] }),
        &mut transport,
    );
    assert_eq!(got["created"], true);
    assert_eq!(
        line_of(&transport, 0),
        "GET /v1/contacts/search?phone_number=011%205511%2098765%204321"
    );
    assert_eq!(
        transport.body(1),
        json!({ "first_name": "Ana", "phone_numbers": [{ "label": "Work", "value": "011 5511 98765 4321" }] })
    );
}
