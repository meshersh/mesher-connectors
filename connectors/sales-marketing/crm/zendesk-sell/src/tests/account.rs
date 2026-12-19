// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use serde_json::{Value, json};

use super::{
    API, UNAUTHORIZED, UNAUTHORIZED_TEXT, answering, call, error_of, list_of, ok, one_of, urls,
};
use mesher_connectors_kit::fake::FakeTransport;

pub(crate) fn me() -> Value {
    json!({ "id": 501, "name": "Jo Park", "email": "jo@acme.example", "role": "admin", "status": "active",
            "invited": true, "confirmed": true, "timezone": "UTC+01:00" })
}

fn ana() -> Value {
    json!({ "id": 502, "name": "Ana Ruiz", "email": "ana@acme.example", "role": "user", "status": "active" })
}

/// The stages of two pipelines, out of order as the API may give them.
pub(crate) fn stages() -> Vec<Value> {
    vec![
        json!({ "id": 32, "name": "Qualified", "category": "in_progress", "pipeline_id": 1, "position": 2, "likelihood": 25, "active": true }),
        json!({ "id": 31, "name": "Incoming", "category": "incoming", "pipeline_id": 1, "position": 1, "likelihood": 10, "active": true }),
        json!({ "id": 35, "name": "Won", "category": "won", "pipeline_id": 1, "position": 5, "likelihood": null, "active": false }),
        json!({ "id": 36, "name": "Lost", "category": "lost", "pipeline_id": 1, "position": 6, "active": false }),
        json!({ "id": 45, "name": "Won", "category": "won", "pipeline_id": 2, "position": 3, "active": false }),
    ]
}

pub(crate) fn pipelines() -> Vec<Value> {
    vec![
        json!({ "id": 1, "name": "Sales Pipeline", "disabled": false }),
        json!({ "id": 2, "name": "Renewals" }),
    ]
}

#[test]
fn gets_the_whole_account_by_default() {
    let mut transport = answering(&[
        one_of(&me()),
        list_of(&[me()], true),
        list_of(&[ana()], false),
        list_of(&pipelines(), false),
        list_of(&stages(), false),
        list_of(
            &[json!({ "id": 71, "name": "Price", "creator_id": 501 })],
            false,
        ),
        list_of(&[json!({ "id": 3, "name": "Interested" })], false),
    ]);
    let answer = ok("getAccount", &json!({}), &mut transport);
    assert_eq!(
        urls(&transport),
        [
            format!("{API}/users/self"),
            format!("{API}/users?sort_by=name&per_page=100&page=1"),
            format!("{API}/users?sort_by=name&per_page=100&page=2"),
            format!("{API}/pipelines?sort_by=id&per_page=100&page=1"),
            format!("{API}/stages?sort_by=pipeline_id%2Cposition&per_page=100&page=1"),
            format!("{API}/loss_reasons?per_page=100&page=1"),
            format!("{API}/call_outcomes?per_page=100&page=1"),
        ]
    );
    let jo = json!({ "id": 501, "name": "Jo Park", "email": "jo@acme.example", "role": "admin", "status": "active" });
    assert_eq!(
        answer,
        json!({
            "me": jo,
            "users": [jo, { "id": 502, "name": "Ana Ruiz", "email": "ana@acme.example", "role": "user", "status": "active" }],
            "pipelines": [
                { "id": 1, "name": "Sales Pipeline", "disabled": false, "stages": [
                    { "id": 31, "name": "Incoming", "category": "incoming", "pipelineId": 1, "position": 1, "likelihood": 10, "active": true },
                    { "id": 32, "name": "Qualified", "category": "in_progress", "pipelineId": 1, "position": 2, "likelihood": 25, "active": true },
                    { "id": 35, "name": "Won", "category": "won", "pipelineId": 1, "position": 5, "active": false },
                    { "id": 36, "name": "Lost", "category": "lost", "pipelineId": 1, "position": 6, "active": false }
                ] },
                { "id": 2, "name": "Renewals", "disabled": false, "stages": [
                    { "id": 45, "name": "Won", "category": "won", "pipelineId": 2, "position": 3, "active": false }
                ] }
            ],
            "lossReasons": [{ "id": 71, "name": "Price" }],
            "callOutcomes": [{ "id": 3, "name": "Interested" }]
        })
    );
}

