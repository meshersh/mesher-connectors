// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use mesher_connectors_kit::fake::FakeTransport;
use mesher_sdk::http::Method;
use serde_json::{Value, json};

use super::{API, call, error_of, fails_at_every_step, invalid_of, ok, urls};

/// A ticket to import, with one comment.
fn ticket(id: &str) -> Value {
    json!({
        "id": id, "subject": "Refund for a double charge", "assigneeEmail": "jane@acme.example",
        "assigneeName": "Jane Agent", "customerEmail": "alice@example.com", "status": "solved",
        "created": "2026-11-15T10:30:00Z", "updated": "2026-11-15T14:20:00Z", "tags": ["billing"],
        "ticketFields": [{ "name": "Plan", "value": "Pro" }],
        "comments": [{
            "id": "c1", "comment": "I was charged twice.", "authorEmail": "alice@example.com",
            "authorName": "Alice Customer", "authorIsNotClient": false, "public": true,
            "created": "2026-11-15T10:30:00Z",
        }],
    })
}

#[test]
fn import_tickets_sends_users_then_tickets_in_batches_of_100() {
    let tickets: Vec<Value> = (0..150).map(|n| ticket(&format!("HD-{n}"))).collect();
    let input = json!({
        "users": [{ "email": " jane@acme.example ", "name": "Jane Agent" }, { "email": "sam@acme.example" }],
        "tickets": tickets,
    });
    let mut transport = FakeTransport::answering([(200, "null"), (200, "null"), (200, "")]);
    let answer = ok("importTickets", &input, &mut transport);
    assert_eq!(
        urls(&transport),
        [
            format!("{API}/import/users"),
            format!("{API}/import/tickets"),
            format!("{API}/import/tickets"),
        ]
    );
    assert!(
        transport
            .sent
            .iter()
            .all(|sent| sent.method == Method::Post)
    );
    assert_eq!(
        transport.body(0),
        json!({ "data": [
            { "userEmail": "jane@acme.example", "userName": "Jane Agent" },
            { "userEmail": "sam@acme.example" },
        ] })
    );
    let first = transport.body(1);
    assert_eq!(first["data"].as_array().unwrap().len(), 100);
    assert_eq!(first["data"][0], ticket("HD-0"));
    assert_eq!(transport.body(2)["data"].as_array().unwrap().len(), 50);
    assert_eq!(answer["importedUsers"], 2);
    assert_eq!(answer["importedTickets"], 150);
    assert_eq!(answer["ticketIds"][149], "HD-149");
    assert_eq!(answer["requests"], 3);
    let bodies = ["null".to_owned(), "null".to_owned(), "null".to_owned()];
    fails_at_every_step("importTickets", &input, &bodies);
}

#[test]
fn import_tickets_takes_a_bare_ticket_or_only_users() {
    let input = json!({ "tickets": [{ "id": "1", "subject": "Hi", "assigneeEmail": "jane@acme.example" }] });
    let mut transport = FakeTransport::answering([(200, "null")]);
    let answer = ok("importTickets", &input, &mut transport);
    assert_eq!(
        transport.body(0),
        json!({ "data": [{ "id": "1", "subject": "Hi", "assigneeEmail": "jane@acme.example" }] })
    );
    assert_eq!(answer["requests"], 1);
    let input = json!({ "users": [{ "email": "jane@acme.example" }] });
    let mut transport = FakeTransport::answering([(200, "null")]);
    let answer = ok("importTickets", &input, &mut transport);
    assert_eq!(
        answer,
        json!({ "importedUsers": 1, "importedTickets": 0, "ticketIds": [], "requests": 1 })
    );
}

#[test]
fn import_tickets_quotes_the_import_apis_refusals() {
    let input = json!({ "tickets": [ticket("1")] });
    let mut transport = FakeTransport::answering([(400, "Please use Zendesk Ticket Import API")]);
    assert_eq!(
        error_of(call("importTickets", &input, &mut transport)),
        "Zendesk QA answered 400: Please use Zendesk Ticket Import API"
    );
}

