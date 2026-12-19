// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use mesher_connectors_kit::fake::FakeTransport;
use mesher_sdk::http::Method;
use serde_json::{Value, json};

use super::account::{me, pipelines, stages};
use super::{API, answering, call, error_of, invalid_of, list_of, ok, one_of, urls};

pub(crate) fn contact() -> Value {
    json!({ "id": 4011, "is_organization": false, "name": "Jane Doe", "first_name": "Jane", "last_name": "Doe",
            "email": "jane@acme.example", "contact_id": 4010, "owner_id": 501, "tags": ["vip"] })
}

pub(crate) fn deal() -> Value {
    json!({ "id": 9001, "name": "Acme – 50 seats", "contact_id": 4011, "stage_id": 32, "value": "25000.00",
            "currency": "USD", "owner_id": 501 })
}

#[test]
fn finds_contacts_by_sells_filters() {
    let mut transport = answering(&[list_of(&[contact()], true)]);
    let body = json!({
        "type": "contact",
        "filters": {
            "email": "jane@acme.example", "is_organization": false, "owner_id": 501,
            "address": { "city": "San Francisco" }, "custom_fields": { "external_id": "SKU01" },
            "ids": [4011, 4012]
        },
        "any": true, "sortBy": "updated_at:desc", "page": 2, "perPage": 50
    });
    let answer = ok("findRecords", &body, &mut transport);
    assert_eq!(
        transport.sent[0].url,
        format!(
            "{API}/contacts?email=jane%40acme.example&is_organization=false&owner_id=501\
             &address%5Bcity%5D=San%20Francisco&custom_fields%5Bexternal_id%5D=SKU01&ids=4011%2C4012\
             &inclusive=false&sort_by=updated_at%3Adesc&page=2&per_page=50"
        )
    );
    assert_eq!(
        answer,
        json!({ "type": "contact", "records": [contact()], "page": 2, "more": true })
    );
}

#[test]
fn ids_may_be_a_list_a_string_or_one_number() {
    for (ids, query) in [
        (json!(" 1,2 "), "ids=1%2C2"),
        (json!(7), "ids=7"),
        (json!([3]), "ids=3"),
    ] {
        let mut transport = answering(&[list_of(&[], false)]);
        let body = json!({ "type": "lead", "filters": { "ids": ids } });
        ok("findRecords", &body, &mut transport);
        assert_eq!(
            transport.sent[0].url,
            format!("{API}/leads?{query}&page=1&per_page=25")
        );
    }
}

#[test]
fn filters_a_kind_does_not_take_are_refused() {
    let mut transport = FakeTransport::default();
    for (kind, filters, message) in [
        (
            "lead",
            json!({ "ids": [] }),
            "filters.ids must be ids: a list such as [1, 2] or \"1,2\"",
        ),
        (
            "lead",
            json!({ "ids": [1, "x"] }),
            "filters.ids must list numeric ids",
        ),
        (
            "lead",
            json!({ "ids": " " }),
            "filters.ids must be ids: a list such as [1, 2] or \"1,2\"",
        ),
        (
            "lead",
            json!({ "ids": -1 }),
            "filters.ids must be ids: a list such as [1, 2] or \"1,2\"",
        ),
        (
            "lead",
            json!({ "address": "Paris" }),
            "filters.address must be an object",
        ),
        (
            "lead",
            json!({ "address": { "line1": "x" } }),
            "filters.address.line1: an address filters on city, postal_code, state, country",
        ),
        (
            "lead",
            json!({ "custom_fields": { "a": [1] } }),
            "filters.custom_fields.a must be a string, number or boolean",
        ),
        (
            "deal",
            json!({ "name": null }),
            "filters.name must be a string, number or boolean",
        ),
        (
            "deal",
            json!({ "email": "x" }),
            "filters: a deal does not filter on \"email\"; it filters on ids, creator_id, owner_id, contact_id, organization_id, source_id, stage_id, hot, name, estimated_close_date, value, address (city, postal_code, state, country) and custom_fields (those marked filterable in Sell)",
        ),
    ] {
        let body = json!({ "type": kind, "filters": filters });
        assert_eq!(
            invalid_of(call("findRecords", &body, &mut transport)),
            message
        );
    }
    for (body, message) in [
        (
            json!({ "type": "lead", "stage": "Won" }),
            "stage and pipeline filter deals only",
        ),
        (
            json!({ "type": "contact", "pipeline": "x" }),
            "stage and pipeline filter deals only",
        ),
        (
            json!({ "type": "deal", "pipeline": "x" }),
            "pipeline only picks the pipeline of stage: give stage too",
        ),
        (
            json!({ "type": "deal", "owner": "me", "filters": { "owner_id": 1 } }),
            "give owner or filters.owner_id, not both",
        ),
        (
            json!({ "type": "deal", "stage": "Won", "filters": { "stage_id": 1 } }),
            "give stage or filters.stage_id, not both",
        ),
    ] {
        assert_eq!(
            invalid_of(call("findRecords", &body, &mut transport)),
            message
        );
    }
    assert_eq!(transport.sent.len(), 0);
}

