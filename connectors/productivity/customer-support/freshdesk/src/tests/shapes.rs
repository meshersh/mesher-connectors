// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! Answers and requests beyond the worked examples: refusals, lookups by
//! name, paging stops, partial updates and the shapes Freshdesk varies.

use mesher_connectors_kit::fake::{FakeTransport, response};
use serde_json::{Value, json};

use crate::tests::{answering, call, error_of, example_answers, line_of, ok};

/// Answers queued before the step a test looks at.
type Answers = Vec<(u16, Value)>;

/// `query` as findTickets and the other filters send it.
fn filter(kind: &str, query: &str, page: u64) -> String {
    format!(
        "GET /api/v2/search/{kind}?query={}&page={page}",
        mesher_connectors_kit::encode(&format!("\"{query}\""))
    )
}

/// A filter answer with `total` matches and one ticket.
fn found(total: u64) -> Value {
    json!({ "total": total, "results": [{ "id": 1, "status": 2, "priority": 1, "source": 99, "requester_id": 5 }] })
}

#[test]
fn freshdesk_refusals_are_quoted_with_a_hint() {
    let cases: [(u16, &str, Option<&str>, &str); 9] = [
        (
            400,
            r#"{"description": "Validation failed", "errors": [{"field": "email", "message": "It should be a valid email address.", "code": "invalid_value"}, {"field": "", "message": "Unexpected", "code": "invalid_field"}]}"#,
            None,
            "Freshdesk answered 400: Validation failed: email: It should be a valid email address (invalid_value); Unexpected (invalid_field)",
        ),
        (
            400,
            r#"{"errors": [{"message": "bad"}]}"#,
            None,
            "Freshdesk answered 400: bad",
        ),
        (
            409,
            r#"{"foo": 1}"#,
            None,
            r#"Freshdesk answered 409: {"foo": 1}"#,
        ),
        (
            404,
            "",
            None,
            "Freshdesk answered 404: not found. Check the id, and that https://acme.freshdesk.com is your Freshdesk account",
        ),
        (
            404,
            r#"{"code": "not_found", "message": "Record missing."}"#,
            None,
            "Freshdesk answered 404: Record missing (not_found)",
        ),
        (
            429,
            "",
            Some("37"),
            "Freshdesk answered 429. Too many requests for the plan's per-minute limit: wait 37 (seconds) and retry",
        ),
        (
            429,
            "",
            None,
            "Freshdesk answered 429. Too many requests for the plan's per-minute limit: wait a minute (seconds) and retry",
        ),
        (
            500,
            "Internal error.",
            None,
            "Freshdesk answered 500: Internal error",
        ),
        (502, " ", None, "Freshdesk answered 502"),
    ];
    for (status, body, wait, expected) in cases {
        let mut answer = response(status, body);
        if let Some(wait) = wait {
            answer.headers.push(("retry-after".into(), wait.into()));
        }
        let mut transport = FakeTransport::new([Ok(answer)]);
        let text = error_of(call("getTicket", &json!({ "id": 9 }), &mut transport));
        assert_eq!(text, expected);
    }
}

#[test]
fn ticket_filters_build_one_query() {
    let cases: [(Value, &str); 8] = [
        (json!({ "status": 6 }), "status:6"),
        (json!({ "status": "Pending" }), "status:3"),
        (
            json!({ "status": "7", "priority": 4 }),
            "status:7 AND priority:4",
        ),
        (
            json!({ "type": "Feature Request", "tags": ["it's"] }),
            "type:'Feature Request' AND tag:'its'",
        ),
        (
            json!({ "updatedSince": "yesterday", "dueBefore": "today" }),
            "updated_at:>'2026-12-18' AND due_by:<'2026-12-19'",
        ),
        (
            json!({ "query": " cf_plan:'Enterprise' " }),
            "(cf_plan:'Enterprise')",
        ),
        (json!({ "agent": 43000000102_u64 }), "agent_id:43000000102"),
        (
            json!({ "agent": "43000000102", "status": "closed" }),
            "agent_id:43000000102 AND status:5",
        ),
    ];
    for (input, query) in cases {
        let mut transport = answering(&[(200, found(1))]);
        let got = ok("findTickets", &input, &mut transport);
        assert_eq!(
            line_of(&transport, 0),
            filter("tickets", query, 1),
            "{input}"
        );
        assert_eq!(got["tickets"][0]["source"], "99");
        assert_eq!(got["nextPage"], Value::Null);
    }
}