#[test]
fn import_tickets_refuses_what_the_api_would_refuse() {
    let mut many_comments = ticket("1");
    many_comments["comments"] = json!(vec![json!({ "id": "c", "comment": "x" }); 5001]);
    let cases = [
        (json!({}), "give tickets, users or both to import"),
        (
            json!({ "tickets": vec![ticket("1"); 501] }),
            "at most 500 tickets per call: split the import",
        ),
        (
            json!({ "users": vec![json!({ "email": "a@b.c" }); 1001] }),
            "at most 1000 users per call: split the import",
        ),
        (
            json!({ "users": [{ "email": "jane" }] }),
            "users[0].email is not an email",
        ),
        (
            json!({ "tickets": [ticket(" ")] }),
            "tickets[0].id is empty",
        ),
        (
            json!({ "tickets": [ticket("1"), ticket("1")] }),
            "tickets[1] (\"1\"): the id comes twice; each ticket's id is its own",
        ),
        (
            json!({ "tickets": [{ "id": "1", "subject": " ", "assigneeEmail": "a@b.c" }] }),
            "tickets[0] (\"1\"): subject is empty",
        ),
        (
            json!({ "tickets": [{ "id": "1", "subject": "Hi", "assigneeEmail": "jane" }] }),
            "tickets[0] (\"1\"): assigneeEmail is not an email",
        ),
        (
            json!({ "tickets": [{ "id": "1", "subject": "Hi", "assigneeEmail": "a@b.c", "created": "2026-11-15" }] }),
            "tickets[0].created \"2026-11-15\" needs a time: an RFC 3339 timestamp such as 2026-12-01T09:00:00Z",
        ),
        (
            json!({ "tickets": [many_comments] }),
            "tickets[0] (\"1\"): at most 5000 comments per ticket",
        ),
        (
            json!({ "tickets": [{ "id": "1", "subject": "Hi", "assigneeEmail": "a@b.c", "comments": [{ "id": "c", "comment": "" }] }] }),
            "tickets[0] (\"1\"): comments[0] needs an id and a comment",
        ),
        (
            json!({ "tickets": [{ "id": "1", "subject": "Hi", "assigneeEmail": "a@b.c", "comments": [{ "id": " ", "comment": "x" }] }] }),
            "tickets[0] (\"1\"): comments[0] needs an id and a comment",
        ),
    ];
    let mut transport = FakeTransport::default();
    for (input, message) in cases {
        assert_eq!(
            invalid_of(call("importTickets", &input, &mut transport)),
            message
        );
    }
    for input in [
        json!({ "tickets": [{ "id": "1", "subject": "Hi", "assigneeEmail": "a@b.c", "updated": "2026-11-15T25:00:00Z" }] }),
        json!({ "tickets": [{ "id": "1", "subject": "Hi", "assigneeEmail": "a@b.c", "comments": [{ "id": "c", "comment": "x", "created": "later on today" }] }] }),
    ] {
        let message = invalid_of(call("importTickets", &input, &mut transport));
        assert!(message.contains("is not a date"), "{message}");
    }
    let input = json!({ "tickets": [{ "id": "1", "subject": "Hi", "assigneeEmail": "a@b.c", "priority": "high" }] });
    assert!(
        invalid_of(call("importTickets", &input, &mut transport))
            .contains("unknown field `priority`")
    );
    assert_eq!(transport.sent.len(), 0);
}

#[test]
fn get_imported_ticket_reads_it_or_says_it_is_not_there() {
    let found = r#"{"data":{"externalId":"HD 1/2","internalId":98765,"subject":"Hi"}}"#;
    let mut transport = FakeTransport::answering([(200, found)]);
    let answer = ok(
        "getImportedTicket",
        &json!({ "externalId": " HD 1/2 " }),
        &mut transport,
    );
    assert_eq!(
        transport.sent[0].url,
        format!("{API}/import/tickets/HD%201%2F2")
    );
    assert_eq!(
        answer,
        json!({ "externalId": "HD 1/2", "found": true, "ticket": { "externalId": "HD 1/2", "internalId": 98765, "subject": "Hi" } })
    );
    for (status, body) in [(204, ""), (200, "null"), (200, r#"{"data":null}"#)] {
        let mut transport = FakeTransport::answering([(status, body)]);
        let answer = ok(
            "getImportedTicket",
            &json!({ "externalId": "HD-9" }),
            &mut transport,
        );
        assert_eq!(answer, json!({ "externalId": "HD-9", "found": false }));
    }
    let mut transport = FakeTransport::answering([(200, "<html>")]);
    assert!(
        call(
            "getImportedTicket",
            &json!({ "externalId": "HD-9" }),
            &mut transport
        )
        .is_err()
    );
    let mut transport = FakeTransport::answering([(
        401,
        r#"{"error":"Invalid or missing Authorization header"}"#,
    )]);
    assert!(
        error_of(call(
            "getImportedTicket",
            &json!({ "externalId": "HD-9" }),
            &mut transport
        ))
        .starts_with("Zendesk QA answered 401: Invalid or missing Authorization header (")
    );
    let mut transport = FakeTransport::default();
    assert_eq!(
        invalid_of(call(
            "getImportedTicket",
            &json!({ "externalId": " " }),
            &mut transport
        )),
        "externalId is empty"
    );
}

#[test]
fn delete_imported_tickets_sends_their_ids() {
    let mut transport = FakeTransport::answering([(200, "null")]);
    let input = json!({ "externalIds": ["HD-1042", " HD-1043 "] });
    let answer = ok("deleteImportedTickets", &input, &mut transport);
    assert_eq!(transport.sent[0].method, Method::Delete);
    assert_eq!(transport.sent[0].url, format!("{API}/import/tickets"));
    assert_eq!(
        transport.body(0),
        json!({ "ticketExternalIds": ["HD-1042", "HD-1043"] })
    );
    assert_eq!(
        answer,
        json!({ "deleted": ["HD-1042", "HD-1043"], "count": 2 })
    );
    let mut transport =
        FakeTransport::answering([(500, r#"{"error":"An unexpected error occurred"}"#)]);
    assert_eq!(
        error_of(call("deleteImportedTickets", &input, &mut transport)),
        "Zendesk QA answered 500: An unexpected error occurred"
    );
    let mut transport = FakeTransport::default();
    for (ids, message) in [
        (json!([]), "externalIds takes 1 to 100 ids"),
        (json!(vec!["x"; 101]), "externalIds takes 1 to 100 ids"),
        (json!(["x", ""]), "externalIds holds an empty id"),
    ] {
        assert_eq!(
            invalid_of(call(
                "deleteImportedTickets",
                &json!({ "externalIds": ids }),
                &mut transport
            )),
            message
        );
    }
    assert_eq!(transport.sent.len(), 0);
}