#[test]
fn finds_my_deals_in_a_stage_by_name() {
    let mut transport = answering(&[
        one_of(&me()),
        list_of(&stages(), false),
        list_of(&[deal()], false),
    ]);
    let body = json!({ "type": "deal", "owner": "me", "stage": "qualified" });
    let answer = ok("findRecords", &body, &mut transport);
    assert_eq!(
        urls(&transport),
        [
            format!("{API}/users/self"),
            format!("{API}/stages?per_page=100&page=1"),
            format!("{API}/deals?owner_id=501&stage_id=32&page=1&per_page=25"),
        ]
    );
    assert_eq!(answer["records"], json!([deal()]));
}

#[test]
fn a_stage_in_several_pipelines_needs_the_pipeline() {
    let mut transport = answering(&[list_of(&stages(), false)]);
    let body = json!({ "type": "deal", "stage": "Won" });
    assert_eq!(
        error_of(call("findRecords", &body, &mut transport)),
        "2 pipelines have a stage \"Won\": name the pipeline too"
    );
    let won = stages()
        .into_iter()
        .filter(|s| s["pipeline_id"] == 2)
        .collect::<Vec<_>>();
    let mut transport = answering(&[
        list_of(&pipelines(), false),
        list_of(&won, false),
        list_of(&[], false),
    ]);
    let body = json!({ "type": "deal", "stage": "Won", "pipeline": "renewals" });
    ok("findRecords", &body, &mut transport);
    assert_eq!(
        urls(&transport),
        [
            format!("{API}/pipelines?per_page=100&page=1"),
            format!("{API}/stages?pipeline_id=2&per_page=100&page=1"),
            format!("{API}/deals?stage_id=45&page=1&per_page=25"),
        ]
    );
}

#[test]
fn gets_a_deal_with_its_activity_stage_and_contact() {
    let note = json!({ "id": 551, "content": "Security review first" });
    let task = json!({ "id": 881, "content": "Send questionnaire", "completed": false });
    let mut transport = answering(&[
        one_of(&deal()),
        list_of(std::slice::from_ref(&note), false),
        list_of(std::slice::from_ref(&task), false),
        list_of(&[stages()[0].clone()], false),
        one_of(&contact()),
    ]);
    let answer = ok(
        "getRecord",
        &json!({ "type": "deal", "id": 9001, "limit": 5 }),
        &mut transport,
    );
    assert_eq!(
        urls(&transport),
        [
            format!("{API}/deals/9001"),
            format!(
                "{API}/notes?resource_type=deal&resource_id=9001&sort_by=created_at%3Adesc&per_page=5"
            ),
            format!(
                "{API}/tasks?resource_type=deal&resource_id=9001&completed=false&sort_by=due_date&per_page=5"
            ),
            format!("{API}/stages?ids=32"),
            format!("{API}/contacts/4011"),
        ]
    );
    assert_eq!(
        answer,
        json!({
            "type": "deal", "record": deal(), "notes": [note], "openTasks": [task],
            "stage": { "id": 32, "name": "Qualified", "category": "in_progress", "pipelineId": 1, "position": 2, "likelihood": 25, "active": true },
            "contact": contact()
        })
    );
}

#[test]
fn a_deal_without_stage_or_contact_gets_neither() {
    let bare = json!({ "id": 9002, "name": "Bare" });
    let mut transport = answering(&[one_of(&bare), list_of(&[], false), list_of(&[], false)]);
    let answer = ok(
        "getRecord",
        &json!({ "type": "deal", "id": 9002 }),
        &mut transport,
    );
    assert_eq!(transport.sent.len(), 3);
    assert!(answer.get("stage").is_none() && answer.get("contact").is_none());
    assert!(transport.sent[1].url.ends_with("per_page=10"));

    let mut transport = answering(&[
        one_of(&deal()),
        list_of(&[], false),
        list_of(&[], false),
        list_of(&[], false),
        one_of(&contact()),
    ]);
    let answer = ok(
        "getRecord",
        &json!({ "type": "deal", "id": 9001 }),
        &mut transport,
    );
    assert!(answer.get("stage").is_none());
    assert_eq!(answer["contact"], contact());
}

