// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use mesher_connectors_kit::fake::FakeTransport;
use mesher_sdk::http::Method;
use serde_json::json;

use super::account::me;
use super::{API, answering, call, error_of, invalid_of, list_of, ok, one_of, urls};

#[test]
fn adds_an_important_restricted_tagged_note() {
    let note = json!({ "id": 551, "content": "Security review first" });
    let mut transport = answering(&[one_of(&note)]);
    let body = json!({ "type": "deal", "id": 9001, "content": " Security review first ", "important": true, "restricted": true, "tags": ["risk"] });
    let answer = ok("addNote", &body, &mut transport);
    assert_eq!(transport.sent[0].url, format!("{API}/notes"));
    assert_eq!(
        transport.body(0)["data"],
        json!({ "resource_type": "deal", "resource_id": 9001, "content": "Security review first", "is_important": true, "type": "restricted", "tags": ["risk"] })
    );
    assert_eq!(answer, json!({ "note": note }));

    let mut transport = FakeTransport::default();
    let body = json!({ "type": "deal", "id": 9001, "content": "  " });
    assert_eq!(
        invalid_of(call("addNote", &body, &mut transport)),
        "content is empty"
    );
}

#[test]
fn creates_a_task_on_a_record_for_a_colleague() {
    let task = json!({ "id": 881, "content": "Send questionnaire" });
    let mut transport = answering(&[list_of(&[json!({ "id": 502 })], false), one_of(&task)]);
    let body = json!({
        "type": "deal", "id": 9001, "content": "Send questionnaire", "dueDate": "2026-12-22T17:00:00Z",
        "remindAt": "2026-12-22T09:00:00Z", "completed": false, "owner": "ana@acme.example"
    });
    let answer = ok("saveTask", &body, &mut transport);
    assert_eq!(transport.sent[1].method, Method::Post);
    assert_eq!(transport.sent[1].url, format!("{API}/tasks"));
    assert_eq!(
        transport.body(1),
        json!({ "data": {
            "resource_type": "deal", "resource_id": 9001, "content": "Send questionnaire",
            "due_date": "2026-12-22T17:00:00Z", "remind_at": "2026-12-22T09:00:00Z", "completed": false, "owner_id": 502
        }, "meta": { "type": "task" } })
    );
    assert_eq!(answer, json!({ "action": "created", "task": task }));
}

#[test]
fn completes_or_reassigns_a_task() {
    let mut transport = answering(&[one_of(&json!({ "id": 881, "completed": true }))]);
    let answer = ok(
        "saveTask",
        &json!({ "taskId": 881, "completed": true }),
        &mut transport,
    );
    assert_eq!(transport.sent[0].method, Method::Put);
    assert_eq!(transport.sent[0].url, format!("{API}/tasks/881"));
    assert_eq!(transport.body(0)["data"], json!({ "completed": true }));
    assert_eq!(answer["action"], json!("updated"));

    let mut transport = answering(&[one_of(&me()), one_of(&json!({ "id": 881 }))]);
    ok(
        "saveTask",
        &json!({ "taskId": 881, "owner": "me" }),
        &mut transport,
    );
    assert_eq!(transport.body(1)["data"], json!({ "owner_id": 501 }));
}

#[test]
fn a_task_without_what_it_needs_is_refused() {
    let mut transport = FakeTransport::default();
    for (body, message) in [
        (
            json!({ "type": "deal", "id": 1 }),
            "content is required to create a task",
        ),
        (
            json!({ "taskId": 1 }),
            "nothing to change: give content, dueDate, remindAt, completed, owner or a record",
        ),
        (json!({ "taskId": 1, "content": " " }), "content is empty"),
        (json!({ "taskId": 1, "dueDate": "" }), "dueDate is empty"),
        (
            json!({ "type": "deal", "content": "x" }),
            "give type and id together: the lead, contact or deal it belongs to",
        ),
        (
            json!({ "id": 3, "content": "x" }),
            "give type and id together: the lead, contact or deal it belongs to",
        ),
    ] {
        assert_eq!(invalid_of(call("saveTask", &body, &mut transport)), message);
    }
    assert_eq!(transport.sent.len(), 0);
}