#[test]
fn ticket_filters_page_through_ten_pages_at_most() {
    for (page, total, next) in [
        (2, 61, json!(3)),
        (2, 60, Value::Null),
        (10, 900, Value::Null),
    ] {
        let mut transport = answering(&[(200, found(total))]);
        let got = ok(
            "findTickets",
            &json!({ "status": "open", "page": page }),
            &mut transport,
        );
        assert_eq!(got["nextPage"], next, "{page} {total}");
        assert_eq!(line_of(&transport, 0), filter("tickets", "status:2", page));
    }
}

#[test]
fn agents_and_groups_are_named_by_id_email_name_or_none() {
    let mut transport = answering(&[(200, found(1))]);
    ok(
        "findTickets",
        &json!({ "agent": "none", "group": "NONE" }),
        &mut transport,
    );
    assert_eq!(
        line_of(&transport, 0),
        filter("tickets", "group_id:null AND agent_id:null", 1)
    );
    let mut transport = answering(&[(200, json!([]))]);
    let text = error_of(call(
        "findTickets",
        &json!({ "agent": "ghost@acme-support.com" }),
        &mut transport,
    ));
    assert_eq!(text, "no agent has the email ghost@acme-support.com");
    let groups = json!([{ "id": 1, "name": "Billing" }, { "id": 2, "name": "Billing EU" }]);
    let cases: [(&str, Result<u64, &str>); 4] = [
        ("billing", Ok(1)),
        (
            "Bill",
            Err("several groups match \"Bill\": 1 (Billing), 2 (Billing EU); give one's id"),
        ),
        ("Sales", Err("several groups match \"Sales\"")),
        ("43000000202", Ok(43_000_000_202)),
    ];
    for (name, expected) in cases {
        let mut transport = answering(&[(200, groups.clone()), (200, found(1))]);
        let answer = call("findTickets", &json!({ "group": name }), &mut transport);
        match expected {
            Ok(id) => {
                let last = transport.sent.len() - 1;
                assert_eq!(
                    line_of(&transport, last),
                    filter("tickets", &format!("group_id:{id}"), 1)
                );
            }
            Err(part) => assert!(error_of(answer).starts_with(part), "{name}"),
        }
    }
    let mut transport = answering(&[
        (200, json!([{ "id": 2, "name": "Billing EU" }])),
        (200, found(1)),
    ]);
    ok(
        "findTickets",
        &json!({ "group": "Billing" }),
        &mut transport,
    );
    assert_eq!(line_of(&transport, 1), filter("tickets", "group_id:2", 1));
    let mut transport = answering(&[(200, json!([]))]);
    let text = error_of(call(
        "findTickets",
        &json!({ "group": "Sales" }),
        &mut transport,
    ));
    assert_eq!(
        text,
        "no group is named like \"Sales\": check the name, or give its id"
    );
}

#[test]
fn ticket_lists_take_a_requester_or_company_by_id_or_name() {
    let contacts = json!([{ "id": 43000000302_u64, "name": "Diego Alvarez" }]);
    let companies = json!({ "companies": [{ "id": 43000000402_u64, "name": "Northwind Labs" }] });
    let cases: [(Value, Answers, Vec<&str>); 4] = [
        (
            json!({ "requester": 43000000302_u64, "updatedSince": "2026-11-01" }),
            vec![],
            vec![
                "GET /api/v2/tickets?requester_id=43000000302&updated_since=2026-11-01&include=requester&per_page=30&page=1",
            ],
        ),
        (
            json!({ "requester": "Diego" }),
            vec![(200, contacts)],
            vec![
                "GET /api/v2/contacts/autocomplete?term=Diego",
                "GET /api/v2/tickets?requester_id=43000000302&updated_since=2000-01-01&include=requester&per_page=30&page=1",
            ],
        ),
        (
            json!({ "company": "Northwind Labs", "sortBy": "dueBy" }),
            vec![(200, companies)],
            vec![
                "GET /api/v2/companies/autocomplete?name=Northwind%20Labs",
                "GET /api/v2/tickets?company_id=43000000402&updated_since=2000-01-01&order_by=due_by&order_type=desc&include=requester&per_page=30&page=1",
            ],
        ),
        (
            json!({}),
            vec![],
            vec!["GET /api/v2/tickets?include=requester&per_page=30&page=1"],
        ),
    ];
    for (input, mut answers, lines) in cases {
        answers.push((200, json!([])));
        let mut transport = answering(&answers);
        let got = ok("findTickets", &input, &mut transport);
        assert_eq!(
            got,
            json!({ "total": null, "tickets": [], "nextPage": null })
        );
        for (n, line) in lines.iter().enumerate() {
            assert_eq!(line_of(&transport, n), *line, "{input}");
        }
    }
}