#[test]
fn gets_a_contact_with_calls_and_deals_and_a_lead_with_calls() {
    let call_item = json!({ "id": 661, "duration": 540 });
    let mut transport = answering(&[
        one_of(&contact()),
        list_of(&[], false),
        list_of(&[], false),
        list_of(std::slice::from_ref(&call_item), false),
        list_of(&[deal()], false),
    ]);
    let answer = ok(
        "getRecord",
        &json!({ "type": "contact", "id": 4011 }),
        &mut transport,
    );
    assert_eq!(
        transport.sent[3].url,
        format!("{API}/calls?resource_type=contact&resource_id=4011&per_page=10")
    );
    assert_eq!(
        transport.sent[4].url,
        format!("{API}/deals?contact_id=4011&sort_by=updated_at%3Adesc&per_page=10")
    );
    assert_eq!(answer["calls"], json!([call_item]));
    assert_eq!(answer["deals"], json!([deal()]));

    let lead = json!({ "id": 7301, "last_name": "Lee" });
    let mut transport = answering(&[
        one_of(&lead),
        list_of(&[], false),
        list_of(&[], false),
        list_of(&[], false),
    ]);
    let answer = ok(
        "getRecord",
        &json!({ "type": "lead", "id": 7301 }),
        &mut transport,
    );
    assert_eq!(transport.sent.len(), 4);
    assert_eq!(answer["calls"], json!([]));
    assert!(answer.get("deals").is_none());

    let mut transport = answering(&[one_of(&lead)]);
    let answer = ok(
        "getRecord",
        &json!({ "type": "lead", "id": 7301, "related": false }),
        &mut transport,
    );
    assert_eq!(answer, json!({ "type": "lead", "record": lead }));
}

#[test]
fn a_limit_out_of_range_is_refused() {
    let mut transport = FakeTransport::default();
    for limit in [0, 101] {
        let body = json!({ "type": "lead", "id": 1, "limit": limit });
        assert_eq!(
            invalid_of(call("getRecord", &body, &mut transport)),
            "limit must be 1 to 100"
        );
    }
}

#[test]
fn creates_a_record() {
    let mut transport = FakeTransport::answering([(201, one_of(&deal()).as_str())]);
    let fields = json!({ "name": "Acme – 50 seats", "contact_id": 4011, "value": "25000.00", "tags": ["q1"], "custom_fields": null });
    let answer = ok(
        "saveRecord",
        &json!({ "type": "deal", "fields": fields }),
        &mut transport,
    );
    assert_eq!(transport.sent[0].method, Method::Post);
    assert_eq!(transport.sent[0].url, format!("{API}/deals"));
    assert_eq!(
        transport.body(0),
        json!({ "data": fields, "meta": { "type": "deal" } })
    );
    assert_eq!(
        answer,
        json!({ "action": "created", "type": "deal", "record": deal() })
    );

    let org = json!({ "is_organization": true, "name": "Acme Inc" });
    let mut transport = answering(&[one_of(&json!({ "id": 4010 }))]);
    ok(
        "saveRecord",
        &json!({ "type": "contact", "fields": org }),
        &mut transport,
    );
    assert_eq!(transport.sent[0].url, format!("{API}/contacts"));

    let mut transport = answering(&[one_of(&json!({ "id": 1 }))]);
    ok(
        "saveRecord",
        &json!({ "type": "lead", "fields": { "organization_name": "Globex" } }),
        &mut transport,
    );
    assert_eq!(transport.body(0)["meta"], json!({ "type": "lead" }));
}

