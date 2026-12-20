// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! What each tool sends for the inputs the examples leave out, and how
//! it answers what Freshservice sends back.

use mesher_connectors_kit::fake::{FakeTransport, response};
use serde_json::{Value, json};

use super::{answer_of, answering, call, error_of, line_of, ok};

/// The `n`th request line with its query decoded.
fn decoded(transport: &FakeTransport, n: usize) -> String {
    let line = line_of(transport, n);
    let bytes = line.as_bytes();
    let mut out = Vec::new();
    let mut at = 0;
    while at < bytes.len() {
        if bytes[at] == b'%' {
            let hex = std::str::from_utf8(&bytes[at + 1..at + 3]).unwrap();
            out.push(u8::from_str_radix(hex, 16).unwrap());
            at += 3;
        } else {
            out.push(bytes[at]);
            at += 1;
        }
    }
    String::from_utf8(out).unwrap()
}

fn sam() -> Value {
    json!({ "id": 101, "first_name": "Sam", "last_name": "Lee", "email": "sam.lee@acme.com" })
}

fn groups() -> Value {
    json!({ "groups": [
        { "id": 201, "name": "Network Team" },
        { "id": 202, "name": "Service Desk" },
        { "id": 203, "name": "Service Desk Berlin" },
    ] })
}

#[test]
fn find_tickets_sends_every_filter_and_names_a_custom_status() {
    let mut transport = answering(&[
        (200, json!({ "agents": [sam()] })),
        (
            200,
            json!({ "tickets": [{ "id": 7, "status": 6 }, {}], "total": 45 }),
        ),
    ]);
    let out = ok(
        "findTickets",
        &json!({
            "status": 6, "priority": "urgent", "urgency": "high", "impact": 1,
            "agent": "sam.lee@acme.com", "group": "202", "requester": 301,
            "tags": ["vpn", "remote"], "createdSince": "2026-12-01",
            "updatedSince": "yesterday", "dueBefore": "today",
            "query": " office_location:'Berlin' ", "workspace": 3, "page": 2,
        }),
        &mut transport,
    );
    assert_eq!(
        decoded(&transport, 0),
        "GET /api/v2/agents?email=sam.lee@acme.com"
    );
    assert_eq!(
        decoded(&transport, 1),
        "GET /api/v2/tickets/filter?query=\"group_id:202 AND agent_id:101 AND status:6 AND \
         priority:4 AND urgency:3 AND impact:1 AND requester_id:301 AND (tag:'vpn' OR \
         tag:'remote') AND created_at:>'2026-12-01' AND updated_at:>'2026-12-19' AND \
         due_by:<'2026-12-20' AND (office_location:'Berlin')\"&workspace_id=3&page=2"
    );
    assert_eq!(out["tickets"][0]["status"], "6");
    assert_eq!(out["tickets"][1]["url"], Value::Null);
    assert_eq!(out["nextPage"], Value::Null);
}

#[test]
fn find_tickets_takes_none_for_unassigned() {
    let mut transport = answering(&[(200, json!({ "tickets": [], "total": 0 }))]);
    ok(
        "findTickets",
        &json!({ "agent": "none", "group": "None" }),
        &mut transport,
    );
    assert_eq!(
        decoded(&transport, 0),
        "GET /api/v2/tickets/filter?query=\"group_id:null AND agent_id:null\"&page=1"
    );
    let mut transport = answering(&[(200, json!({ "tickets": [], "total": 0 }))]);
    ok("findTickets", &json!({ "agent": 101 }), &mut transport);
    assert_eq!(
        decoded(&transport, 0),
        "GET /api/v2/tickets/filter?query=\"agent_id:101\"&page=1"
    );
}

#[test]
fn find_tickets_lists_a_view_since_a_day() {
    let mut transport = answering(&[(200, json!({ "tickets": [] }))]);
    let out = ok(
        "findTickets",
        &json!({ "view": "watching", "updatedSince": "2026-12-01", "workspace": 0 }),
        &mut transport,
    );
    assert_eq!(
        decoded(&transport, 0),
        "GET /api/v2/tickets?filter=watching&updated_since=2026-12-01&workspace_id=0&per_page=30&page=1"
    );
    assert_eq!(
        out,
        json!({ "total": null, "tickets": [], "nextPage": null })
    );
}

