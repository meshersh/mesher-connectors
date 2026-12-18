// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! `manageLabels` and `getProfile`.

use mesher_connectors_kit::fake::FakeTransport;
use mesher_sdk::http::Method;
use serde_json::json;

use super::{B, answer, call, invalid_input};

const LABEL: &str = r##"{"id":"Label_3","name":"Clients/Acme","type":"user","messageListVisibility":"show","labelListVisibility":"labelShow","color":{"textColor":"#ffffff","backgroundColor":"#16a766"}}"##;

#[test]
fn list_create_update_and_delete() {
    let list = r#"{"labels":[{"id":"INBOX","name":"INBOX","type":"system"},{"id":"Label_3","name":"Clients/Acme","type":"user"}]}"#;
    let mut transport =
        FakeTransport::answering([(200, list), (200, LABEL), (200, LABEL), (204, "")]);
    let listed = answer("manageLabels", &json!({ "action": "list" }), &mut transport);
    assert_eq!(transport.sent[0].url, format!("{B}labels"));
    assert_eq!(
        listed,
        json!({ "labels": [{ "id": "INBOX", "name": "INBOX", "type": "system" }, { "id": "Label_3", "name": "Clients/Acme", "type": "user" }] })
    );

    let created = answer(
        "manageLabels",
        &json!({ "action": "create", "name": " Clients/Acme ", "color": { "textColor": "#ffffff", "backgroundColor": "#16a766" } }),
        &mut transport,
    );
    assert_eq!(transport.sent[1].method, Method::Post);
    assert_eq!(
        transport.body(1),
        json!({ "name": "Clients/Acme", "messageListVisibility": "show", "labelListVisibility": "labelShow", "color": { "textColor": "#ffffff", "backgroundColor": "#16a766" } })
    );
    assert_eq!(created["label"]["color"]["backgroundColor"], "#16a766");

    answer(
        "manageLabels",
        &json!({ "action": "update", "labelId": "Label_3", "labelListVisibility": "labelShowIfUnread", "messageListVisibility": "hide" }),
        &mut transport,
    );
    assert_eq!(transport.sent[2].method, Method::Patch);
    assert_eq!(transport.sent[2].url, format!("{B}labels/Label_3"));
    assert_eq!(
        transport.body(2),
        json!({ "messageListVisibility": "hide", "labelListVisibility": "labelShowIfUnread" })
    );

    let deleted = answer(
        "manageLabels",
        &json!({ "action": "delete", "labelId": "Label_3" }),
        &mut transport,
    );
    assert_eq!(transport.sent[3].method, Method::Delete);
    assert_eq!(deleted, json!({ "deleted": "Label_3" }));
}

#[test]
fn create_keeps_visibilities_it_is_given() {
    let mut transport = FakeTransport::answering([(200, LABEL)]);
    answer(
        "manageLabels",
        &json!({ "action": "create", "name": "x", "messageListVisibility": "hide", "labelListVisibility": "labelHide" }),
        &mut transport,
    );
    assert_eq!(
        transport.body(0),
        json!({ "name": "x", "messageListVisibility": "hide", "labelListVisibility": "labelHide" })
    );
}

#[test]
fn updates_rename_or_recolour() {
    let mut transport = FakeTransport::answering([(200, LABEL), (200, LABEL)]);
    answer(
        "manageLabels",
        &json!({ "action": "update", "labelId": "L", "name": "New" }),
        &mut transport,
    );
    answer(
        "manageLabels",
        &json!({ "action": "update", "labelId": "L", "color": { "textColor": "#000000", "backgroundColor": "#ffffff" } }),
        &mut transport,
    );
    assert_eq!(transport.body(0), json!({ "name": "New" }));
    assert_eq!(
        transport.body(1),
        json!({ "color": { "textColor": "#000000", "backgroundColor": "#ffffff" } })
    );
}

#[test]
fn labels_refuse_bad_input_before_sending() {
    for (body, expected) in [
        (json!({ "action": "create" }), "create needs a name"),
        (
            json!({ "action": "create", "name": " " }),
            "name must be one line of text",
        ),
        (
            json!({ "action": "create", "name": "a\nb" }),
            "name must be one line of text",
        ),
        (
            json!({ "action": "update", "name": "x" }),
            "give the labelId (from list) to update or delete",
        ),
        (
            json!({ "action": "delete", "labelId": " " }),
            "labelId must not be empty",
        ),
        (
            json!({ "action": "update", "labelId": "L" }),
            "update needs a name, messageListVisibility, labelListVisibility or color",
        ),
    ] {
        let message = invalid_input(call("manageLabels", &body, &mut FakeTransport::default()));
        assert_eq!(message, expected, "{body}");
    }
}

#[test]
fn profile_says_whose_mailbox_it_is() {
    let mut transport = FakeTransport::answering([(
        200,
        r#"{"emailAddress":"you@example.com","messagesTotal":48213,"threadsTotal":30122,"historyId":"5821943"}"#,
    )]);
    let profile = answer("getProfile", &json!({}), &mut transport);
    assert_eq!(transport.sent[0].url, format!("{B}profile"));
    assert_eq!(
        profile,
        json!({ "emailAddress": "you@example.com", "messagesTotal": 48213, "threadsTotal": 30122, "historyId": "5821943" })
    );
}