#[test]
fn gets_only_the_parts_asked_for_and_says_when_users_are_cut() {
    let mut bodies = vec![one_of(&me())];
    bodies.extend((0..10).map(|_| list_of(&[ana()], true)));
    let mut transport = answering(&bodies);
    let answer = ok(
        "getAccount",
        &json!({ "include": ["users"] }),
        &mut transport,
    );
    assert_eq!(transport.sent.len(), 11);
    assert_eq!(answer["users"].as_array().unwrap().len(), 10);
    assert_eq!(
        answer["note"],
        json!("only the first 1000 users are listed")
    );
    assert!(answer.get("pipelines").is_none());

    let mut transport = answering(&[one_of(&me()), list_of(&[], false)]);
    let answer = ok(
        "getAccount",
        &json!({ "include": ["callOutcomes"] }),
        &mut transport,
    );
    assert_eq!(answer, json!({ "me": me_summary(), "callOutcomes": [] }));
}

fn me_summary() -> Value {
    json!({ "id": 501, "name": "Jo Park", "email": "jo@acme.example", "role": "admin", "status": "active" })
}

#[test]
fn a_refused_token_is_quoted_with_how_to_fix_it() {
    let mut transport = FakeTransport::answering([(401, UNAUTHORIZED)]);
    assert_eq!(
        error_of(call("getAccount", &json!({}), &mut transport)),
        UNAUTHORIZED_TEXT
    );
}

#[test]
fn an_owner_is_found_as_me_by_id_by_email_or_by_name() {
    let body = |owner: &str| json!({ "kind": "tasks", "owner": owner });
    let tasks = list_of(&[], false);

    let mut transport = answering(&[one_of(&me()), tasks.clone()]);
    ok("findActivity", &body(" Me "), &mut transport);
    assert_eq!(transport.sent[0].url, format!("{API}/users/self"));
    assert!(
        transport.sent[1].url.contains("owner_id=501"),
        "{}",
        transport.sent[1].url
    );

    let mut transport = answering(std::slice::from_ref(&tasks));
    ok("findActivity", &body("777"), &mut transport);
    assert!(transport.sent[0].url.contains("owner_id=777"));

    let mut transport = answering(&[list_of(&[ana()], false), tasks.clone()]);
    ok("findActivity", &body("ana@acme.example"), &mut transport);
    assert_eq!(
        transport.sent[0].url,
        format!("{API}/users?email=ana%40acme.example&per_page=2")
    );
    assert!(transport.sent[1].url.contains("owner_id=502"));

    let mut transport = answering(&[list_of(&[ana()], false), tasks]);
    ok("findActivity", &body("Ana Ruiz"), &mut transport);
    assert_eq!(
        transport.sent[0].url,
        format!("{API}/users?name=Ana%20Ruiz&per_page=2")
    );
}

#[test]
fn an_owner_that_names_no_user_or_several_is_a_tool_error() {
    let body = |owner: &str| json!({ "kind": "tasks", "owner": owner });
    let mut transport = answering(&[list_of(&[], false)]);
    assert_eq!(
        error_of(call("findActivity", &body("Nobody"), &mut transport)),
        r#"no Sell user has the name "Nobody": getAccount lists the users"#
    );
    let mut transport = answering(&[list_of(&[ana(), me()], false)]);
    assert_eq!(
        error_of(call("findActivity", &body("x@y.example"), &mut transport)),
        r#"several Sell users have the email "x@y.example": give the user's id (getAccount lists them)"#
    );
    let mut transport = FakeTransport::default();
    let answer = call("findActivity", &body("  "), &mut transport);
    assert_eq!(
        super::invalid_of(answer),
        "owner is empty: give me, a user id, an email or a name"
    );
}

#[test]
fn a_refusal_at_any_step_stops_get_account() {
    super::fails_at_every_step(
        "getAccount",
        &json!({}),
        &[
            one_of(&me()),
            list_of(&[me()], false),
            list_of(&pipelines(), false),
            list_of(&stages(), false),
            list_of(&[], false),
            list_of(&[], false),
        ],
    );
    super::fails_at_every_step(
        "findActivity",
        &json!({ "kind": "tasks", "owner": "Ana" }),
        &[list_of(&[ana()], false), list_of(&[], false)],
    );
}