#[test]
fn a_name_that_matches_several_or_none_answers_the_choices() {
    let several =
        json!({ "agents": [sam(), { "id": 104, "first_name": "Sam", "last_name": "Leeds" }] });
    let mut transport = answering(&[(200, several)]);
    let text = error_of(call(
        "findTickets",
        &json!({ "agent": "Sam" }),
        &mut transport,
    ));
    assert_eq!(
        text,
        "several agents match \"Sam\": 101 (Sam Lee), 104 (Sam Leeds); give one's id"
    );
    let mut transport = answering(&[(200, json!({ "agents": [] }))]);
    let text = error_of(call(
        "findTickets",
        &json!({ "agent": "x@y.z" }),
        &mut transport,
    ));
    assert_eq!(
        text,
        "no agent with that email is named like \"x@y.z\": check the name, or give its id"
    );
    let mut transport = answering(&[(200, groups())]);
    let text = error_of(call(
        "findChanges",
        &json!({ "group": "desk" }),
        &mut transport,
    ));
    assert!(
        text.starts_with("several groups match \"desk\": 202 (Service Desk), 203"),
        "{text}"
    );
    let mut transport = FakeTransport::default();
    let long = "x".repeat(600);
    let message = super::invalid_of(call(
        "updateTicket",
        &json!({ "id": 1, "agent": long }),
        &mut transport,
    ));
    assert!(message.starts_with("the agent filter is"), "{message}");
}

#[test]
fn create_ticket_finds_the_group_and_sends_html_as_it_is() {
    let mut transport = answering(&[
        (200, groups()),
        (
            201,
            json!({ "ticket": { "id": 9, "status": 3, "description": "<p>Hi</p>" } }),
        ),
    ]);
    let out = ok(
        "createTicket",
        &json!({
            "subject": "Printer", "description": "<p>Hi</p>", "phone": "+1 555 0100",
            "name": "Ana", "group": "Service Desk", "department": 401, "ccEmails": ["b@c.d"],
            "workspace": 3, "status": "pending", "source": "phone", "itemCategory": "Ink",
        }),
        &mut transport,
    );
    assert_eq!(line_of(&transport, 0), "GET /api/v2/groups?per_page=100");
    assert_eq!(
        transport.body(1),
        json!({
            "subject": "Printer", "description": "<p>Hi</p>", "phone": "+1 555 0100",
            "name": "Ana", "source": 3, "status": 3, "priority": 1, "department_id": 401,
            "item_category": "Ink", "group_id": 202, "cc_emails": ["b@c.d"], "workspace_id": 3,
        })
    );
    assert_eq!(out["status"], "pending");
}

#[test]
fn update_ticket_replaces_the_tags_and_copies_the_reply() {
    let mut transport = answering(&[
        (200, json!({ "ticket": { "id": 4, "subject": "New" } })),
        (
            201,
            json!({ "conversation": { "id": 5, "body": "<b>Done</b>" } }),
        ),
    ]);
    let out = ok(
        "updateTicket",
        &json!({
            "id": 4, "subject": " New ", "tags": ["a"], "group": "none", "department": 2,
            "reply": "<b>Done</b>", "replyCc": ["c@d.e"], "replyBcc": ["f@g.h"],
        }),
        &mut transport,
    );
    assert_eq!(
        transport.body(0),
        json!({ "department_id": 2, "subject": "New", "tags": ["a"], "group_id": null })
    );
    assert_eq!(
        transport.body(1),
        json!({ "body": "<b>Done</b>", "cc_emails": ["c@d.e"], "bcc_emails": ["f@g.h"] })
    );
    assert_eq!(out["reply"]["body"], "Done");
    assert_eq!(out["note"], Value::Null);
}

