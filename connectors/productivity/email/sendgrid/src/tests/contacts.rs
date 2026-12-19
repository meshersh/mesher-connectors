// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use mesher_connectors_kit::fake::FakeTransport;
use serde_json::{Value, json};

use super::{
    FORBIDDEN, LIST, LIST2, SEGMENT, UNAUTHORIZED, UNAUTHORIZED_TEXT, answering, call, error_of,
    fails_at_every_step, ok, refuses, sent,
};

const CONTACT: &str = "7f3c9e2a-41d8-4b6a-9c0e-5d2f8a1b3c4d";
const JOB: &str = "3f2a1b0c-9d8e-4f7a-b6c5-d4e3f2a1b0c9";

pub(crate) fn lists() -> String {
    json!({
        "result": [
            { "id": LIST, "name": "Newsletter", "contact_count": 1840, "_metadata": { "self": "x" } },
            { "id": LIST2, "name": "Customers", "contact_count": 12 },
        ],
        "_metadata": { "self": "x" },
    })
    .to_string()
}

pub(crate) fn segments() -> String {
    json!({ "results": [{ "id": SEGMENT, "name": "Opened last 30 days", "contacts_count": 612 }] })
        .to_string()
}

pub(crate) fn senders() -> String {
    json!({ "results": [{ "id": 1234, "nickname": "Example News", "from_email": "news@example.com", "verified": true }] })
        .to_string()
}

pub(crate) fn groups() -> String {
    json!([{ "id": 4521, "name": "Newsletter", "description": "Monthly", "is_default": true, "unsubscribes": 87 }])
        .to_string()
}

pub(crate) fn fields() -> String {
    json!({
        "custom_fields": [{ "id": "e1_T", "name": "plan", "field_type": "Text" }, { "id": "w2", "name": "orders", "field_type": "Number" }],
        "reserved_fields": [{ "id": "_rf0_T", "name": "first_name", "field_type": "Text" }],
    })
    .to_string()
}

pub(crate) fn job() -> String {
    json!({ "job_id": JOB }).to_string()
}

#[test]
fn the_marketing_setup_has_every_section() {
    let mut transport = answering(&[lists(), segments(), senders(), groups(), fields()]);
    let answer = ok("getMarketingSetup", &json!({}), &mut transport);
    assert_eq!(
        sent(&transport),
        [
            "GET /v3/marketing/lists?page_size=1000",
            "GET /v3/marketing/segments/2.0",
            "GET /v3/verified_senders",
            "GET /v3/asm/groups",
            "GET /v3/marketing/field_definitions",
        ]
    );
    assert_eq!(
        answer["lists"][0],
        json!({ "id": LIST, "name": "Newsletter", "contact_count": 1840 })
    );
    assert_eq!(answer["segments"][0]["id"], SEGMENT);
    assert_eq!(answer["senders"][0]["id"], 1234);
    assert_eq!(answer["unsubscribeGroups"][0]["id"], 4521);
    assert_eq!(answer["customFields"][1]["id"], "w2");
    assert!(answer.get("unavailable").is_none());
}

#[test]
fn sections_the_key_may_not_read_are_named_not_fatal() {
    let mut transport = FakeTransport::answering([(403, FORBIDDEN), (200, senders().as_str())]);
    let body = json!({ "include": ["senders", "lists"] });
    let answer = ok("getMarketingSetup", &body, &mut transport);
    assert_eq!(
        sent(&transport),
        [
            "GET /v3/marketing/lists?page_size=1000",
            "GET /v3/verified_senders"
        ]
    );
    assert!(answer.get("lists").is_none());
    assert_eq!(answer["senders"][0]["nickname"], "Example News");
    assert!(
        answer["unavailable"]["lists"]
            .as_str()
            .unwrap()
            .starts_with("SendGrid answered 403: access forbidden")
    );
    let mut transport = FakeTransport::answering([(401, UNAUTHORIZED)]);
    let body = json!({ "include": ["customFields"] });
    assert_eq!(
        error_of(call("getMarketingSetup", &body, &mut transport)),
        UNAUTHORIZED_TEXT
    );
}