#[test]
fn a_create_without_what_sell_requires_is_refused() {
    let mut transport = FakeTransport::default();
    for (kind, fields, message) in [
        (
            "contact",
            json!({ "first_name": "Jane" }),
            "fields: a person needs last_name (or set is_organization: true and name)",
        ),
        (
            "contact",
            json!({ "last_name": "  " }),
            "fields: a person needs last_name (or set is_organization: true and name)",
        ),
        (
            "contact",
            json!({ "is_organization": true, "last_name": "Doe" }),
            "fields: an organization needs name",
        ),
        (
            "lead",
            json!({ "first_name": "Sam" }),
            "fields: a lead needs last_name or organization_name",
        ),
        (
            "deal",
            json!({ "contact_id": 4011 }),
            "fields: a deal needs name",
        ),
        (
            "deal",
            json!({ "name": "X", "contact_id": null }),
            "fields: a deal needs contact_id, its primary contact (saveRecord a contact first)",
        ),
        (
            "deal",
            json!({ "name": "X", "email": "a@b.c" }),
            "fields: a deal has no attribute \"email\" to set; it takes owner_id, name, value, currency, hot, stage_id, last_stage_change_at, source_id, loss_reason_id, unqualified_reason_id, contact_id, estimated_close_date, customized_win_likelihood, added_at, tags, custom_fields",
        ),
        (
            "lead",
            json!({ "tags": "vip" }),
            "fields.tags must be a list of strings",
        ),
        (
            "lead",
            json!({ "tags": [1] }),
            "fields.tags must be a list of strings",
        ),
        (
            "contact",
            json!({ "address": "Paris" }),
            "fields.address must be an object",
        ),
        (
            "contact",
            json!({ "custom_fields": [] }),
            "fields.custom_fields must be an object",
        ),
    ] {
        let body = json!({ "type": kind, "fields": fields });
        assert_eq!(
            invalid_of(call("saveRecord", &body, &mut transport)),
            message
        );
    }
    for (body, message) in [
        (
            json!({ "type": "lead", "id": 1, "match": { "email": "x" } }),
            "give id or match, not both",
        ),
        (
            json!({ "type": "lead", "id": 1 }),
            "fields is empty: nothing to update",
        ),
        (
            json!({ "type": "contact", "id": 1, "fields": { "is_organization": true } }),
            "fields.is_organization is set when a contact is created and cannot change",
        ),
        (
            json!({ "type": "lead", "match": {} }),
            "match is empty: name at least one attribute to find the record by",
        ),
        (
            json!({ "type": "lead", "match": { "nope": 1 } }),
            "match: a lead does not filter on \"nope\"; it filters on ids, creator_id, owner_id, source_id, first_name, last_name, organization_name, status, email, phone, mobile, address (city, postal_code, state, country) and custom_fields (those marked filterable in Sell)",
        ),
    ] {
        assert_eq!(
            invalid_of(call("saveRecord", &body, &mut transport)),
            message
        );
    }
    assert_eq!(transport.sent.len(), 0);
}

#[test]
fn updates_a_record_by_id() {
    let mut transport = answering(&[one_of(&json!({ "id": 7301, "status": "Working" }))]);
    let body = json!({ "type": "lead", "id": 7301, "fields": { "status": "Working" } });
    let answer = ok("saveRecord", &body, &mut transport);
    assert_eq!(transport.sent[0].method, Method::Put);
    assert_eq!(transport.sent[0].url, format!("{API}/leads/7301"));
    assert_eq!(
        transport.body(0),
        json!({ "data": { "status": "Working" }, "meta": { "type": "lead" } })
    );
    assert_eq!(answer["action"], json!("updated"));
}

#[test]
fn finds_or_creates_a_contact_by_its_email() {
    let matching = json!({ "email": "jane@acme.example", "custom_fields": { "external_id": "C-9" }, "creator_id": 5, "address": { "city": "Paris" } });
    let fields = json!({ "last_name": "Doe", "custom_fields": { "tier": "gold" } });
    let mut transport = answering(&[list_of(&[], false), one_of(&contact())]);
    let body = json!({ "type": "contact", "match": matching, "fields": fields });
    let answer = ok("saveRecord", &body, &mut transport);
    assert_eq!(
        transport.sent[0].url,
        format!(
            "{API}/contacts?email=jane%40acme.example&custom_fields%5Bexternal_id%5D=C-9&creator_id=5&address%5Bcity%5D=Paris&per_page=5"
        )
    );
    assert_eq!(transport.sent[1].method, Method::Post);
    assert_eq!(
        transport.body(1)["data"],
        json!({ "last_name": "Doe", "custom_fields": { "tier": "gold", "external_id": "C-9" }, "email": "jane@acme.example" })
    );
    assert_eq!(answer["action"], json!("created"));

    let mut transport = answering(&[list_of(&[], false), one_of(&contact())]);
    let body =
        json!({ "type": "contact", "match": { "last_name": "Doe", "custom_fields": { "x": 1 } } });
    ok("saveRecord", &body, &mut transport);
    assert_eq!(
        transport.body(1)["data"],
        json!({ "last_name": "Doe", "custom_fields": { "x": 1 } })
    );

    let mut transport = answering(&[list_of(&[], false), one_of(&contact())]);
    let body = json!({ "type": "contact", "match": { "last_name": "Doe", "custom_fields": { "x": 1 } }, "fields": { "custom_fields": null } });
    ok("saveRecord", &body, &mut transport);
    assert_eq!(
        transport.body(1)["data"],
        json!({ "custom_fields": null, "last_name": "Doe" })
    );
}