#[test]
fn get_ticket_reads_three_conversation_pages_at_most() {
    let ticket = example_answers("getTicket", 1)[0].1.clone();
    let page = |id: u64| json!([{ "id": id, "source": 9, "body": "<p>Called &amp; left a message</p>", "attachments": null }]);
    let next = (
        "link".to_owned(),
        "<https://acme.freshdesk.com/next>; rel=\"next\"".to_owned(),
    );
    for (pages, more) in [(3, true), (2, false)] {
        let mut answers = vec![Ok(response(200, &ticket.to_string()))];
        for n in 1..=pages {
            let mut answer = response(200, &page(n).to_string());
            if more || n < pages {
                answer.headers.push(next.clone());
            }
            answers.push(Ok(answer));
        }
        let mut transport = FakeTransport::new(answers);
        let got = ok("getTicket", &json!({ "id": 4807 }), &mut transport);
        assert_eq!(got["moreConversations"], more);
        let entries = got["conversations"].as_array().unwrap();
        assert_eq!(entries.len(), usize::try_from(pages).unwrap());
        assert_eq!(entries[0]["kind"], "phone");
        assert_eq!(entries[0]["body"], "Called & left a message");
        assert_eq!(entries[0]["attachments"], json!([]));
        assert_eq!(
            line_of(&transport, usize::try_from(pages).unwrap()),
            format!("GET /api/v2/tickets/4807/conversations?per_page=100&page={pages}")
        );
    }
}

#[test]
fn a_refused_lookup_stops_the_tool() {
    let refused = json!({ "code": "access_denied", "message": "No." });
    let two = json!([{ "id": 1, "name": "Ann Lee" }, { "id": 2, "name": "Ann Ray" }]);
    let cases: [(&str, Value, Answers, &str); 10] = [
        (
            "findTickets",
            json!({ "agent": "Ann" }),
            vec![(200, two.clone())],
            "several agents match",
        ),
        (
            "findTickets",
            json!({ "requester": "Ann" }),
            vec![(403, refused.clone())],
            "answered 403",
        ),
        (
            "findTickets",
            json!({ "requester": "Ann" }),
            vec![(200, two)],
            "several contacts match",
        ),
        (
            "findTickets",
            json!({ "company": "Acme" }),
            vec![(403, refused.clone())],
            "answered 403",
        ),
        (
            "findContacts",
            json!({ "id": 8 }),
            vec![(403, refused.clone())],
            "answered 403",
        ),
        (
            "findContacts",
            json!({ "company": "Acme" }),
            vec![(403, refused.clone())],
            "answered 403",
        ),
        (
            "findCompanies",
            json!({ "id": 4 }),
            vec![(403, refused.clone())],
            "answered 403",
        ),
        (
            "updateTicket",
            json!({ "id": 7, "group": "Billing" }),
            vec![(403, refused.clone())],
            "answered 403",
        ),
        (
            "createTicket",
            json!({ "subject": "x", "description": "y", "email": "a@b.co", "group": "Billing" }),
            vec![(403, refused.clone())],
            "answered 403",
        ),
        (
            "saveContact",
            json!({ "email": "a@b.co", "company": "Acme" }),
            vec![(403, refused)],
            "answered 403",
        ),
    ];
    for (tool, input, answers, part) in cases {
        let mut transport = answering(&answers);
        let text = error_of(call(tool, &input, &mut transport));
        assert!(text.contains(part), "{tool} {input}: {text}");
    }
    let mut transport = answering(&[(200, json!({ "total": 0, "results": [] }))]);
    ok(
        "findCompanies",
        &json!({ "query": "seats:>10" }),
        &mut transport,
    );
    assert_eq!(
        line_of(&transport, 0),
        filter("companies", "(seats:>10)", 1)
    );
}
