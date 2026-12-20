// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! What the read tools answer beyond the worked examples: refusal hints,
//! every filter, paging stops, name lookups and refused parts.

use mesher_connectors_kit::fake::{FakeTransport, response};
use mesher_sdk::http::Response;
use serde_json::{Value, json};

use crate::tests::{call, error_of, fixture, line_of, lookups, ok, page, replaying};

const R1: &str = "018a88f2-c3bf-777b-ac48-f53263563fe0";
const C_ASH: &str = "7a236a57-c9e9-4357-8bf7-587c59fec4f9";

/// Every example response, as one page.
fn responses() -> Value {
    fixture("findResponses", 0, 3)["data"].clone()
}

/// `lookups` then `rest`.
fn after_lookups(rest: impl IntoIterator<Item = Response>) -> FakeTransport {
    let mut answers = lookups();
    answers.extend(rest);
    replaying(&answers)
}

#[test]
fn refusals_quote_nicereply_with_a_hint() {
    let cases = [
        (
            402,
            r#"{"errors":["Payment required."]}"#,
            "Nicereply answered 402: Payment required. The Nicereply account's trial has ended \
             or it is not paid for",
        ),
        (
            404,
            "<!DOCTYPE html><html><title>Not found | Nicereply</title></html>",
            "Nicereply answered 404. Check the id: getAccount and findResponses list them",
        ),
        (
            429,
            "",
            "Nicereply answered 429. Too many requests: wait a minute and retry",
        ),
        (
            500,
            "upstream down",
            "Nicereply answered 500: upstream down",
        ),
        (
            422,
            r#"{"message":"bad"}"#,
            r#"Nicereply answered 422: {"message":"bad"}"#,
        ),
        (
            400,
            r#"{"errors":[{"field":"x"}]}"#,
            r#"Nicereply answered 400: {"field":"x"}"#,
        ),
        (
            409,
            r#"{"errors":["a","b."]}"#,
            "Nicereply answered 409: a; b",
        ),
    ];
    for (status, body, said) in cases {
        let mut transport = FakeTransport::answering([(status, body)]);
        let text = error_of(call("getResponse", &json!({ "id": R1 }), &mut transport));
        assert_eq!(text, said);
    }
}

#[test]
fn find_responses_checks_every_filter() {
    let mut transport = after_lookups([page(&responses(), false)]);
    let got = ok(
        "findResponses",
        &json!({ "maxScore": 4, "tag": "FOLLOW up", "ticketId": " 4498 ", "from": 1_797_000_000 }),
        &mut transport,
    );
    let ids: Vec<&Value> = got["responses"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| &r["id"])
        .collect();
    assert_eq!(ids, [&json!("018a5f20-4e1b-7c3d-8a2f-3c9e5d7b1a42")]);
    assert_eq!(
        line_of(&transport, 3),
        "GET /responses?created_after=2026-12-11T14%3A40%3A00Z&page=1&per_page=100"
    );
    let mut transport = after_lookups([page(&responses(), false)]);
    let got = ok(
        "findResponses",
        &json!({ "customerId": C_ASH, "withComment": false, "survey": "9DF60603-9453-41A2-A938-436FD603820D" }),
        &mut transport,
    );
    assert_eq!(
        got["responses"][0]["id"],
        "018a6c11-0d2e-7b5a-9f1c-2b8d4e6a7c90"
    );
    assert_eq!(got["responses"].as_array().unwrap().len(), 1);
    assert_eq!(
        line_of(&transport, 3),
        "GET /surveys/9df60603-9453-41a2-a938-436fd603820d/responses?page=1&per_page=100"
    );
}

#[test]
fn find_responses_stops_at_ten_pages_or_at_the_limit() {
    let pages = (0..10).map(|_| page(&json!([]), true));
    let mut transport = after_lookups(pages);
    let got = ok(
        "findResponses",
        &json!({ "sentiment": "neutral", "page": 3 }),
        &mut transport,
    );
    assert_eq!(transport.sent.len(), 13);
    assert_eq!(got["nextPage"], 13);
    assert_eq!(got["total"], 999);
    let mut transport = after_lookups([page(&responses(), true)]);
    let got = ok(
        "findResponses",
        &json!({ "limit": 1, "sentiment": "negative" }),
        &mut transport,
    );
    assert_eq!(got["nextPage"], 2);
    assert_eq!(
        got["responses"].as_array().unwrap().len(),
        2,
        "a page's matches are all kept"
    );
}