#[test]
fn update_ticket_removes_tags_and_adds_a_public_note() {
    let mut transport = answering(&[
        (200, json!({ "ticket": { "tags": ["VPN", "remote"] } })),
        (200, json!({ "ticket": { "id": 4 } })),
        (
            201,
            json!({ "conversation": { "id": 6, "private": false } }),
        ),
    ]);
    ok(
        "updateTicket",
        &json!({
            "id": 4, "removeTags": ["vpn"], "addTags": ["Remote", "wifi"], "note": "Seen",
            "notePublic": true, "notifyEmails": ["sam.lee@acme.com"],
        }),
        &mut transport,
    );
    assert_eq!(transport.body(1), json!({ "tags": ["remote", "wifi"] }));
    assert_eq!(
        transport.body(2),
        json!({ "body": "Seen", "private": false, "notify_emails": ["sam.lee@acme.com"] })
    );
}

#[test]
fn update_ticket_with_only_a_note_changes_no_field() {
    let mut transport = answering(&[(201, json!({ "conversation": { "id": 6 } }))]);
    let out = ok(
        "updateTicket",
        &json!({ "id": 4, "note": "a < b" }),
        &mut transport,
    );
    assert_eq!(line_of(&transport, 0), "POST /api/v2/tickets/4/notes");
    assert_eq!(
        transport.body(0),
        json!({ "body": "a &lt; b", "private": true })
    );
    assert_eq!(out["ticket"], Value::Null);
}

#[test]
fn catalog_lists_every_item_or_a_category_by_id_and_reads_bundles() {
    let mut transport = answering(&[(200, json!({ "service_items": [] }))]);
    let out = ok("findCatalogItems", &json!({}), &mut transport);
    assert_eq!(
        line_of(&transport, 0),
        "GET /api/v2/service_catalog/items?per_page=30&page=1"
    );
    assert_eq!(out, json!({ "items": [], "nextPage": null }));
    let mut transport = answering(&[(200, json!({ "service_items": [] }))]);
    ok(
        "findCatalogItems",
        &json!({ "category": 7, "workspace": 3 }),
        &mut transport,
    );
    assert_eq!(
        line_of(&transport, 0),
        "GET /api/v2/service_catalog/items?category_id=7&workspace_id=3&per_page=30&page=1"
    );
    let bundle = json!({ "service_item": { "display_id": 20, "name": "Starter kit", "child_items": [{ "display_id": 12, "name": "MacBook Pro 14" }] } });
    let mut transport = answering(&[(200, bundle)]);
    let out = ok("findCatalogItems", &json!({ "id": 20 }), &mut transport);
    assert_eq!(
        out["items"][0]["childItems"],
        json!([{ "displayId": 12, "name": "MacBook Pro 14" }])
    );
    let categories = json!({ "service_categories": [{ "id": 1, "name": "Software" }, { "id": 2, "name": "Software licenses" }, { "id": 3, "name": "Hardware" }] });
    let mut transport = answering(&[(200, categories)]);
    let text = error_of(call(
        "findCatalogItems",
        &json!({ "category": "soft", "workspace": 3 }),
        &mut transport,
    ));
    assert_eq!(
        line_of(&transport, 0),
        "GET /api/v2/service_catalog/categories?workspace_id=3"
    );
    assert!(
        text.starts_with("several catalog categorys match"),
        "{text}"
    );
}

#[test]
fn request_catalog_item_names_no_item_it_cannot_find() {
    let mut transport = answering(&[(200, json!({ "service_items": [] }))]);
    let text = error_of(call(
        "requestCatalogItem",
        &json!({ "item": "Unicorn", "workspace": 3 }),
        &mut transport,
    ));
    assert_eq!(
        line_of(&transport, 0),
        "GET /api/v2/service_catalog/items/search?search_term=Unicorn&workspace_id=3"
    );
    assert_eq!(
        text,
        "no catalog item is named like \"Unicorn\": check the name, or give its id"
    );
}

