// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! Writes beyond the worked examples (every ticket and contact field,
//! text as HTML, tags kept or dropped, a later step refused), and the
//! contact, company, article and account shapes Freshdesk varies.

use serde_json::{Value, json};

use crate::tests::{answering, call, error_of, example_answers, line_of, ok};

/// A ticket Freshdesk answers after a write.
fn ticket() -> Value {
    json!({ "id": 7, "status": 6, "priority": 4, "source": 3, "requester_id": 5, "tags": ["a"] })
}

/// The refusal a later step gets.
const REFUSED: &str = r#"{"description": "Validation failed", "errors": [{"field": "body", "message": "It should not be blank", "code": "missing_field"}]}"#;

#[test]
fn create_ticket_sends_every_field_and_text_as_html() {
    let input = json!({
        "subject": " Order 1182 ",
        "description": "a < b & c > d\r\nnext",
        "requesterId": 5,
        "status": 6,
        "priority": "Urgent",
        "source": "feedback widget",
        "agent": "me",
        "group": 2,
        "companyId": 9,
        "ccEmails": ["ap@brightlane.io"],
        "customFields": { "cf_plan": "Growth" },
        "type": "Refund",
    });
    let mut transport = answering(&[(200, json!({ "id": 43000000101_u64 })), (201, ticket())]);
    let got = ok("createTicket", &input, &mut transport);
    assert_eq!(got["status"], "6");
    assert_eq!(got["priority"], "urgent");
    assert_eq!(line_of(&transport, 0), "GET /api/v2/agents/me");
    assert_eq!(
        transport.body(1),
        json!({
            "subject": "Order 1182",
            "description": "a &lt; b &amp; c &gt; d<br>next",
            "requester_id": 5,
            "status": 6,
            "priority": 4,
            "source": 9,
            "type": "Refund",
            "responder_id": 43000000101_u64,
            "group_id": 2,
            "company_id": 9,
            "cc_emails": ["ap@brightlane.io"],
            "custom_fields": { "cf_plan": "Growth" },
        })
    );
    let html = json!({ "subject": "x", "description": "<p>Hi</p>", "email": "a@b.co" });
    let mut transport = answering(&[(201, ticket())]);
    ok("createTicket", &html, &mut transport);
    assert_eq!(transport.body(0)["description"], "<p>Hi</p>");
}

#[test]
fn update_ticket_sets_fields_and_edits_tags_case_blind() {
    let input = json!({
        "id": 7,
        "type": "Problem",
        "subject": " New subject ",
        "customFields": { "cf_plan": "Enterprise" },
        "agent": "none",
        "group": "none",
        "addTags": ["VIP", "a"],
        "removeTags": ["OLD"],
        "reply": "<p>Done</p>",
        "replyCc": ["ap@brightlane.io"],
        "replyBcc": ["audit@acme.com"],
    });
    let current = json!({ "id": 7, "tags": ["old", "a", "keep"] });
    let sent = json!({ "id": 9, "body_text": "Done", "attachments": [] });
    let mut transport = answering(&[(200, current), (200, ticket()), (201, sent)]);
    let got = ok("updateTicket", &input, &mut transport);
    assert_eq!(got["reply"]["kind"], "reply");
    assert_eq!(got["note"], Value::Null);
    assert_eq!(
        transport.body(1),
        json!({
            "type": "Problem",
            "subject": "New subject",
            "custom_fields": { "cf_plan": "Enterprise" },
            "responder_id": null,
            "group_id": null,
            "tags": ["a", "keep", "VIP"],
        })
    );
    assert_eq!(
        transport.body(2),
        json!({ "body": "<p>Done</p>", "cc_emails": ["ap@brightlane.io"], "bcc_emails": ["audit@acme.com"] })
    );
    let mut transport = answering(&[(200, ticket())]);
    ok(
        "updateTicket",
        &json!({ "id": 7, "tags": [] }),
        &mut transport,
    );
    assert_eq!(transport.body(0), json!({ "tags": [] }));
}

