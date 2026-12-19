// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use mesher_connectors_kit::fake::FakeTransport;
use mesher_sdk::http::Method;
use serde_json::{Value, json};

use crate::tests::{
    API, CLIENT, LIST, SEGMENT, answering, call, error_of, fails_at_every_step, ok, one_client,
    refuses, sent,
};

/// A page of subscribers, as Campaign Monitor sends it.
fn page(number: u64, pages: u64) -> String {
    json!({
        "Results": [{ "EmailAddress": "sam@example.com", "State": "Unsubscribed" }],
        "ResultsOrderedBy": "date",
        "OrderDirection": "asc",
        "PageNumber": number,
        "PageSize": 50,
        "RecordsOnThisPage": 1,
        "TotalNumberOfRecords": 51,
        "NumberOfPages": pages,
    })
    .to_string()
}

#[test]
fn find_subscribers_looks_an_email_up_in_a_list_with_its_history() {
    let body = json!({ "listId": LIST, "email": " ada@example.com ", "history": true });
    let answers = [
        json!({ "EmailAddress": "ada@example.com", "State": "Active" }).to_string(),
        json!([{ "ID": "c1", "Type": "Campaign", "Actions": [] }]).to_string(),
    ];
    let mut transport = answering(&answers);
    let out = ok("findSubscribers", &body, &mut transport);
    assert_eq!(
        sent(&transport),
        [
            format!(
                "GET /subscribers/{LIST}.json?email=ada%40example.com&includetrackingpreference=true"
            ),
            format!("GET /subscribers/{LIST}/history.json?email=ada%40example.com"),
        ]
    );
    assert_eq!(out["found"], true);
    assert_eq!(out["subscribers"][0]["State"], "Active");
    assert_eq!(out["history"][0]["ID"], "c1");
    fails_at_every_step("findSubscribers", &body, &answers);
    let mut transport = answering(&answers[..1]);
    let out = ok(
        "findSubscribers",
        &json!({ "listId": LIST, "email": "ada@example.com" }),
        &mut transport,
    );
    assert!(out.get("history").is_none());
    assert_eq!(transport.sent.len(), 1);
}