#[test]
fn find_changes_lists_a_view_or_filters_by_people() {
    let mut transport = answering(&[(200, json!({ "changes": [] }))]);
    ok("findChanges", &json!({}), &mut transport);
    assert_eq!(
        line_of(&transport, 0),
        "GET /api/v2/changes?per_page=30&page=1"
    );
    let mut transport = answering(&[(200, json!({ "changes": [] }))]);
    ok(
        "findChanges",
        &json!({ "view": "my_open", "updatedSince": "7daysAgo", "workspace": 3, "limit": 5 }),
        &mut transport,
    );
    assert_eq!(
        line_of(&transport, 0),
        "GET /api/v2/changes?view=my_open&updated_since=2026-12-13&workspace_id=3&per_page=5&page=1"
    );
    let mut transport = answering(&[(200, groups()), (200, json!({ "changes": [] }))]);
    ok(
        "findChanges",
        &json!({ "agent": 101, "group": "Network", "requester": 301, "updatedSince": "today", "query": "planned_start_date:>'2027-01-01'" }),
        &mut transport,
    );
    assert_eq!(
        decoded(&transport, 1),
        "GET /api/v2/changes?query=\"group_id:201 AND agent_id:101 AND requester_id:301 AND \
         updated_at:>'2026-12-20' AND (planned_start_date:>'2027-01-01')\"&page=1"
    );
}

#[test]
fn find_changes_reads_a_problem_with_its_analysis() {
    let problem = json!({ "problem": { "id": 9, "status": 1, "description": "<p>Drops</p>", "analysis_fields": { "problem_cause": { "description": "MTU" } } } });
    let mut transport = answering(&[(200, problem)]);
    let out = ok(
        "findChanges",
        &json!({ "kind": "problem", "id": 9 }),
        &mut transport,
    );
    assert_eq!(line_of(&transport, 0), "GET /api/v2/problems/9");
    let record = &out["records"][0];
    assert_eq!(record["description"], "Drops");
    assert_eq!(record["analysis"]["problem_cause"]["description"], "MTU");
    assert_eq!(
        record["url"],
        "https://acme.freshservice.com/itil/problems/9"
    );
}

#[test]
fn find_assets_filters_by_type_place_and_workspace() {
    let mut transport = answering(&[(200, json!({ "assets": [] }))]);
    ok(
        "findAssets",
        &json!({ "assetType": 611, "department": 401, "location": 501, "user": 301, "workspace": 2 }),
        &mut transport,
    );
    assert_eq!(
        decoded(&transport, 0),
        "GET /api/v2/assets?filter=\"user_id:301 AND asset_type_id:611 AND department_id:401 AND \
         location_id:501 AND workspace_id:2\"&page=1"
    );
    let mut transport = answering(&[(200, json!({ "assets": [] }))]);
    ok(
        "findAssets",
        &json!({ "name": "mac", "workspace": 2 }),
        &mut transport,
    );
    assert_eq!(
        decoded(&transport, 0),
        "GET /api/v2/assets?search=\"name:'mac'\"&workspace_id=2&page=1"
    );
}

#[test]
fn find_assets_names_no_user_it_cannot_find() {
    let mut transport = answering(&[
        (200, json!({ "requesters": [] })),
        (200, json!({ "agents": [] })),
    ]);
    let text = error_of(call(
        "findAssets",
        &json!({ "user": "x@y.z" }),
        &mut transport,
    ));
    assert_eq!(line_of(&transport, 1), "GET /api/v2/agents?email=x%40y.z");
    assert_eq!(
        text,
        "no requester or agent has the email \"x@y.z\": check it, or find them with findPeople"
    );
}

#[test]
fn find_people_filters_by_phone_and_department_and_lists_agents() {
    let mut transport = answering(&[(200, json!({ "requesters": [] }))]);
    ok(
        "findPeople",
        &json!({ "phone": "+49 30", "department": 401, "kind": "requester" }),
        &mut transport,
    );
    assert_eq!(
        decoded(&transport, 0),
        "GET /api/v2/requesters?query=\"(work_phone_number:'+49 30' OR mobile_phone_number:'+49 30') \
         AND department_id:401\"&page=1"
    );
    let mut transport = answering(&[(200, json!({ "agents": [sam()] }))]);
    let out = ok(
        "findPeople",
        &json!({ "kind": "agent", "limit": 1 }),
        &mut transport,
    );
    assert_eq!(
        line_of(&transport, 0),
        "GET /api/v2/agents?per_page=1&page=1"
    );
    assert_eq!(out["people"][0]["groupIds"], json!([]));
    assert_eq!(out["nextPage"], 2);
}