#[test]
fn a_refused_later_step_says_what_was_already_done() {
    let reply = json!({ "id": 9, "body_text": "Hi" });
    let input = json!({ "id": 7, "status": "resolved", "reply": "Hi", "note": "Closing" });
    let mut transport = answering(&[
        (200, ticket()),
        (201, reply),
        (400, serde_json::from_str(REFUSED).unwrap()),
    ]);
    let text = error_of(call("updateTicket", &input, &mut transport));
    assert_eq!(
        text,
        "Freshdesk answered 400: Validation failed: body: It should not be blank (missing_field). \
         Already done before this: updated the ticket, sent the reply (do not repeat it)"
    );
    let mut transport = answering(&[(400, serde_json::from_str(REFUSED).unwrap())]);
    let text = error_of(call(
        "updateTicket",
        &json!({ "id": 7, "reply": "Hi" }),
        &mut transport,
    ));
    assert!(text.ends_with("(missing_field)"), "{text}");
}

#[test]
fn contacts_are_found_by_phone_company_state_and_name() {
    let mut transport = answering(&[
        (
            200,
            json!({ "companies": [{ "id": 4, "name": "Brightlane" }] }),
        ),
        (200, json!([])),
    ]);
    let input = json!({ "phone": "+1 212", "mobile": "555", "company": "Brightlane", "state": "verified", "updatedSince": "7daysAgo", "limit": 100, "page": 3 });
    let got = ok("findContacts", &input, &mut transport);
    assert_eq!(
        got,
        json!({ "total": null, "contacts": [], "nextPage": null })
    );
    assert_eq!(
        line_of(&transport, 1),
        "GET /api/v2/contacts?phone=%2B1%20212&mobile=555&company_id=4&state=verified&updated_since=2026-12-12&per_page=100&page=3"
    );
    let mut transport = answering(&[(200, json!([]))]);
    ok("findContacts", &json!({ "company": 4 }), &mut transport);
    assert_eq!(
        line_of(&transport, 0),
        "GET /api/v2/contacts?company_id=4&per_page=30&page=1"
    );
    let matches = json!([{ "id": 1, "name": "Ann" }, { "id": 2, "name": "Anna" }, { "id": 3, "name": "Annie" }]);
    let one = json!({ "id": 1, "name": "Ann" });
    let mut transport = answering(&[(200, matches), (200, one)]);
    let got = ok(
        "findContacts",
        &json!({ "name": "Ann", "limit": 1 }),
        &mut transport,
    );
    assert_eq!(got["total"], 3);
    assert_eq!(
        got["contacts"][0]["url"],
        "https://acme.freshdesk.com/a/contacts/1"
    );
    assert_eq!(transport.sent.len(), 2);
    let mut transport = answering(&[(200, json!({ "id": 8 }))]);
    let got = ok("findContacts", &json!({ "id": 8 }), &mut transport);
    assert_eq!(got["total"], 1);
    assert_eq!(line_of(&transport, 0), "GET /api/v2/contacts/8");
}

#[test]
fn save_contact_by_id_writes_every_field() {
    let input = json!({
        "id": 8, "name": "Ann", "email": "ann@b.co", "otherEmails": ["a2@b.co"], "phone": "1",
        "mobile": "2", "company": 4, "jobTitle": "CFO", "description": "d", "address": "a",
        "tags": ["vip"], "customFields": { "plan": "Pro" }, "language": "de",
        "timeZone": "Berlin", "twitterId": "ann", "uniqueExternalId": "x-1",
    });
    let mut transport = answering(&[(200, json!({ "id": 8 }))]);
    let got = ok("saveContact", &input, &mut transport);
    assert_eq!(got["created"], false);
    assert_eq!(line_of(&transport, 0), "PUT /api/v2/contacts/8");
    assert_eq!(
        transport.body(0),
        json!({
            "name": "Ann", "email": "ann@b.co", "phone": "1", "mobile": "2", "job_title": "CFO",
            "description": "d", "address": "a", "language": "de", "time_zone": "Berlin",
            "twitter_id": "ann", "unique_external_id": "x-1", "other_emails": ["a2@b.co"],
            "tags": ["vip"], "custom_fields": { "plan": "Pro" }, "company_id": 4,
        })
    );
    let mut transport = answering(&[(201, json!({ "id": 9 }))]);
    let got = ok(
        "saveContact",
        &json!({ "name": "Bo", "mobile": "3" }),
        &mut transport,
    );
    assert_eq!(got["created"], true);
    assert_eq!(line_of(&transport, 0), "POST /api/v2/contacts");
    let mut transport = answering(&[(200, json!({ "id": 8 }))]);
    ok(
        "saveContact",
        &json!({ "id": 8, "company": 4 }),
        &mut transport,
    );
    assert_eq!(transport.body(0), json!({ "company_id": 4 }));
}