#[test]
fn logs_a_call_with_its_outcome_by_name() {
    let outcomes = [
        json!({ "id": 3, "name": "Interested" }),
        json!({ "id": 4, "name": "Left voicemail" }),
    ];
    let logged = json!({ "id": 661 });
    let mut transport = answering(&[
        list_of(&outcomes, false),
        list_of(&[json!({ "id": 502 })], false),
        one_of(&logged),
    ]);
    let body = json!({
        "phoneNumber": "+1 415 555 0100", "type": "contact", "id": 4011, "madeAt": "2026-12-18T15:00:00Z",
        "duration": 540, "incoming": false, "missed": false, "summary": "Pricing", "outcome": "interested",
        "dealIds": [9001], "owner": "Ana Ruiz", "recordingUrl": "https://rec.example/1", "externalId": "pbx-1"
    });
    let answer = ok("logCall", &body, &mut transport);
    assert_eq!(
        urls(&transport),
        [
            format!("{API}/call_outcomes?per_page=100&page=1"),
            format!("{API}/users?name=Ana%20Ruiz&per_page=2"),
            format!("{API}/calls"),
        ]
    );
    assert_eq!(
        transport.body(2)["data"],
        json!({
            "phone_number": "+1 415 555 0100", "resource_type": "contact", "resource_id": 4011,
            "made_at": "2026-12-18T15:00:00Z", "summary": "Pricing", "recording_url": "https://rec.example/1",
            "external_id": "pbx-1", "duration": 540, "incoming": false, "missed": false,
            "associated_deal_ids": [9001], "outcome_id": 3, "user_id": 502
        })
    );
    assert_eq!(
        answer,
        json!({ "call": logged, "outcome": { "id": 3, "name": "Interested" } })
    );

    let mut transport = answering(&[list_of(&outcomes, false), one_of(&logged)]);
    ok(
        "logCall",
        &json!({ "phoneNumber": "555", "outcome": "4" }),
        &mut transport,
    );
    assert_eq!(
        transport.body(1)["data"],
        json!({ "phone_number": "555", "outcome_id": 4 })
    );

    let mut transport = answering(&[one_of(&logged)]);
    let answer = ok("logCall", &json!({ "phoneNumber": "555" }), &mut transport);
    assert_eq!(answer, json!({ "call": logged }));
}

#[test]
fn a_call_with_an_unknown_outcome_or_a_deal_is_refused() {
    let mut transport = answering(&[list_of(&[json!({ "id": 3, "name": "Interested" })], false)]);
    assert_eq!(
        error_of(call(
            "logCall",
            &json!({ "phoneNumber": "555", "outcome": "Bored" }),
            &mut transport
        )),
        "no call outcome is named \"Bored\"; there are \"Interested\""
    );
    let mut transport = FakeTransport::default();
    for (body, message) in [
        (json!({ "phoneNumber": " " }), "phoneNumber is empty"),
        (
            json!({ "phoneNumber": "555", "type": "deal", "id": 1 }),
            "a call belongs to a lead or a contact; pass the deal in dealIds instead",
        ),
        (
            json!({ "phoneNumber": "555", "type": "lead" }),
            "give type and id together: the lead, contact or deal it belongs to",
        ),
        (
            json!({ "phoneNumber": "555", "outcome": "" }),
            "outcome is empty",
        ),
    ] {
        assert_eq!(invalid_of(call("logCall", &body, &mut transport)), message);
    }
    assert_eq!(transport.sent.len(), 0);
}

#[test]
fn finds_my_overdue_tasks() {
    let task = json!({ "id": 881, "overdue": true });
    let mut transport = answering(&[one_of(&me()), list_of(std::slice::from_ref(&task), true)]);
    let body = json!({ "kind": "tasks", "owner": "me", "overdue": true, "completed": false, "q": " questionnaire ", "type": "deal", "page": 2, "perPage": 10 });
    let answer = ok("findActivity", &body, &mut transport);
    assert_eq!(
        transport.sent[1].url,
        format!(
            "{API}/tasks?resource_type=deal&q=questionnaire&completed=false&overdue=true&owner_id=501&sort_by=due_date&page=2&per_page=10"
        )
    );
    assert_eq!(
        answer,
        json!({ "kind": "tasks", "items": [task], "page": 2, "more": true })
    );
}