#[test]
fn contacts_are_saved_into_lists_by_name_with_fields_by_name() {
    let created =
        json!({ "id": "new-list", "name": "Webinar 2027", "contact_count": 0 }).to_string();
    let mut transport = answering(&[fields(), lists(), created, job()]);
    let body = json!({
        "contacts": [
            { "email": "ada@example.com", "first_name": "Ada", "custom_fields": { "plan": "pro", "w2": 3 } },
            { "external_id": "42", "custom_fields": {} },
            { "anonymous_id": "anon" },
        ],
        "lists": ["newsletter", LIST2, "Webinar 2027"],
    });
    let answer = ok("saveContacts", &body, &mut transport);
    assert_eq!(
        sent(&transport),
        [
            "GET /v3/marketing/field_definitions",
            "GET /v3/marketing/lists?page_size=1000",
            "POST /v3/marketing/lists",
            "PUT /v3/marketing/contacts",
        ]
    );
    assert_eq!(transport.body(2), json!({ "name": "Webinar 2027" }));
    assert_eq!(
        transport.body(3),
        json!({
            "list_ids": [LIST, LIST2, "new-list"],
            "contacts": [
                { "email": "ada@example.com", "first_name": "Ada", "custom_fields": { "e1_T": "pro", "w2": 3 } },
                { "external_id": "42", "custom_fields": {} },
                { "anonymous_id": "anon" },
            ],
        })
    );
    assert_eq!(
        answer,
        json!({
            "jobId": JOB,
            "contacts": 3,
            "lists": [
                { "id": LIST, "name": "Newsletter", "created": false },
                { "id": LIST2, "name": "Customers", "created": false },
                { "id": "new-list", "name": "Webinar 2027", "created": true },
            ],
        })
    );
}

#[test]
fn list_ids_and_plain_contacts_need_no_lookup() {
    let mut transport = answering(&[job()]);
    let body = json!({ "contacts": [{ "email": "ada@example.com" }], "lists": [LIST] });
    let answer = ok("saveContacts", &body, &mut transport);
    assert_eq!(sent(&transport), ["PUT /v3/marketing/contacts"]);
    assert_eq!(transport.body(0)["list_ids"], json!([LIST]));
    assert_eq!(
        answer["lists"],
        json!([{ "id": LIST, "name": null, "created": false }])
    );
    let mut transport = answering(&[job()]);
    let body = json!({ "contacts": [{ "email": "ada@example.com" }] });
    ok("saveContacts", &body, &mut transport);
    assert_eq!(
        transport.body(0),
        json!({ "contacts": [{ "email": "ada@example.com" }] })
    );
}

#[test]
fn contacts_sendgrid_would_refuse_are_refused_first() {
    let too_many: Vec<Value> = (0..30_001).map(|_| json!({ "email": "a@b.co" })).collect();
    for (body, message) in [
        (
            json!({ "contacts": [] }),
            "contacts takes 1 to 30000 contacts, not 0",
        ),
        (json!({ "contacts": too_many }), "not 30001"),
        (
            json!({ "contacts": [{ "email": "a@b.co" }, { "first_name": "Ada", "email": " " }] }),
            "contacts[1] needs one of email, phone_number_id, external_id, anonymous_id",
        ),
    ] {
        refuses("saveContacts", &body, message);
    }
    let mut transport = answering(&[lists()]);
    let body = json!({ "contacts": [{ "email": "a@b.co" }], "lists": [" "] });
    let answer = call("saveContacts", &body, &mut transport);
    assert!(super::invalid_of(answer).contains("a list's name is 1 to 100 characters"));
    let mut transport = answering(&[fields()]);
    let body = json!({ "contacts": [{ "email": "a@b.co", "custom_fields": { "tier": "x" } }] });
    assert_eq!(
        error_of(call("saveContacts", &body, &mut transport)),
        "no custom field \"tier\": create it in SendGrid first; there is: plan (e1_T), orders (w2)"
    );
}

#[test]
fn every_save_request_can_fail() {
    let created = json!({ "id": "new-list", "name": "New" }).to_string();
    let body = json!({ "contacts": [{ "email": "a@b.co", "custom_fields": { "plan": "x" } }], "lists": ["New"] });
    fails_at_every_step("saveContacts", &body, &[fields(), lists(), created, job()]);
}