#[test]
fn names_resolve_to_one_id_or_list_the_choices() {
    let mut transport = replaying(&lookups());
    let text = error_of(call(
        "findResponses",
        &json!({ "agent": "Nobody" }),
        &mut transport,
    ));
    assert_eq!(
        text,
        "no agent is named \"Nobody\"; the agents are: 053c46d9-3fcb-4c25-815a-97d37e3cc80f \
         (Katherine Sutton), c705eac9-7f76-4785-a0c5-8713cfc672ce (Brandon Adams)"
    );
    let twins = json!([
        { "id": "11111111-1111-4111-8111-111111111111", "full_name": "Sam Lee" },
        { "id": "22222222-2222-4222-8222-222222222222", "full_name": "Sam Lee" },
    ]);
    let mut answers = lookups();
    answers[2] = page(&twins, false);
    let mut transport = replaying(&answers);
    let text = error_of(call(
        "findResponses",
        &json!({ "agent": "sam lee" }),
        &mut transport,
    ));
    assert_eq!(
        text,
        "2 agents are named \"sam lee\": 11111111-1111-4111-8111-111111111111 (Sam Lee), \
         22222222-2222-4222-8222-222222222222 (Sam Lee); give the id"
    );
    let mut transport = after_lookups([page(&json!([]), false)]);
    let text = error_of(call(
        "findResponses",
        &json!({ "group": "Ops" }),
        &mut transport,
    ));
    assert_eq!(text, "no group is named \"Ops\"; the groups are: none");
    let group = "39399c5a-c6e2-4654-800a-7241f643ea0b";
    let mut transport = after_lookups([page(&json!([]), false)]);
    let got = ok(
        "findResponses",
        &json!({ "group": group, "agent": null }),
        &mut transport,
    );
    assert_eq!(got["responses"], json!([]));
    assert_eq!(
        line_of(&transport, 3),
        format!("GET /feedback-object-groups/{group}/responses?page=1&per_page=25")
    );
}

#[test]
fn a_summary_reads_at_most_fifty_pages() {
    let pages = (0..50).map(|_| page(&json!([]), true));
    let mut transport = after_lookups(pages);
    let got = ok(
        "getScoreSummary",
        &json!({ "from": "2026-12-01" }),
        &mut transport,
    );
    assert_eq!(transport.sent.len(), 53);
    assert_eq!(got["truncated"], true);
    assert_eq!(got["responses"], 0);
    assert_eq!(got["scales"], json!([]));
}