#[test]
fn finds_a_records_notes_and_calls() {
    let mut transport = answering(&[list_of(&[], false)]);
    let body = json!({ "kind": "notes", "type": "deal", "id": 9001, "q": "  " });
    ok("findActivity", &body, &mut transport);
    assert_eq!(
        transport.sent[0].url,
        format!(
            "{API}/notes?resource_type=deal&resource_id=9001&sort_by=created_at%3Adesc&page=1&per_page=25"
        )
    );
    let mut transport = answering(&[list_of(&[], false)]);
    ok(
        "findActivity",
        &json!({ "kind": "notes", "sortBy": "updated_at" }),
        &mut transport,
    );
    assert_eq!(
        transport.sent[0].url,
        format!("{API}/notes?sort_by=updated_at&page=1&per_page=25")
    );

    let mut transport = answering(&[list_of(&[], false)]);
    let answer = ok(
        "findActivity",
        &json!({ "kind": "calls", "type": "lead", "id": 7301 }),
        &mut transport,
    );
    assert_eq!(
        transport.sent[0].url,
        format!("{API}/calls?resource_type=lead&resource_id=7301&page=1&per_page=25")
    );
    assert_eq!(answer["kind"], json!("calls"));
}

#[test]
fn filters_an_activity_does_not_take_are_refused() {
    let mut transport = FakeTransport::default();
    for (body, message) in [
        (
            json!({ "kind": "notes", "completed": true }),
            "completed does not filter notes",
        ),
        (
            json!({ "kind": "notes", "overdue": true }),
            "overdue does not filter notes",
        ),
        (
            json!({ "kind": "notes", "owner": "me" }),
            "owner does not filter notes",
        ),
        (
            json!({ "kind": "calls", "q": "x" }),
            "q does not filter calls",
        ),
        (
            json!({ "kind": "calls", "completed": false }),
            "completed does not filter calls",
        ),
        (
            json!({ "kind": "calls", "overdue": false }),
            "overdue does not filter calls",
        ),
        (
            json!({ "kind": "calls", "owner": "me" }),
            "owner does not filter calls",
        ),
        (
            json!({ "kind": "calls", "sortBy": "made_at" }),
            "sortBy does not filter calls",
        ),
        (
            json!({ "kind": "calls", "type": "deal" }),
            "calls belong to leads and contacts, not deals",
        ),
        (
            json!({ "kind": "tasks", "id": 1 }),
            "id needs type: lead, contact or deal",
        ),
    ] {
        assert_eq!(
            invalid_of(call("findActivity", &body, &mut transport)),
            message
        );
    }
    assert_eq!(transport.sent.len(), 0);
}

#[test]
fn a_refusal_at_any_step_stops_the_activity_tools() {
    use super::fails_at_every_step;
    fails_at_every_step(
        "saveTask",
        &json!({ "content": "Call back", "owner": "me" }),
        &[one_of(&me()), one_of(&json!({ "id": 1 }))],
    );
    fails_at_every_step(
        "logCall",
        &json!({ "phoneNumber": "555", "outcome": "Interested", "owner": "me" }),
        &[
            list_of(&[json!({ "id": 3, "name": "Interested" })], false),
            one_of(&me()),
            one_of(&json!({ "id": 1 })),
        ],
    );
    fails_at_every_step(
        "findActivity",
        &json!({ "kind": "tasks", "owner": "me" }),
        &[one_of(&me()), list_of(&[], false)],
    );
}

#[test]
fn a_refused_note_or_page_stops_the_tool() {
    super::fails_at_every_step(
        "addNote",
        &json!({ "type": "lead", "id": 1, "content": "x" }),
        &[one_of(&json!({ "id": 1 }))],
    );
    let mut transport = FakeTransport::default();
    let body = json!({ "kind": "notes", "perPage": 500 });
    assert_eq!(
        invalid_of(call("findActivity", &body, &mut transport)),
        "perPage must be 1 to 100"
    );
}