#[test]
fn contacts_are_found_by_email_in_the_order_asked() {
    let found = json!({
        "result": {
            "ada@example.com": { "contact": { "id": CONTACT, "email": "ada@example.com", "_metadata": { "self": "x" } } },
            "nobody@example.com": { "error": "contact not found" },
        }
    });
    let mut transport = answering(&[found.to_string()]);
    let body = json!({ "emails": ["nobody@example.com", " ADA@example.com ", ""] });
    let answer = ok("findContacts", &body, &mut transport);
    assert_eq!(
        sent(&transport),
        ["POST /v3/marketing/contacts/search/emails"]
    );
    assert_eq!(
        transport.body(0),
        json!({ "emails": ["nobody@example.com", "ADA@example.com"] })
    );
    assert_eq!(
        answer,
        json!({
            "contacts": [{ "id": CONTACT, "email": "ada@example.com" }],
            "total": 1,
            "notFound": ["nobody@example.com"],
        })
    );
    let mut transport =
        FakeTransport::answering([(404, r#"{"errors":[{"message":"No contacts found"}]}"#)]);
    let body = json!({ "emails": ["nobody@example.com"] });
    let answer = ok("findContacts", &body, &mut transport);
    assert_eq!(
        answer,
        json!({ "contacts": [], "total": 0, "notFound": ["nobody@example.com"] })
    );
    let mut transport = answering(&[json!({}).to_string()]);
    let answer = ok("findContacts", &body, &mut transport);
    assert_eq!(answer["notFound"], json!(["nobody@example.com"]));
}

#[test]
fn contacts_are_found_by_sgql() {
    let page = json!({
        "result": [{ "id": CONTACT, "email": "ada@example.com", "_metadata": { "self": "x" } }],
        "contact_count": 73,
        "_metadata": { "self": "x" },
    });
    let mut transport = answering(&[page.to_string()]);
    let query = format!("CONTAINS(list_ids, '{LIST}')");
    let answer = ok(
        "findContacts",
        &json!({ "query": format!(" {query} ") }),
        &mut transport,
    );
    assert_eq!(sent(&transport), ["POST /v3/marketing/contacts/search"]);
    assert_eq!(transport.body(0), json!({ "query": query }));
    assert_eq!(
        answer,
        json!({ "contacts": [{ "id": CONTACT, "email": "ada@example.com" }], "total": 73, "notFound": [] })
    );
    let mut transport = answering(&[json!({ "result": [] }).to_string()]);
    let answer = ok(
        "findContacts",
        &json!({ "query": "city = 'x'" }),
        &mut transport,
    );
    assert_eq!(answer["total"], 0);
}

#[test]
fn searches_without_their_results_are_errors_of_the_call() {
    for (body, answer) in [
        (json!({ "emails": ["a@b.co"] }), "not json"),
        (json!({ "query": "x" }), "{}"),
    ] {
        let mut transport = FakeTransport::answering([(200, answer)]);
        let result = call("findContacts", &body, &mut transport);
        assert!(
            matches!(result, Err(mesher_sdk::ConnectorError::Upstream(_))),
            "{result:?}"
        );
    }
}

#[test]
fn a_search_needs_emails_or_a_query() {
    let many: Vec<String> = (0..101).map(|n| format!("r{n}@example.com")).collect();
    for (body, message) in [
        (json!({}), "give emails (up to 100) or an SGQL query"),
        (json!({ "query": " " }), "give emails"),
        (json!({ "emails": ["a@b.co"], "query": "x" }), "give emails"),
        (
            json!({ "emails": [" "] }),
            "emails takes 1 to 100 addresses, not 0",
        ),
        (json!({ "emails": many }), "not 101"),
    ] {
        refuses("findContacts", &body, message);
    }
    let mut transport = FakeTransport::answering([(500, "")]);
    let body = json!({ "emails": ["a@b.co"] });
    assert_eq!(
        error_of(call("findContacts", &body, &mut transport)),
        "SendGrid answered 500"
    );
    fails_at_every_step(
        "findContacts",
        &json!({ "query": "x" }),
        &[json!({ "result": [] }).to_string()],
    );
}

fn by_email() -> String {
    json!({ "result": {
        "ada@example.com": { "contact": { "id": CONTACT, "email": "ada@example.com" } },
        "gone@example.com": { "error": "contact not found" },
    } })
    .to_string()
}

#[test]
fn contacts_are_taken_off_a_list_by_email_and_list_name() {
    let mut transport = answering(&[by_email(), lists(), job()]);
    let body = json!({ "emails": ["ada@example.com", "gone@example.com"], "list": "Newsletter" });
    let answer = ok("removeContacts", &body, &mut transport);
    assert_eq!(
        sent(&transport),
        [
            "POST /v3/marketing/contacts/search/emails".to_owned(),
            "GET /v3/marketing/lists?page_size=1000".to_owned(),
            format!("DELETE /v3/marketing/lists/{LIST}/contacts?contact_ids={CONTACT}"),
        ]
    );
    assert_eq!(
        answer,
        json!({
            "jobId": JOB,
            "action": "removedFromList",
            "list": { "id": LIST, "name": "Newsletter" },
            "contactIds": [CONTACT],
            "notFound": ["gone@example.com"],
        })
    );
}

#[test]
fn contacts_are_deleted_by_id() {
    let mut transport = answering(&[job()]);
    let body = json!({ "contactIds": [CONTACT, " ", "b"] });
    let answer = ok("removeContacts", &body, &mut transport);
    assert_eq!(
        sent(&transport),
        [format!("DELETE /v3/marketing/contacts?ids={CONTACT},b")]
    );
    assert_eq!(answer["action"], "deleted");
    assert_eq!(answer["list"], Value::Null);
    let mut transport = answering(&[job()]);
    let body = json!({ "contactIds": [CONTACT], "list": LIST });
    let answer = ok("removeContacts", &body, &mut transport);
    assert_eq!(
        sent(&transport),
        [format!(
            "DELETE /v3/marketing/lists/{LIST}/contacts?contact_ids={CONTACT}"
        )]
    );
    assert_eq!(answer["list"], json!({ "id": LIST, "name": null }));
}

#[test]
fn removing_needs_someone_to_remove() {
    for body in [
        json!({}),
        json!({ "emails": ["a@b.co"], "contactIds": ["x"] }),
    ] {
        refuses(
            "removeContacts",
            &body,
            "give emails or contactIds, one of them",
        );
    }
    let mut transport = FakeTransport::answering([(404, "")]);
    let body = json!({ "emails": ["gone@example.com"] });
    assert_eq!(
        error_of(call("removeContacts", &body, &mut transport)),
        "no contact has any of these emails: gone@example.com"
    );
    refuses(
        "removeContacts",
        &json!({ "contactIds": [" "] }),
        "contactIds are blank",
    );
    let mut transport = answering(&[by_email(), lists()]);
    let body = json!({ "emails": ["ada@example.com"], "list": "Nope" });
    assert_eq!(
        error_of(call("removeContacts", &body, &mut transport)),
        format!("no list \"Nope\"; there is: Newsletter ({LIST}), Customers ({LIST2})")
    );
    let body = json!({ "emails": ["ada@example.com"], "list": "Newsletter" });
    fails_at_every_step("removeContacts", &body, &[by_email(), lists(), job()]);
    fails_at_every_step("removeContacts", &json!({ "contactIds": ["x"] }), &[job()]);
}

#[test]
fn a_contacts_job_is_read() {
    let answer_body = json!({
        "id": JOB, "status": "errored", "job_type": "upsert",
        "results": { "requested_count": 2, "errored_count": 1, "errors_url": "https://x" },
        "started_at": "2026-12-19T03:30:00Z", "finished_at": "2026-12-19T03:30:41Z",
        "_metadata": { "self": "x" },
    });
    let mut transport = answering(&[answer_body.to_string()]);
    let answer = ok(
        "getContactJob",
        &json!({ "jobId": format!(" {JOB} ") }),
        &mut transport,
    );
    assert_eq!(
        sent(&transport),
        [format!("GET /v3/marketing/contacts/imports/{JOB}")]
    );
    assert_eq!(answer["status"], "errored");
    assert!(answer.get("_metadata").is_none());
    refuses(
        "getContactJob",
        &json!({ "jobId": " " }),
        "jobId is the job_id",
    );
    let mut transport = answering(&[json!([1]).to_string()]);
    let answer = call("getContactJob", &json!({ "jobId": "x" }), &mut transport);
    assert!(answer.is_err(), "{answer:?}");
}

#[test]
fn lookups_without_their_list_are_errors_of_the_call() {
    for (include, body) in [
        ("lists", json!({ "results": [] })),
        ("segments", json!({ "result": [] })),
        ("senders", json!({})),
        ("customFields", json!({ "custom_fields": {} })),
    ] {
        let mut transport = answering(&[body.to_string()]);
        let answer = call(
            "getMarketingSetup",
            &json!({ "include": [include] }),
            &mut transport,
        );
        assert!(
            matches!(answer, Err(mesher_sdk::ConnectorError::Upstream(_))),
            "{include}: {answer:?}"
        );
    }
    let mut transport = answering(&[json!({}).to_string()]);
    let body = json!({ "include": ["unsubscribeGroups"] });
    assert!(call("getMarketingSetup", &body, &mut transport).is_err());
}
