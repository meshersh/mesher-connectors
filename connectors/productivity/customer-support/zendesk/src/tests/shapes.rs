// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! Paths the worked examples do not take: other answer shapes, refusals
//! and the less common inputs.

use mesher_connectors_kit::fake::{FakeSettings, FakeTransport, response};
use mesher_sdk::http::Response;
use serde_json::{Value, json};

use super::{answering, call, call_with, error_of, example_answers, line_of, ok};
use crate::{iso, refusal};

/// What Zendesk's refusal of `body` with `status` reads as.
fn refused_as(status: u16, headers: &[(&str, &str)], body: &str) -> String {
    refusal(&Response {
        status,
        headers: headers
            .iter()
            .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
            .collect(),
        body: body.as_bytes().to_vec(),
    })
}

#[test]
fn refusals_quote_every_error_shape() {
    let cases = [
        (
            404,
            r#"{"error":{"title":"No help desk at nope.zendesk.com","message":"There is no help desk configured at this address."}}"#,
            "Zendesk answered 404: No help desk at nope.zendesk.com: There is no help desk configured at this address",
        ),
        (
            422,
            r#"{"error":"RecordInvalid","description":"Record validation errors","details":{"requester":[{"description":"Requester: Email is invalid","error":"InvalidValue"}],"base":[{"description":"Subject: cannot be blank"}]}}"#,
            "Zendesk answered 422: RecordInvalid: Record validation errors (Requester: Email is invalid; Subject: cannot be blank)",
        ),
        (
            400,
            r#"{"errors":[{"code":"QueryError","title":"Invalid type:sample_type"},{"title":"Second"}]}"#,
            "Zendesk answered 400: QueryError: Invalid type:sample_type: Second",
        ),
        (
            500,
            "upstream timed out",
            "Zendesk answered 500: upstream timed out",
        ),
        (502, "", "Zendesk answered 502"),
        (
            403,
            r#"{"message":"You do not have access to this api"}"#,
            "Zendesk answered 403: You do not have access to this api. The agent's role does not allow this",
        ),
        (
            409,
            r#"{"other": 1}"#,
            r#"Zendesk answered 409: {"other": 1}"#,
        ),
        (
            403,
            r#"{"error":"Forbidden","description":"You do not have access to this page."}"#,
            "Zendesk answered 403: Forbidden: You do not have access to this page. The agent's role does not allow this",
        ),
    ];
    for (status, body, want) in cases {
        assert_eq!(refused_as(status, &[], body), want);
    }
    let unknown = refused_as(
        401,
        &[],
        r#"{"errors":[{"code":"user identity not found","title":"UserIdentityNotFound"}]}"#,
    );
    assert!(
        unknown.starts_with(
            "Zendesk answered 401: user identity not found: UserIdentityNotFound. The email"
        ),
        "{unknown}"
    );
    let unauthorized = refused_as(401, &[], r#"{"error":"Couldn't authenticate you"}"#);
    assert!(
        unauthorized.starts_with(
            "Zendesk answered 401: Couldn't authenticate you. The email or API token was refused"
        ),
        "{unauthorized}"
    );
    assert!(unauthorized.contains("https://support.zendesk.com/hc/en-us/articles/4408889192858"));
    assert_eq!(
        refused_as(429, &[("retry-after", "37")], "Rate limit exceeded"),
        "Zendesk answered 429: Rate limit exceeded. Too many requests: wait 37 (seconds) and retry"
    );
    assert_eq!(
        refused_as(429, &[("x-other", "1")], ""),
        "Zendesk answered 429. Too many requests: wait a minute (seconds) and retry"
    );
}

#[test]
fn the_subdomain_can_be_given_as_a_host_or_a_url_and_the_base_url_wins() {
    for given in [
        "Acme",
        "acme.zendesk.com",
        "https://acme.zendesk.com/agent/tickets/1",
    ] {
        let settings = FakeSettings::new([("subdomain", given)]);
        let mut transport = answering(&[(200, json!({ "ticket": {"id": 1}, "users": [] }))]);
        call_with(
            "getTicket",
            &json!({ "ticketId": 1, "comments": 0 }),
            &mut transport,
            &settings,
        )
        .unwrap();
        assert_eq!(
            transport.sent[0].url,
            "https://acme.zendesk.com/api/v2/tickets/1?include=users,groups,organizations"
        );
    }
    let settings = FakeSettings::new([("base_url", "https://sandbox.example.zendesk.com/")]);
    let mut transport = answering(&[(200, json!({ "ticket": {"id": 1} }))]);
    call_with(
        "getTicket",
        &json!({ "ticketId": 1, "comments": 0 }),
        &mut transport,
        &settings,
    )
    .unwrap();
    assert!(
        transport.sent[0]
            .url
            .starts_with("https://sandbox.example.zendesk.com/api/v2/tickets/1"),
        "{}",
        transport.sent[0].url
    );
}

#[test]
fn search_takes_every_filter_and_answers_no_tickets_without_naming_anyone() {
    let mut transport =
        answering(&[(200, json!({ "results": [], "count": 0, "next_page": null }))]);
    let got = ok(
        "findTickets",
        &json!({
            "status": "open", "priority": "urgent", "organization": "Northwind \"Traders\"",
            "assignee": "none", "tags": ["vip", "sso"], "updatedSince": "4hours",
            "createdSince": "2026-12-01T09:00:00Z", "sortBy": "relevance", "page": 3, "limit": 10
        }),
        &mut transport,
    );
    assert_eq!(got, json!({ "count": 0, "tickets": [], "nextPage": null }));
    assert_eq!(
        line_of(&transport, 0),
        "GET /api/v2/search?query=type%3Aticket%20status%3Aopen%20priority%3Aurgent%20assignee%3Anone%20organization%3A%22Northwind%20Traders%22%20tags%3Avip%20tags%3Asso%20created%3E%3D2026-12-01T09%3A00%3A00Z%20updated%3E4hours&per_page=10&page=3"
    );
}

#[test]
fn a_view_is_found_by_id_digits_or_the_only_match_and_names_choices_otherwise() {
    let tickets = json!({ "tickets": [], "count": 0, "next_page": null });
    for view in [json!(360012), json!(" 360012 ")] {
        let mut transport = answering(&[(200, tickets.clone())]);
        ok("findTickets", &json!({ "view": view }), &mut transport);
        assert_eq!(
            line_of(&transport, 0),
            "GET /api/v2/views/360012/tickets?per_page=25&page=1"
        );
    }
    let only = json!({ "views": [{ "id": 360013, "title": "Billing - EMEA" }] });
    let mut transport = answering(&[(200, only), (200, tickets)]);
    ok("findTickets", &json!({ "view": "billing" }), &mut transport);
    assert_eq!(
        line_of(&transport, 1),
        "GET /api/v2/views/360013/tickets?per_page=25&page=1"
    );
    let mut transport = answering(&[(200, json!({ "views": [] }))]);
    let text = error_of(call(
        "findTickets",
        &json!({ "view": "nope" }),
        &mut transport,
    ));
    assert_eq!(
        text,
        "no view is titled like \"nope\": check the name, or give its id"
    );
    let several = json!({ "views": [
        { "id": 1, "title": "Billing - EMEA" }, { "id": 2, "title": "Billing - US" }
    ] });
    let mut transport = answering(&[(200, several)]);
    let text = error_of(call(
        "findTickets",
        &json!({ "view": "billing" }),
        &mut transport,
    ));
    assert_eq!(
        text,
        "several views match \"billing\": 1 (Billing - EMEA), 2 (Billing - US); give one's id"
    );
}

#[test]
fn a_ticket_reads_with_default_comments_and_odd_shapes() {
    let ticket = json!({
        "ticket": { "id": 7, "requester_id": 5, "assignee_id": null, "group_id": null,
                    "organization_id": 9, "custom_fields": [], "via": {"channel": "api"} },
        "users": [{ "name": "no id" }],
        "organizations": [{ "id": 8, "name": "Other" }]
    });
    let comments = json!({
        "comments": [{ "id": 1, "author_id": 5, "body": "<p>hi</p>", "public": true }],
        "next_page": null
    });
    let mut transport = answering(&[(200, ticket), (200, comments)]);
    let got = ok("getTicket", &json!({ "ticketId": 7 }), &mut transport);
    assert_eq!(
        line_of(&transport, 1),
        "GET /api/v2/tickets/7/comments?sort_order=desc&per_page=20&include=users"
    );
    assert_eq!(got["ticket"]["groupName"], Value::Null);
    assert_eq!(got["ticket"]["organizationName"], Value::Null);
    assert_eq!(got["ticket"]["requester"], json!({ "id": 5 }));
    assert_eq!(got["comments"][0]["body"], "<p>hi</p>");
    assert_eq!(got["comments"][0]["attachments"], json!([]));
    assert_eq!(got["moreComments"], false);
}

#[test]
fn a_ticket_for_an_existing_requester_takes_only_the_email() {
    let created = json!({ "ticket": { "id": 9, "requester_id": 5, "status": "open" } });
    let mut transport = answering(&[(201, created)]);
    ok(
        "createTicket",
        &json!({
            "subject": " Hello ", "body": "b", "requesterEmail": "a@b.example",
            "status": "open", "customFields": [{ "id": 1, "value": "x" }], "externalId": "crm-1"
        }),
        &mut transport,
    );
    assert_eq!(
        transport.body(0),
        json!({ "ticket": {
            "subject": "Hello", "comment": { "body": "b", "public": true },
            "requester": "a@b.example", "status": "open",
            "custom_fields": [{ "id": 1, "value": "x" }], "external_id": "crm-1"
        } })
    );
}

#[test]
fn a_macro_by_id_is_applied_under_the_changes_given() {
    let applied = json!({ "result": { "ticket": {
        "assignee_id": 77, "status": "pending",
        "custom_fields": [{ "id": 1, "value": "a" }, { "id": 2, "value": "b" }],
        "comment": { "html_body": "<p>Hi</p>", "public": true, "scoped_body": [] }
    } } });
    let saved = json!({ "ticket": { "id": 4, "status": "open", "requester_id": 5 } });
    let mut transport = answering(&[(200, applied), (200, saved)]);
    let got = ok(
        "updateTicket",
        &json!({
            "ticketId": 4, "macro": 31, "status": "open", "assigneeEmail": "tom@acme-support.com",
            "customFields": [{ "id": 2, "value": "c" }], "subject": "New subject",
            "groupId": 301, "tags": ["x"], "dueAt": "2026-12-30T12:00:00+01:00"
        }),
        &mut transport,
    );
    assert_eq!(
        line_of(&transport, 0),
        "GET /api/v2/tickets/4/macros/31/apply"
    );
    assert_eq!(
        transport.body(1),
        json!({ "ticket": {
            "status": "open", "custom_fields": [{ "id": 1, "value": "a" }, { "id": 2, "value": "c" }],
            "comment": { "html_body": "<p>Hi</p>", "public": true }, "macro_id": 31,
            "subject": "New subject", "assignee_email": "tom@acme-support.com", "group_id": 301,
            "tags": ["x"], "due_at": "2026-12-30T11:00:00Z"
        } })
    );
    assert_eq!(got["macro"], json!({ "id": 31 }));
    assert_eq!(
        got["comment"],
        json!({ "public": true, "body": "<p>Hi</p>" })
    );
}

#[test]
fn tags_are_edited_on_the_ticket_as_read_and_fields_set_without_a_macro() {
    let current = json!({ "ticket": { "tags": ["a", "b"], "updated_at": "2026-12-18T10:00:00Z" } });
    let changed = json!({ "result": { "ticket": { "fields": [{ "id": 3, "value": "m" }] } } });
    let saved = json!({ "ticket": { "id": 4 } });
    let mut transport = answering(&[(200, changed), (200, current), (200, saved)]);
    let got = ok(
        "updateTicket",
        &json!({ "ticketId": 4, "macro": "12", "addTags": ["c", "a"], "removeTags": ["b"],
                 "customFields": [{ "id": 5, "value": true }] }),
        &mut transport,
    );
    assert_eq!(
        transport.body(2),
        json!({ "ticket": {
            "custom_fields": [{ "id": 3, "value": "m" }, { "id": 5, "value": true }],
            "macro_id": 12, "tags": ["a", "c"], "safe_update": true,
            "updated_stamp": "2026-12-18T10:00:00Z"
        } })
    );
    assert_eq!(got.get("comment"), None);
    let saved = json!({ "ticket": { "id": 4 } });
    let mut transport = answering(&[(200, saved)]);
    ok(
        "updateTicket",
        &json!({ "ticketId": 4, "customFields": [{ "id": 5, "value": 1 }] }),
        &mut transport,
    );
    assert_eq!(
        transport.body(0),
        json!({ "ticket": { "custom_fields": [{ "id": 5, "value": 1 }] } })
    );
}

#[test]
fn a_macro_name_that_matches_nothing_names_the_problem() {
    let mut transport = answering(&[(200, json!({ "macros": [] }))]);
    let text = error_of(call(
        "updateTicket",
        &json!({ "ticketId": 4, "macro": "Nope" }),
        &mut transport,
    ));
    assert_eq!(
        text,
        "no macro is titled like \"Nope\": check the name, or give its id"
    );
    let applied = json!({ "result": { "ticket": { "status": "solved" } } });
    let mut transport = answering(&[(200, applied), (200, json!({ "ticket": { "id": 4 } }))]);
    ok(
        "updateTicket",
        &json!({ "ticketId": 4, "macro": 9, "reply": "Done" }),
        &mut transport,
    );
    assert_eq!(
        transport.body(1),
        json!({ "ticket": {
            "status": "solved", "macro_id": 9, "comment": { "body": "Done", "public": true }
        } })
    );
}

#[test]
fn users_are_found_by_external_id_and_saved_by_it() {
    let found =
        json!({ "users": [{ "id": 1, "name": "A", "role": "end-user", "organization_id": 3 }] });
    let mut transport = answering(&[(200, found)]);
    let got = ok(
        "findUsers",
        &json!({ "externalId": "crm 1" }),
        &mut transport,
    );
    assert_eq!(
        line_of(&transport, 0),
        "GET /api/v2/users/search?external_id=crm%201&include=organizations"
    );
    assert_eq!(got["count"], 1);
    assert_eq!(got["users"][0]["organization"], json!({ "id": 3 }));
    let mut transport = answering(&[(200, json!({ "users": [] }))]);
    ok("findUsers", &json!({ "role": "admin" }), &mut transport);
    assert_eq!(
        line_of(&transport, 0),
        "GET /api/v2/users/search?query=role%3Aadmin&per_page=25&page=1&include=organizations"
    );
    let saved = json!({ "user": { "id": 1, "name": "A", "role": "agent" } });
    let mut transport = answering(&[(200, saved)]);
    let got = ok(
        "saveUser",
        &json!({ "externalId": "crm-1", "role": "agent", "details": "Floor 2" }),
        &mut transport,
    );
    assert_eq!(got["created"], false);
    assert_eq!(
        transport.body(0),
        json!({ "user": { "external_id": "crm-1", "role": "agent", "details": "Floor 2" } })
    );
}

#[test]
fn organizations_are_found_by_ids_and_external_id() {
    let found = json!({ "organizations": [{ "id": 1, "name": "A" }] });
    let mut transport = answering(&[(200, found.clone())]);
    let got = ok(
        "findOrganizations",
        &json!({ "ids": [1, 2] }),
        &mut transport,
    );
    assert_eq!(
        line_of(&transport, 0),
        "GET /api/v2/organizations/show_many?ids=1,2"
    );
    assert_eq!(got["count"], 1);
    let mut transport = answering(&[(200, found)]);
    ok(
        "findOrganizations",
        &json!({ "externalId": "acct-1187" }),
        &mut transport,
    );
    assert_eq!(
        line_of(&transport, 0),
        "GET /api/v2/organizations/search?external_id=acct-1187"
    );
}

#[test]
fn articles_are_found_by_category_and_section() {
    let mut transport = answering(&[(200, json!({ "results": [], "count": 0 }))]);
    ok(
        "searchArticles",
        &json!({ "categoryId": 360001, "sectionId": 360009, "limit": 5 }),
        &mut transport,
    );
    assert_eq!(
        line_of(&transport, 0),
        "GET /api/v2/help_center/articles/search?category=360001&section=360009&per_page=5&page=1"
    );
}

#[test]
fn agent_activity_comes_without_group_filters_and_missing_sections_are_empty() {
    let mut transport = answering(&[
        (200, json!({})),
        (200, json!({})),
        (200, json!({})),
        (200, json!({ "agents_activity": [] })),
    ]);
    let got = ok("getTalkStats", &json!({ "agents": true }), &mut transport);
    assert_eq!(
        got,
        json!({ "queue": {}, "account": {}, "agents": {}, "agentActivity": [] })
    );
    assert_eq!(
        line_of(&transport, 3),
        "GET /api/v2/channels/voice/stats/agents_activity"
    );
}

#[test]
fn calls_are_filtered_by_outcome_agent_and_ticket() {
    let answers = example_answers("findCalls", 0);
    for (filter, ids) in [
        (
            json!({ "completionStatus": "abandoned_in_queue" }),
            vec![70219],
        ),
        (json!({ "agentId": 9003 }), vec![70218]),
        (json!({ "ticketId": 4812 }), vec![70217]),
    ] {
        let mut input = json!({ "since": "1797552000" });
        input
            .as_object_mut()
            .unwrap()
            .extend(filter.as_object().unwrap().clone());
        let mut transport = answering(&answers);
        let got = ok("findCalls", &input, &mut transport);
        let found: Vec<u64> = got["calls"]
            .as_array()
            .unwrap()
            .iter()
            .map(|call| call["id"].as_u64().unwrap())
            .collect();
        assert_eq!(found, ids, "{input}");
        assert_eq!(got["nextSince"], "2026-12-18T11:23:20Z");
    }
    let mut transport = answering(&[(200, json!({ "calls": [] }))]);
    let got = ok(
        "findCalls",
        &json!({ "since": "2026-12-18T00:00:00Z" }),
        &mut transport,
    );
    assert_eq!(
        got,
        json!({ "calls": [], "nextSince": "2026-12-18T00:00:00Z", "truncated": false })
    );
}

#[test]
fn times_print_as_utc() {
    assert_eq!(iso(0), "1970-01-01T00:00:00Z");
    assert_eq!(iso(1_797_612_127), "2026-12-18T16:42:07Z");
    assert_eq!(iso(-1), "1969-12-31T23:59:59Z");
}

#[test]
fn a_blank_answer_cannot_be_read() {
    let mut transport = FakeTransport::new([Ok(response(204, ""))]);
    let answer = call("getTalkStats", &json!({}), &mut transport);
    assert!(answer.is_err(), "{answer:?}");
}