#[test]
fn a_match_updates_or_returns_the_one_it_finds() {
    let body = json!({ "type": "contact", "match": { "email": "jane@acme.example" }, "fields": { "title": "CTO" } });
    let mut transport = answering(&[list_of(&[contact()], false), one_of(&contact())]);
    let answer = ok("saveRecord", &body, &mut transport);
    assert_eq!(transport.sent[1].method, Method::Put);
    assert_eq!(transport.sent[1].url, format!("{API}/contacts/4011"));
    assert_eq!(answer["action"], json!("updated"));

    for body in [
        json!({ "type": "contact", "match": { "email": "jane@acme.example" } }),
        json!({ "type": "contact", "match": { "email": "jane@acme.example" }, "fields": { "title": "CTO" }, "updateExisting": false }),
    ] {
        let mut transport = answering(&[list_of(&[contact()], false)]);
        let answer = ok("saveRecord", &body, &mut transport);
        assert_eq!(transport.sent.len(), 1);
        assert_eq!(
            answer,
            json!({ "action": "found", "type": "contact", "record": contact() })
        );
    }
}

#[test]
fn a_match_of_several_lists_them() {
    let found = [
        json!({ "id": 1, "name": "Acme Inc" }),
        json!({ "id": 2, "first_name": "Sam", "last_name": "Lee" }),
        json!({ "id": 3, "organization_name": "Globex" }),
    ];
    let mut transport = answering(&[list_of(&found, true)]);
    let body =
        json!({ "type": "lead", "match": { "status": "New" }, "fields": { "status": "Working" } });
    assert_eq!(
        error_of(call("saveRecord", &body, &mut transport)),
        "3 or more leads match: 1 (Acme Inc), 2 (Sam Lee), 3 (Globex); save one by its id"
    );
    let mut transport = answering(&[list_of(&found[..2], false)]);
    assert_eq!(
        error_of(call("saveRecord", &body, &mut transport)),
        "2 leads match: 1 (Acme Inc), 2 (Sam Lee); save one by its id"
    );
}

#[test]
fn a_refusal_at_any_step_stops_the_record_tools() {
    use super::fails_at_every_step;
    fails_at_every_step(
        "findRecords",
        &json!({ "type": "deal", "owner": "me", "stage": "Qualified", "pipeline": "Sales Pipeline" }),
        &[
            one_of(&me()),
            list_of(&pipelines(), false),
            list_of(&stages(), false),
            list_of(&[], false),
        ],
    );
    fails_at_every_step(
        "getRecord",
        &json!({ "type": "deal", "id": 9001 }),
        &[
            one_of(&deal()),
            list_of(&[], false),
            list_of(&[], false),
            list_of(&[stages()[0].clone()], false),
            one_of(&contact()),
        ],
    );
    fails_at_every_step(
        "getRecord",
        &json!({ "type": "contact", "id": 4011 }),
        &[
            one_of(&contact()),
            list_of(&[], false),
            list_of(&[], false),
            list_of(&[], false),
            list_of(&[], false),
        ],
    );
    fails_at_every_step(
        "saveRecord",
        &json!({ "type": "lead", "match": { "email": "a@b.example" }, "fields": { "last_name": "B" } }),
        &[list_of(&[], false), one_of(&json!({ "id": 1 }))],
    );
    fails_at_every_step(
        "saveRecord",
        &json!({ "type": "lead", "match": { "email": "a@b.example" }, "fields": { "last_name": "B" } }),
        &[
            list_of(&[json!({ "id": 1 })], false),
            one_of(&json!({ "id": 1 })),
        ],
    );
}