#[test]
fn a_summary_skips_unknown_questions_and_counts_scores_without_thresholds() {
    let mut answers = lookups();
    answers[1] = response(200, r#"{"data": {"NPS": {"neutral": 7, "positive": 9}}}"#);
    let items = json!([
        { "feedback_object_id": "99999999-9999-4999-8999-999999999999", "answers": [
            { "question_id": "7a9ecf44-dfe1-4f7f-8f99-c612cd815033", "question_type": "SCALE", "scale": { "value": 3 } },
            { "question_id": "00000000-0000-4000-8000-000000000000", "question_type": "SCALE", "scale": { "value": 1 } },
        ] },
        { "answers": [
            { "question_id": "6d04f350-a7c3-4b7e-a6e8-6b129d79933f", "question_type": "SCALE", "scale": { "value": 8 } },
        ] },
    ]);
    answers.push(page(&items, false));
    let mut transport = replaying(&answers);
    let got = ok(
        "getScoreSummary",
        &json!({ "to": 1_797_681_600, "groupBy": "agent" }),
        &mut transport,
    );
    let csat = &got["scales"][0];
    assert_eq!(csat["scale"], "CSAT5");
    assert_eq!(
        (
            csat["answers"].clone(),
            csat["positive"].clone(),
            csat["negative"].clone()
        ),
        (json!(1), json!(0), json!(0))
    );
    assert_eq!(got["scales"][1]["neutral"], 1);
    assert_eq!(got["scales"][1]["score"], 0.0);
    assert_eq!(got["groups"][0]["name"], Value::Null);
    assert_eq!(got["groups"][1]["id"], "");
}

#[test]
fn find_customers_reads_at_most_twenty_pages() {
    let pages: Vec<Response> = (0..20)
        .map(|_| page(&json!([{ "full_name": "Mia" }]), true))
        .collect();
    let mut transport = replaying(&pages);
    let got = ok("findCustomers", &json!({ "query": "zz" }), &mut transport);
    assert_eq!(transport.sent.len(), 20);
    assert_eq!(got["truncated"], true);
    assert_eq!(got["scanned"], 20);
    let mut transport = replaying(&[
        page(&json!([{ "email": "mia@example.com" }]), true),
        page(&json!([]), false),
    ]);
    let got = ok("findCustomers", &json!({ "query": "MIA" }), &mut transport);
    assert_eq!(got["truncated"], false);
    assert_eq!(got["customers"][0]["email"], "mia@example.com");
}

#[test]
fn get_response_puts_refused_parts_under_errors() {
    let mut answers = vec![response(
        200,
        &json!({ "data": fixture("getResponse", 0, 0)["data"] }).to_string(),
    )];
    answers.extend(lookups());
    for _ in 0..4 {
        answers.push(response(403, r#"{"errors":["Forbidden."]}"#));
    }
    let mut transport = replaying(&answers);
    let got = ok("getResponse", &json!({ "id": R1 }), &mut transport);
    let errors = got["errors"].as_object().unwrap();
    let keys: Vec<&String> = errors.keys().collect();
    assert_eq!(keys, ["survey", "customer", "issueStatus", "ticketLink"]);
    assert_eq!(errors["ticketLink"], "Nicereply answered 403: Forbidden");
}

#[test]
fn get_account_names_refused_and_cut_parts() {
    let refused = response(403, r#"{"errors":["Forbidden."]}"#);
    let surveys = page(&fixture("getAccount", 0, 0)["data"], false);
    let mut transport = replaying(&[refused.clone(), surveys, refused]);
    let got = ok(
        "getAccount",
        &json!({ "include": ["ratingValues", "surveys"] }),
        &mut transport,
    );
    let keys: Vec<&String> = got["errors"].as_object().unwrap().keys().collect();
    assert_eq!(keys, ["ratingValues", "questions"]);
    assert_eq!(got["surveys"][0]["questions"][0]["question"], Value::Null);
    let pages: Vec<Response> = (0..10)
        .map(|_| page(&json!([{ "id": "t", "name": "x" }]), true))
        .collect();
    let mut transport = replaying(&pages);
    let got = ok(
        "getAccount",
        &json!({ "include": ["tags"] }),
        &mut transport,
    );
    assert_eq!(got["truncated"], json!(["tags"]));
    assert_eq!(got["tags"].as_array().unwrap().len(), 10);
}

#[test]
fn sentiments_and_iso_times_filter_and_survey_names_are_read_once() {
    for (sentiment, ids) in [
        (
            "positive",
            vec![
                "018a74fb-2c6d-7a77-a5cd-fa437b657974",
                "018a6c11-0d2e-7b5a-9f1c-2b8d4e6a7c90",
                "018a5f20-4e1b-7c3d-8a2f-3c9e5d7b1a42",
            ],
        ),
        ("neutral", vec![]),
    ] {
        let mut transport = after_lookups([page(&responses(), false)]);
        let input = json!({ "sentiment": sentiment, "to": "2026-12-19T09:30:00+01:00" });
        let got = ok("findResponses", &input, &mut transport);
        let found: Vec<&str> = got["responses"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| r["id"].as_str().unwrap())
            .collect();
        assert_eq!(found, ids, "{sentiment}");
        assert_eq!(
            line_of(&transport, 3),
            "GET /responses?created_before=2026-12-19T08%3A30%3A00Z&page=1&per_page=100"
        );
    }
    let surveys = page(&fixture("getAccount", 0, 0)["data"], false);
    let mut transport = after_lookups([surveys, page(&responses(), false)]);
    let got = ok(
        "getScoreSummary",
        &json!({ "survey": "quarterly nps", "groupBy": "survey" }),
        &mut transport,
    );
    assert_eq!(transport.sent.len(), 5, "the surveys are read once");
    assert_eq!(got["groups"][0]["name"], "Help Desk survey");
}