#[test]
fn companies_are_found_by_id_filter_or_list() {
    let mut transport = answering(&[(200, json!({ "id": 4, "name": "Brightlane" }))]);
    let got = ok("findCompanies", &json!({ "id": 4 }), &mut transport);
    assert_eq!(
        got["companies"][0]["url"],
        "https://acme.freshdesk.com/a/companies/4"
    );
    let mut transport = answering(&[(200, json!({ "total": 0, "results": [] }))]);
    ok(
        "findCompanies",
        &json!({ "domain": "b.io", "query": "seats:>10", "page": 2 }),
        &mut transport,
    );
    let expected = format!(
        "GET /api/v2/search/companies?query={}&page=2",
        mesher_connectors_kit::encode("\"domain:'b.io' AND (seats:>10)\"")
    );
    assert_eq!(line_of(&transport, 0), expected);
    let mut transport = answering(&[(200, json!([]))]);
    ok("findCompanies", &json!({}), &mut transport);
    assert_eq!(
        line_of(&transport, 0),
        "GET /api/v2/companies?per_page=30&page=1"
    );
}

#[test]
fn articles_read_their_text_from_html_and_names_from_the_hierarchy() {
    let record = json!({
        "id": 3,
        "title": "Two factor",
        "status": 2,
        "category_id": 1,
        "folder_id": 2,
        "hierarchy": [
            { "type": "category", "data": { "name": "Security" } },
            { "type": "folder", "data": { "name": "Accounts" } },
            { "type": "folder", "data": { "name": "Sign-in" } },
        ],
        "description": "<h2>Set up</h2><p>Open&nbsp;settings</p><ul><li>Scan the code</li><li>Type &quot;123&quot; &lt;6 digits&gt; &#39;now&#39;</li></ul><br/>Done<img src=x",
    });
    let mut transport = answering(&[(200, record)]);
    let got = ok("searchSolutions", &json!({ "id": 3 }), &mut transport);
    let article = &got["articles"][0];
    assert_eq!(article["category"]["name"], "Security");
    assert_eq!(article["folder"]["name"], "Sign-in");
    assert_eq!(
        article["text"],
        "Set up\nOpen settings\nScan the code\nType \"123\" <6 digits> 'now'\nDone"
    );
    let bare = json!({ "id": 4, "title": "x", "status": 1 });
    let mut transport = answering(&[(200, json!([bare.clone(), bare]))]);
    let got = ok(
        "searchSolutions",
        &json!({ "term": "x", "limit": 1 }),
        &mut transport,
    );
    assert_eq!(got["count"], 2);
    assert_eq!(got["articles"][0]["text"], Value::Null);
    assert_eq!(got["articles"][0]["category"]["name"], Value::Null);
}

#[test]
fn get_account_answers_refused_sections_under_errors() {
    let me = example_answers("getAccount", 0)[0].1.clone();
    let refused = json!({ "code": "access_denied", "message": "You are not authorized to perform this action." });
    let mut transport = answering(&[
        (200, me),
        (403, refused.clone()),
        (403, refused),
        (200, json!([{ "name": "status" }])),
    ]);
    let got = ok("getAccount", &json!({}), &mut transport);
    assert_eq!(got["agents"], json!([]));
    assert_eq!(got["groups"], json!([]));
    assert_eq!(got["statuses"], json!([]));
    assert_eq!(got["ticketTypes"], json!([]));
    let errors = got["errors"].as_object().unwrap();
    assert_eq!(errors.len(), 2);
    assert!(
        errors["agents"]
            .as_str()
            .unwrap()
            .starts_with("Freshdesk answered 403")
    );
}
