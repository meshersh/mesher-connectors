// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use serde_json::json;

use super::{answering, call, ok, refused, upstream_of};

#[test]
fn contacts_show_app_targets_too() {
    let contact = json!({ "id": "7", "name": "Ann", "notification_targets": {
        "apns": [{ "severity": "HIGH", "device_name": "Ann's iPhone", "apns_device": "x" }],
        "agcm": [{ "severity": "LOW", "agcm_id": "y" }]
    } });
    let mut transport = answering(&[json!({ "contacts": [contact] }), json!({})]);
    let answer = ok("listContacts", &json!({}), &mut transport);
    assert_eq!(answer["contacts"][0]["id"], 7);
    assert_eq!(
        answer["contacts"][0]["devices"],
        json!([
            { "platform": "ios", "name": "Ann's iPhone", "severity": "high" },
            { "platform": "android", "severity": "low" }
        ])
    );
    assert_eq!(answer["teams"], json!([]));
}

#[test]
fn save_contact_refuses_before_sending() {
    for (body, part) in [
        (json!({ "name": " " }), "name is empty"),
        (
            json!({ "emails": [{ "address": "a@b" }] }),
            "name is missing",
        ),
        (json!({ "name": "A" }), "at least one target"),
        (json!({ "name": "A", "emails": [] }), "at least one target"),
        (
            json!({ "name": "A", "emails": [{ "address": " " }] }),
            "emails[].address is empty",
        ),
        (
            json!({ "name": "A", "emails": [{ "address": "nobody" }] }),
            "\"nobody\" is not an email address",
        ),
        (
            json!({ "name": "A", "emails": [{ "address": "a@b", "severity": "urgent" }] }),
            "severity \"urgent\"",
        ),
        (
            json!({ "name": "A", "phones": [{ "number": "x", "countryCode": "1" }] }),
            "give the number's digits",
        ),
        (
            json!({ "name": "A", "phones": [{ "number": "1", "countryCode": "" }] }),
            "give the number's digits",
        ),
        (
            json!({ "name": "A", "phones": [{ "number": "1", "countryCode": "1a" }] }),
            "give the number's digits",
        ),
        (
            json!({ "name": "A", "phones": [{ "number": "1", "countryCode": "1", "provider": "twilio" }] }),
            "provider \"twilio\"",
        ),
        (
            json!({ "name": "A", "phones": [{ "number": "1", "countryCode": "1", "severity": "x" }] }),
            "severity \"x\"",
        ),
        (json!({ "contactId": 1 }), "nothing to change"),
    ] {
        refused("saveContact", &body, part);
    }
}

#[test]
fn save_contact_keeps_what_it_does_not_change() {
    let current = json!({ "contact": { "id": 1, "name": "Ann", "paused": true, "notification_targets": {
        "email": [{ "severity": "HIGH", "address": "ann@example.com" }],
        "apns": [{ "severity": "HIGH", "device_name": "phone" }]
    } } });
    let mut transport = answering(&[current, json!({ "contact": { "id": 1 } })]);
    ok(
        "saveContact",
        &json!({ "contactId": 1, "name": "Ann B", "emails": [{ "address": "ann@example.com", "severity": "low" }] }),
        &mut transport,
    );
    assert_eq!(
        transport.body(1),
        json!({ "name": "Ann B", "paused": true, "notification_targets": {
            "email": [{ "severity": "LOW", "address": "ann@example.com" }],
            "apns": [{ "severity": "HIGH", "device_name": "phone" }]
        } })
    );

    let mut transport = answering(&[json!({ "contact": {} }), json!({ "contact": {} })]);
    ok(
        "saveContact",
        &json!({ "contactId": 1, "phones": [{ "number": "1", "countryCode": "1", "provider": "bulksms" }] }),
        &mut transport,
    );
    assert_eq!(
        transport.body(1)["notification_targets"]["sms"][1]["provider"],
        "bulksms"
    );

    let mut transport = answering(&[json!({ "contact": {} })]);
    let message = upstream_of(call(
        "saveContact",
        &json!({ "name": "A", "emails": [{ "address": "a@b" }] }),
        &mut transport,
    ));
    assert_eq!(message, "Pingdom sent no id for the new contact");
}

#[test]
fn save_team_refuses_before_sending() {
    for (body, part) in [
        (json!({ "name": " " }), "name is empty"),
        (json!({ "memberIds": [1] }), "name is missing"),
        (
            json!({ "name": "A", "removeMemberIds": [1] }),
            "no members to remove",
        ),
        (json!({ "teamId": 1 }), "nothing to change"),
    ] {
        refused("saveTeam", &body, part);
    }
}

#[test]
fn save_team_merges_members() {
    let current =
        json!({ "team": { "id": 1, "name": "Ops", "members": [{ "id": 5 }, { "id": 6 }] } });
    let mut transport = answering(&[current, json!({ "team": { "id": 1 } })]);
    ok(
        "saveTeam",
        &json!({ "teamId": 1, "name": "SRE", "addMemberIds": [5, 7], "removeMemberIds": [6] }),
        &mut transport,
    );
    assert_eq!(
        transport.body(1),
        json!({ "name": "SRE", "member_ids": [5, 7] })
    );

    let mut transport = answering(&[json!({ "team": { "name": "Ops" } }), json!({ "team": {} })]);
    ok(
        "saveTeam",
        &json!({ "teamId": 1, "memberIds": [9] }),
        &mut transport,
    );
    assert_eq!(
        transport.body(1),
        json!({ "name": "Ops", "member_ids": [9] })
    );

    let mut transport = answering(&[json!({ "team": { "id": 5 } }), json!({ "team": {} })]);
    ok(
        "saveTeam",
        &json!({ "name": "New", "addMemberIds": [3] }),
        &mut transport,
    );
    assert_eq!(
        transport.body(0),
        json!({ "name": "New", "member_ids": [3] })
    );
    let mut transport = answering(&[json!({})]);
    let message = upstream_of(call("saveTeam", &json!({ "name": "New" }), &mut transport));
    assert_eq!(message, "Pingdom sent no id for the new team");
}

#[test]
fn delete_contacts_needs_something_to_delete() {
    refused("deleteContacts", &json!({}), "contactIds or teamIds");
    refused(
        "deleteContacts",
        &json!({ "teamIds": [] }),
        "contactIds or teamIds",
    );
}
