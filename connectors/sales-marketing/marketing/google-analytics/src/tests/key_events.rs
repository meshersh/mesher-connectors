// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use super::*;

const KEY_EVENTS: &str = "https://analyticsadmin.googleapis.com/v1beta/properties/1/keyEvents";

fn listed() -> String {
    json!({ "keyEvents": [
        { "name": "properties/1/keyEvents/11", "eventName": "purchase", "countingMethod": "ONCE_PER_EVENT" },
        { "name": "properties/1/keyEvents/12", "eventName": "sign_up", "countingMethod": "ONCE_PER_EVENT" }
    ] })
    .to_string()
}

#[test]
fn adding_key_events_needs_no_list() {
    let created = json!({ "name": "properties/1/keyEvents/13", "eventName": "generate_lead", "countingMethod": "ONCE_PER_SESSION",
                          "defaultValue": { "numericValue": 20, "currencyCode": "EUR" }, "custom": true, "deletable": true })
    .to_string();
    let plain = json!({ "name": "properties/1/keyEvents/14", "eventName": "file_download", "countingMethod": "ONCE_PER_EVENT" }).to_string();
    let mut transport = FakeTransport::answering([(200, created.as_str()), (200, plain.as_str())]);
    let body = json!({ "property": "1", "add": [
        { "eventName": "generate_lead", "countingMethod": "ONCE_PER_SESSION", "defaultValue": 20, "currencyCode": "EUR" },
        { "eventName": "file_download" }
    ] });
    let answer = structured_of(&call("manageKeyEvents", &body, &mut transport).unwrap());
    assert_eq!(transport.sent[0].url, KEY_EVENTS);
    assert_eq!(
        transport.body(0),
        json!({ "countingMethod": "ONCE_PER_SESSION", "defaultValue": { "numericValue": 20.0, "currencyCode": "EUR" }, "eventName": "generate_lead" })
    );
    assert_eq!(
        transport.body(1),
        json!({ "eventName": "file_download", "countingMethod": "ONCE_PER_EVENT" })
    );
    assert_eq!(answer["failed"], 0);
    assert_eq!(
        answer["results"][0],
        json!({ "action": "add", "eventName": "generate_lead", "keyEvent": { "eventName": "generate_lead", "countingMethod": "ONCE_PER_SESSION",
                "defaultValue": 20, "currencyCode": "EUR", "custom": true, "deletable": true } })
    );
}

#[test]
fn updates_and_removals_find_the_key_event_by_name() {
    let listed = listed();
    let updated = json!({ "name": "properties/1/keyEvents/11", "eventName": "purchase", "countingMethod": "ONCE_PER_SESSION" }).to_string();
    let refused = refusal(400, "This key event cannot be deleted.");
    let mut transport = FakeTransport::answering([
        (200, listed.as_str()),
        (200, updated.as_str()),
        (200, "{}"),
        (400, refused.as_str()),
    ]);
    let body = json!({ "property": "1",
        "update": [{ "eventName": "purchase", "countingMethod": "ONCE_PER_SESSION", "defaultValue": 1.5, "currencyCode": "USD" },
                   { "eventName": "nope", "countingMethod": "ONCE_PER_EVENT" }],
        "remove": ["sign_up", "purchase", "newsletter"] });
    let answer = structured_of(&call("manageKeyEvents", &body, &mut transport).unwrap());
    assert_eq!(transport.sent[0].url, format!("{KEY_EVENTS}?pageSize=200"));
    assert_eq!(transport.sent[1].method, Method::Patch);
    assert_eq!(
        transport.sent[1].url,
        format!("{ADMIN}/properties/1/keyEvents/11?updateMask=counting_method%2Cdefault_value")
    );
    assert_eq!(transport.sent[2].method, Method::Delete);
    assert_eq!(
        transport.sent[2].url,
        format!("{ADMIN}/properties/1/keyEvents/12")
    );
    assert_eq!(
        transport.sent[3].url,
        format!("{ADMIN}/properties/1/keyEvents/11")
    );
    assert_eq!(
        answer,
        json!({ "propertyId": "1", "failed": 3, "results": [
            { "action": "update", "eventName": "purchase", "keyEvent": { "eventName": "purchase", "countingMethod": "ONCE_PER_SESSION" } },
            { "action": "update", "eventName": "nope", "error": "nope is not a key event" },
            { "action": "remove", "eventName": "sign_up" },
            { "action": "remove", "eventName": "purchase", "error": "Google Analytics answered 400: This key event cannot be deleted." },
            { "action": "remove", "eventName": "newsletter", "error": "newsletter is not a key event" }
        ] })
    );
}

#[test]
fn key_event_changes_the_api_would_refuse_are_refused_first() {
    for (body, message) in [
        (
            json!({ "property": "1" }),
            "nothing to change: give add, update or remove",
        ),
        (
            json!({ "property": "1", "add": [{ "eventName": " " }] }),
            "eventName must not be empty",
        ),
        (
            json!({ "property": "1", "add": [{ "eventName": "a", "defaultValue": 3 }] }),
            "a: give defaultValue (a number) and currencyCode together",
        ),
        (
            json!({ "property": "1", "update": [{ "eventName": "a", "currencyCode": "EUR" }] }),
            "a: give defaultValue (a number) and currencyCode together",
        ),
        (
            json!({ "property": "1", "update": [{ "eventName": "a" }] }),
            "a: an update needs countingMethod or defaultValue",
        ),
    ] {
        assert_eq!(
            invalid_of(call(
                "manageKeyEvents",
                &body,
                &mut FakeTransport::default()
            )),
            message
        );
    }
}

#[test]
fn a_lost_connection_stops_the_changes() {
    let mut transport = FakeTransport::new([Err(HttpError::Transport("reset".into()))]);
    let body = json!({ "property": "1", "add": [{ "eventName": "a" }] });
    assert!(call("manageKeyEvents", &body, &mut transport).is_err());
}