/// A refusal: status, body, headers, and what the tool says.
type Refusal = (
    u16,
    &'static str,
    &'static [(&'static str, &'static str)],
    &'static str,
);

#[test]
fn refusals_quote_freshservice_with_a_hint() {
    let cases: [Refusal; 6] = [
        (
            404,
            "",
            &[],
            "Freshservice answered 404: not found. Check the id, and that https://acme.freshservice.com is your Freshservice account",
        ),
        (
            404,
            r#"{"message": "Record not found."}"#,
            &[],
            "Freshservice answered 404: Record not found",
        ),
        (
            429,
            "",
            &[("retry-after", "41")],
            "Freshservice answered 429. Too many requests for the plan's per-minute limit: wait 41 (seconds) and retry",
        ),
        (
            429,
            "",
            &[],
            "Freshservice answered 429. Too many requests for the plan's per-minute limit: wait a minute (seconds) and retry",
        ),
        (
            400,
            r#"{"description": "Validation failed", "errors": [{"field": "email", "message": "It should be a valid email address.", "code": "invalid_value"}, {"message": "", "field": ""}]}"#,
            &[],
            "Freshservice answered 400: Validation failed: email: It should be a valid email address (invalid_value); ",
        ),
        (
            502,
            " <html>Bad gateway</html> ",
            &[],
            "Freshservice answered 502: <html>Bad gateway</html>",
        ),
    ];
    for (status, body, headers, expected) in cases {
        let mut answer = response(status, body);
        for (name, value) in headers {
            answer
                .headers
                .push(((*name).to_owned(), (*value).to_owned()));
        }
        let mut transport = FakeTransport::new([Ok(answer)]);
        let text = error_of(call("searchSolutions", &json!({ "id": 1 }), &mut transport));
        assert_eq!(text, expected);
    }
    let mut transport = answering(&[(
        400,
        json!({ "errors": [{ "field": "status", "message": "Bad" }] }),
    )]);
    let text = error_of(call("searchSolutions", &json!({ "id": 1 }), &mut transport));
    assert_eq!(text, "Freshservice answered 400: status: Bad");
}

#[test]
fn a_lookup_refused_stops_the_tool() {
    let refused = json!({ "code": "access_denied", "message": "No." });
    let cases = [
        ("findChanges", json!({})),
        ("findChanges", json!({ "agent": "Sam" })),
        (
            "createTicket",
            json!({ "subject": "s", "description": "d", "email": "a@b.c", "group": "Desk" }),
        ),
        ("updateTicket", json!({ "id": 1, "group": "Desk" })),
    ];
    for (tool, body) in cases {
        let mut transport = answering(&[(403, refused.clone())]);
        let text = error_of(call(tool, &body, &mut transport));
        assert!(
            text.starts_with("Freshservice answered 403: No (access_denied). Either"),
            "{tool}: {text}"
        );
    }
    let mut transport = FakeTransport::new([Ok(response(500, "Down."))]);
    let text = error_of(call("searchSolutions", &json!({ "id": 1 }), &mut transport));
    assert_eq!(text, "Freshservice answered 500: Down");
}

#[test]
fn get_ticket_reads_three_pages_of_conversation_at_most() {
    let page = (
        200,
        json!({ "conversations": [{ "id": 1, "source": 2, "private": true }] }),
    );
    let mut answers = vec![answer_of(
        &json!({ "status": 200, "body": { "ticket": { "id": 3, "type": "Incident" } } }),
    )];
    for _ in 0..3 {
        answers.push(answer_of(&json!({ "status": page.0, "body": page.1, "headers": { "link": "<https://acme.freshservice.com/api/v2/tickets/3/conversations?page=2>; rel=\"next\"" } })));
    }
    let mut transport = FakeTransport::new(answers.into_iter().map(Ok));
    let out = ok("getTicket", &json!({ "id": 3 }), &mut transport);
    assert_eq!(transport.sent.len(), 4);
    assert_eq!(out["conversations"].as_array().unwrap().len(), 3);
    assert_eq!(out["moreConversations"], true);
}