#[test]
fn an_email_not_in_the_list_is_an_answer() {
    let mut transport = FakeTransport::answering([(
        400,
        r#"{"Code":203,"Message":"Subscriber not in list or has already been removed."}"#,
    )]);
    let body = json!({ "listId": LIST, "email": "nobody@example.com", "history": true });
    let out = ok("findSubscribers", &body, &mut transport);
    assert_eq!(
        out,
        json!({ "found": false, "subscribers": [], "listId": LIST })
    );
    let mut transport =
        FakeTransport::answering([(400, r#"{"Code":1,"Message":"Invalid Email Address"}"#)]);
    let text = error_of(call("findSubscribers", &body, &mut transport));
    assert_eq!(
        text,
        "Campaign Monitor answered 400: Invalid Email Address (code 1)"
    );
    let mut transport = FakeTransport::answering([(200, "nope")]);
    let answer = call("findSubscribers", &body, &mut transport);
    assert!(
        matches!(answer, Err(mesher_sdk::ConnectorError::Upstream(_))),
        "{answer:?}"
    );
}

#[test]
fn find_subscribers_finds_an_email_across_a_clients_lists() {
    let lists = json!([{ "ListID": LIST, "ListName": "Newsletter", "SubscriberState": "Active" }])
        .to_string();
    let answers = [one_client(), lists.clone()];
    let mut transport = answering(&answers);
    let out = ok(
        "findSubscribers",
        &json!({ "email": "ada@example.com" }),
        &mut transport,
    );
    assert_eq!(
        sent(&transport)[1],
        format!("GET /clients/{CLIENT}/listsforemail.json?email=ada%40example.com")
    );
    assert_eq!(out["found"], true);
    assert_eq!(out["clientId"], CLIENT);
    assert_eq!(out["lists"][0]["ListName"], "Newsletter");
    fails_at_every_step(
        "findSubscribers",
        &json!({ "email": "ada@example.com" }),
        &answers,
    );
    let mut transport = answering(&["[]".to_owned()]);
    let body = json!({ "email": "ada@example.com", "clientId": CLIENT });
    let out = ok("findSubscribers", &body, &mut transport);
    assert_eq!(out["found"], false);
    assert_eq!(transport.sent.len(), 1);
}

#[test]
fn find_subscribers_pages_a_list_by_state() {
    let body = json!({
        "listId": LIST,
        "state": "Unsubscribed",
        "since": "2026-12-01",
        "orderBy": "email",
        "descending": true,
        "page": 1,
        "pageSize": 50,
    });
    let mut transport = answering(&[page(1, 2)]);
    let out = ok("findSubscribers", &body, &mut transport);
    assert_eq!(
        transport.sent[0].url,
        format!(
            "{API}/lists/{LIST}/unsubscribed.json?date=2026-12-01&page=1&pagesize=50&orderfield=email&orderdirection=desc&includetrackingpreference=true"
        )
    );
    assert_eq!(
        out,
        json!({
            "subscribers": [{ "EmailAddress": "sam@example.com", "State": "Unsubscribed" }],
            "total": 51,
            "page": 1,
            "pages": 2,
            "nextPage": 2,
        })
    );
    let mut transport = answering(&[page(2, 2)]);
    let out = ok(
        "findSubscribers",
        &json!({ "listId": LIST }),
        &mut transport,
    );
    assert_eq!(
        transport.sent[0].url,
        format!(
            "{API}/lists/{LIST}/active.json?page=1&pagesize=100&orderfield=date&orderdirection=asc&includetrackingpreference=true"
        )
    );
    assert_eq!(out["nextPage"], Value::Null);
    let mut transport = answering(&["{}".to_owned()]);
    let answer = call(
        "findSubscribers",
        &json!({ "listId": LIST }),
        &mut transport,
    );
    assert_eq!(
        answer,
        Err(mesher_sdk::ConnectorError::Upstream(
            "Campaign Monitor sent a page without Results".into()
        ))
    );
}

#[test]
fn find_subscribers_pages_a_segment() {
    let mut transport = answering(&[page(1, 1), page(1, 1)]);
    ok(
        "findSubscribers",
        &json!({ "segmentId": SEGMENT, "state": " Active " }),
        &mut transport,
    );
    ok(
        "findSubscribers",
        &json!({ "segmentId": SEGMENT }),
        &mut transport,
    );
    assert!(
        transport.sent[0]
            .url
            .starts_with(&format!("{API}/segments/{SEGMENT}/active.json?page=1")),
        "{}",
        transport.sent[0].url
    );
    assert_eq!(transport.sent[0].url, transport.sent[1].url);
}

#[test]
fn find_subscribers_refuses_mixed_up_options() {
    for (body, expected) in [
        (json!({}), "give listId, segmentId or email"),
        (
            json!({ "listId": LIST, "segmentId": SEGMENT }),
            "give listId or segmentId, not both",
        ),
        (
            json!({ "listId": LIST, "history": true }),
            "history needs an email and its listId",
        ),
        (
            json!({ "email": "a@example.com", "history": true }),
            "history needs an email and its listId",
        ),
        (
            json!({ "clientId": CLIENT, "listId": LIST, "email": "a@example.com" }),
            "clientId is only for finding an email across",
        ),
        (
            json!({ "clientId": CLIENT }),
            "clientId is only for finding an email across",
        ),
        (
            json!({ "segmentId": SEGMENT, "email": "a@example.com" }),
            "not in a segment",
        ),
        (
            json!({ "listId": LIST, "email": "a@example.com", "page": 2 }),
            "leave them out with an email",
        ),
        (
            json!({ "email": "a@example.com", "state": "active" }),
            "leave them out with an email",
        ),
        (
            json!({ "email": "a@example.com", "since": "2026-01-01" }),
            "leave them out with an email",
        ),
        (
            json!({ "email": "a@example.com", "orderBy": "email" }),
            "leave them out with an email",
        ),
        (
            json!({ "email": "a@example.com", "descending": true }),
            "leave them out with an email",
        ),
        (
            json!({ "email": "a@example.com", "pageSize": 10 }),
            "leave them out with an email",
        ),
        (
            json!({ "email": "not-an-email" }),
            "is not an email address",
        ),
        (
            json!({ "listId": LIST, "state": "gone" }),
            "state must be one of active",
        ),
        (
            json!({ "segmentId": SEGMENT, "state": "bounced" }),
            "a segment lists only its active subscribers",
        ),
        (
            json!({ "listId": LIST, "orderBy": "age" }),
            "orderBy must be one of email, name, date",
        ),
        (
            json!({ "listId": LIST, "since": "1 Dec" }),
            "since must be a date, YYYY-MM-DD",
        ),
        (json!({ "listId": LIST, "page": 0 }), "page starts at 1"),
        (
            json!({ "listId": LIST, "pageSize": 5 }),
            "pageSize must be from 10 to 1000, not 5",
        ),
        (
            json!({ "listId": LIST, "pageSize": 1001 }),
            "pageSize must be from 10 to 1000",
        ),
    ] {
        refuses("findSubscribers", &body, expected);
    }
}

#[test]
fn emails_are_checked_before_sending() {
    for bad in [
        "",
        "ada",
        "@example.com",
        "ada@example",
        "ada@.example.com",
        "ada@example.com.",
        "ada lovelace@example.com",
        "Ada <ada@example>",
    ] {
        refuses(
            "removeSubscriber",
            &json!({ "listId": LIST, "email": bad }),
            "is not an email address",
        );
    }
    let mut transport = answering(&[String::new()]);
    ok(
        "removeSubscriber",
        &json!({ "listId": LIST, "email": "Ada Lovelace <ada@example.com>" }),
        &mut transport,
    );
}

#[test]
fn save_subscriber_adds_with_custom_fields_and_consent() {
    let body = json!({
        "listId": LIST,
        "email": "ada@example.com",
        "name": " Ada Lovelace ",
        "mobileNumber": "+61400111222",
        "customFields": {
            "[plan]": "pro",
            "interests": ["news", "events"],
            "age": 36,
            "vip": true,
            "website": null,
            "tags": [],
        },
        "resubscribe": true,
        "restartAutoresponders": true,
        "consentToTrack": "Yes",
        "consentToSendSms": "No",
    });
    let mut transport = FakeTransport::answering([(201, "\"ada@example.com\"")]);
    let out = ok("saveSubscriber", &body, &mut transport);
    assert_eq!(sent(&transport), [format!("POST /subscribers/{LIST}.json")]);
    assert_eq!(
        transport.header(0, "content-type"),
        Some("application/json")
    );
    assert_eq!(
        transport.body(0),
        json!({
            "EmailAddress": "ada@example.com",
            "Name": "Ada Lovelace",
            "MobileNumber": "+61400111222",
            "CustomFields": [
                { "Key": "plan", "Value": "pro" },
                { "Key": "interests", "Value": "news" },
                { "Key": "interests", "Value": "events" },
                { "Key": "age", "Value": "36" },
                { "Key": "vip", "Value": "true" },
                { "Key": "website", "Value": "", "Clear": true },
                { "Key": "tags", "Value": "", "Clear": true },
            ],
            "Resubscribe": true,
            "RestartSubscriptionBasedAutoresponders": true,
            "ConsentToTrack": "Yes",
            "ConsentToSendSms": "No",
        })
    );
    assert_eq!(
        out,
        json!({ "listId": LIST, "email": "ada@example.com", "previousEmail": null })
    );
}

#[test]
fn save_subscriber_changes_an_email() {
    let body = json!({
        "listId": LIST,
        "email": "ada@example.com",
        "newEmail": "ada@lovelace.example",
        "consentToTrack": "Unchanged",
    });
    let mut transport = answering(&[String::new()]);
    let out = ok("saveSubscriber", &body, &mut transport);
    assert_eq!(transport.sent[0].method, Method::Put);
    assert_eq!(
        sent(&transport),
        [format!(
            "PUT /subscribers/{LIST}.json?email=ada%40example.com"
        )]
    );
    assert_eq!(
        transport.body(0),
        json!({
            "EmailAddress": "ada@lovelace.example",
            "Resubscribe": false,
            "RestartSubscriptionBasedAutoresponders": false,
            "ConsentToTrack": "Unchanged",
        })
    );
    assert_eq!(
        out,
        json!({ "listId": LIST, "email": "ada@lovelace.example", "previousEmail": "ada@example.com" })
    );
    let mut transport = FakeTransport::answering([(
        400,
        r#"{"Code":203,"Message":"Subscriber not in list or has already been removed."}"#,
    )]);
    let text = error_of(call("saveSubscriber", &body, &mut transport));
    assert!(text.contains("(code 203)"), "{text}");
}

#[test]
fn save_subscriber_refuses_what_campaign_monitor_would() {
    let base = |extra: Value| {
        let mut body =
            json!({ "listId": LIST, "email": "ada@example.com", "consentToTrack": "Yes" });
        for (key, value) in extra.as_object().unwrap() {
            body[key] = value.clone();
        }
        body
    };
    for (body, expected) in [
        (base(json!({ "listId": " " })), "listId must not be empty"),
        (
            base(json!({ "email": "ada" })),
            "email: \"ada\" is not an email address",
        ),
        (
            base(json!({ "newEmail": "x" })),
            "newEmail: \"x\" is not an email address",
        ),
        (
            base(json!({ "customFields": { " [] ": "x" } })),
            "customFields keys must not be empty",
        ),
        (
            base(json!({ "customFields": { "a": { "b": 1 } } })),
            "customFields.a takes text, a number, a list of them or null",
        ),
        (
            base(json!({ "customFields": { "a": [[1]] } })),
            "customFields.a takes text",
        ),
        (
            base(json!({ "customFields": { "a": "x".repeat(251) } })),
            "customFields.a is longer than 250 characters",
        ),
        (
            base(json!({ "consentToTrack": "maybe" })),
            "body: unknown variant",
        ),
    ] {
        refuses("saveSubscriber", &body, expected);
    }
}

#[test]
fn remove_subscriber_unsubscribes_or_deletes() {
    let mut transport = answering(&[String::new(), String::new()]);
    let out = ok(
        "removeSubscriber",
        &json!({ "listId": LIST, "email": "sam@example.com" }),
        &mut transport,
    );
    assert_eq!(out["state"], "Unsubscribed");
    let out = ok(
        "removeSubscriber",
        &json!({ "listId": format!(" {LIST} "), "email": "sam@example.com", "delete": true }),
        &mut transport,
    );
    assert_eq!(
        out,
        json!({ "listId": LIST, "email": "sam@example.com", "state": "Deleted" })
    );
    assert_eq!(
        sent(&transport),
        [
            format!("POST /subscribers/{LIST}/unsubscribe.json"),
            format!("DELETE /subscribers/{LIST}.json?email=sam%40example.com"),
        ]
    );
    assert_eq!(
        transport.body(0),
        json!({ "EmailAddress": "sam@example.com" })
    );
    let mut transport = FakeTransport::answering([(
        400,
        r#"{"Code":203,"Message":"Subscriber not in list or has already been removed."}"#,
    )]);
    let text = error_of(call(
        "removeSubscriber",
        &json!({ "listId": LIST, "email": "sam@example.com" }),
        &mut transport,
    ));
    assert!(text.ends_with("(code 203)"), "{text}");
    refuses(
        "removeSubscriber",
        &json!({ "listId": "", "email": "sam@example.com" }),
        "listId must not be empty",
    );
}

#[test]
fn other_refusals_of_a_lookup_are_errors() {
    let body = json!({ "listId": LIST, "email": "ada@example.com" });
    for (answer, text) in [
        ("<html>Bad request</html>", "Campaign Monitor answered 400"),
        (
            r#"{"Message":"Bad request"}"#,
            "Campaign Monitor answered 400: Bad request",
        ),
    ] {
        let mut transport = FakeTransport::answering([(400, answer)]);
        assert_eq!(
            error_of(call("findSubscribers", &body, &mut transport)),
            text
        );
    }
    let mut transport =
        FakeTransport::new([Err(mesher_sdk::http::HttpError::Transport("down".into()))]);
    assert_eq!(
        call("findSubscribers", &body, &mut transport),
        Err(mesher_sdk::ConnectorError::Upstream(
            "request failed: down".into()
        ))
    );
    let mut transport = FakeTransport::answering([(500, "")]);
    let text = error_of(call(
        "findSubscribers",
        &json!({ "listId": LIST }),
        &mut transport,
    ));
    assert_eq!(text, "Campaign Monitor answered 500");
}
