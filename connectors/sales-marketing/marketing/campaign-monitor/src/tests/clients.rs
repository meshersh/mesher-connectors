// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use mesher_connectors_kit::fake::FakeTransport;
use serde_json::{Value, json};

use crate::tests::{
    CLIENT, CLIENT2, LIST, SEGMENT, answering, call, error_of, fails_at_every_step, ok, one_client,
    refuses, sent, two_clients,
};

const LIST2: &str = "99bc35084a5739127a8ab81eae5bd305";

/// The answers of a client's details, lists, segments and templates.
fn client_answers() -> Vec<String> {
    vec![
        json!({
            "ApiKey": "secret-client-key",
            "BasicDetails": {
                "ClientID": CLIENT,
                "CompanyName": "Acme Coffee",
                "TimeZone": "(GMT+10:00) Canberra, Melbourne, Sydney",
            },
            "BillingDetails": { "Credits": 500 },
        })
        .to_string(),
        json!([
            { "ListID": LIST, "Name": "Newsletter" },
            { "ListID": LIST2, "Name": "Customers" },
        ])
        .to_string(),
        json!([{ "ListID": LIST, "SegmentID": SEGMENT, "Title": "Pro plan" }]).to_string(),
        json!([{ "TemplateID": "t1", "Name": "Monthly news" }]).to_string(),
    ]
}

#[test]
fn get_client_finds_the_only_client_and_groups_segments_by_list() {
    let mut answers = vec![one_client()];
    answers.extend(client_answers());
    let mut transport = answering(&answers);
    let out = ok("getClient", &json!({}), &mut transport);
    assert_eq!(
        sent(&transport),
        [
            "GET /clients.json".to_owned(),
            format!("GET /clients/{CLIENT}.json"),
            format!("GET /clients/{CLIENT}/lists.json"),
            format!("GET /clients/{CLIENT}/segments.json"),
            format!("GET /clients/{CLIENT}/templates.json"),
        ]
    );
    assert_eq!(out["clients"][0]["Name"], "Acme Coffee");
    let client = &out["client"];
    assert_eq!(client["CompanyName"], "Acme Coffee");
    assert_eq!(
        client["Lists"][0]["Segments"],
        json!([{ "SegmentID": SEGMENT, "Title": "Pro plan" }])
    );
    assert_eq!(client["Lists"][1]["Segments"], json!([]));
    assert_eq!(client["Templates"][0]["TemplateID"], "t1");
    assert!(!out.to_string().contains("secret-client-key"));
    assert!(client.get("BillingDetails").is_none());
    fails_at_every_step("getClient", &json!({}), &answers);
}

#[test]
fn get_client_with_an_id_skips_the_listing() {
    let mut answers = client_answers();
    answers[0] = json!({}).to_string();
    let mut transport = answering(&answers);
    let out = ok("getClient", &json!({ "clientId": CLIENT2 }), &mut transport);
    assert_eq!(sent(&transport)[0], format!("GET /clients/{CLIENT2}.json"));
    assert_eq!(out["clients"], Value::Null);
    assert_eq!(out["client"]["ClientID"], CLIENT2);
}

#[test]
fn get_client_of_an_agency_lists_its_clients() {
    let mut transport = answering(&[two_clients()]);
    let out = ok("getClient", &json!({ "clientId": " " }), &mut transport);
    assert_eq!(out["client"], Value::Null);
    assert_eq!(out["clients"].as_array().unwrap().len(), 2);
    assert!(
        out["note"]
            .as_str()
            .unwrap()
            .contains(&format!("2 clients: call again with one's clientId (Acme Coffee ({CLIENT}), Bolt Bikes ({CLIENT2}))")),
        "{out}"
    );
    let mut transport = answering(&["[]".to_owned()]);
    let out = ok("getClient", &json!({}), &mut transport);
    assert_eq!(out["note"], "the account has no clients");
}

#[test]
fn get_list_reads_four_things() {
    let answers = [
        json!({ "ListID": LIST, "Title": "Newsletter" }).to_string(),
        json!({ "TotalActiveSubscribers": 4210 }).to_string(),
        json!([{ "Key": "[plan]" }]).to_string(),
        json!([{ "SegmentID": SEGMENT }]).to_string(),
    ];
    let mut transport = answering(&answers);
    let out = ok("getList", &json!({ "listId": LIST }), &mut transport);
    assert_eq!(
        sent(&transport),
        [
            format!("GET /lists/{LIST}.json"),
            format!("GET /lists/{LIST}/stats.json"),
            format!("GET /lists/{LIST}/customfields.json"),
            format!("GET /lists/{LIST}/segments.json"),
        ]
    );
    assert_eq!(out["stats"]["TotalActiveSubscribers"], 4210);
    assert_eq!(out["customFields"][0]["Key"], "[plan]");
    assert_eq!(out["segments"][0]["SegmentID"], SEGMENT);
    fails_at_every_step("getList", &json!({ "listId": LIST }), &answers);
    refuses(
        "getList",
        &json!({ "listId": "  " }),
        "listId must not be empty",
    );
}

#[test]
fn create_list_makes_the_list_and_its_fields() {
    let body = json!({
        "title": " Newsletter ",
        "confirmedOptIn": true,
        "unsubscribePage": "https://acme.example/bye",
        "confirmationSuccessPage": "https://acme.example/thanks",
        "unsubscribeSetting": "OnlyThisList",
        "customFields": [
            { "name": "plan", "dataType": "Text" },
            { "name": "interests", "dataType": "MultiSelectMany", "options": ["news", "events"], "visibleInPreferenceCenter": false },
        ],
    });
    let answers = [
        one_client(),
        json!(LIST).to_string(),
        json!("[plan]").to_string(),
        json!("[interests]").to_string(),
    ];
    let mut transport = answering(&answers);
    let out = ok("createList", &body, &mut transport);
    assert_eq!(
        sent(&transport),
        [
            "GET /clients.json".to_owned(),
            format!("POST /lists/{CLIENT}.json"),
            format!("POST /lists/{LIST}/customfields.json"),
            format!("POST /lists/{LIST}/customfields.json"),
        ]
    );
    assert_eq!(
        transport.body(1),
        json!({
            "Title": "Newsletter",
            "UnsubscribePage": "https://acme.example/bye",
            "UnsubscribeSetting": "OnlyThisList",
            "ConfirmedOptIn": true,
            "ConfirmationSuccessPage": "https://acme.example/thanks",
        })
    );
    assert_eq!(
        transport.body(2),
        json!({ "FieldName": "plan", "DataType": "Text", "VisibleInPreferenceCenter": true })
    );
    assert_eq!(
        transport.body(3),
        json!({
            "FieldName": "interests",
            "DataType": "MultiSelectMany",
            "VisibleInPreferenceCenter": false,
            "Options": ["news", "events"],
        })
    );
    assert_eq!(
        out,
        json!({
            "listId": LIST,
            "clientId": CLIENT,
            "title": "Newsletter",
            "customFields": [
                { "name": "plan", "key": "[plan]" },
                { "name": "interests", "key": "[interests]" },
            ],
        })
    );
    fails_at_every_step("createList", &json!({ "title": "x" }), &answers[..2]);
}

#[test]
fn create_list_says_which_fields_were_made_when_one_fails() {
    let body = json!({
        "clientId": CLIENT,
        "title": "Newsletter",
        "customFields": [{ "name": "plan", "dataType": "Text" }, { "name": "plan", "dataType": "Text" }],
    });
    let mut transport = FakeTransport::answering([
        (201, json!(LIST).to_string().as_str()),
        (201, "\"[plan]\""),
        (400, r#"{"Code":255,"Message":"Field Name Already Exists"}"#),
    ]);
    let text = error_of(call("createList", &body, &mut transport));
    assert_eq!(
        text,
        format!(
            "created the list {LIST} and 1 of its custom fields, but Campaign Monitor answered 400: Field Name Already Exists (code 255)"
        )
    );
    assert_eq!(
        transport.body(0),
        json!({ "Title": "Newsletter", "UnsubscribeSetting": "AllClientLists", "ConfirmedOptIn": false })
    );
    let mut transport = FakeTransport::new([
        Ok(mesher_connectors_kit::fake::response(
            201,
            &json!(LIST).to_string(),
        )),
        Err(mesher_sdk::http::HttpError::Transport("down".into())),
    ]);
    let answer = call("createList", &body, &mut transport);
    assert!(
        matches!(answer, Err(mesher_sdk::ConnectorError::Upstream(_))),
        "{answer:?}"
    );
}

#[test]
fn create_list_refuses_what_campaign_monitor_would() {
    for (body, expected) in [
        (json!({ "title": " " }), "title must not be empty"),
        (
            json!({ "title": "x", "unsubscribeSetting": "Some" }),
            "unsubscribeSetting must be AllClientLists or OnlyThisList",
        ),
        (
            json!({ "title": "x", "customFields": [{ "name": "a", "dataType": "Colour" }] }),
            "dataType must be one of Text",
        ),
        (
            json!({ "title": "x", "customFields": [{ "name": "a", "dataType": "MultiSelectOne" }] }),
            "the MultiSelectOne field \"a\" needs options",
        ),
        (
            json!({ "title": "x", "customFields": [{ "name": "", "dataType": "Text" }] }),
            "customFields[].name must not be empty",
        ),
    ] {
        refuses("createList", &body, expected);
    }
    let mut transport = answering(&[two_clients()]);
    let text = error_of(call("createList", &json!({ "title": "x" }), &mut transport));
    assert!(
        text.starts_with("this account has 2 clients: pass clientId, one of Acme Coffee"),
        "{text}"
    );
    let mut transport = answering(&["[]".to_owned()]);
    let text = error_of(call("createList", &json!({ "title": "x" }), &mut transport));
    assert_eq!(text, "the account has no clients");
}

#[test]
fn create_segment_sends_its_rule_groups() {
    let body = json!({
        "listId": LIST,
        "title": "Pro plan",
        "ruleGroups": [
            { "rules": [{ "ruleType": "[plan]", "clause": "EQUALS pro" }] },
            { "rules": [{ "ruleType": "EmailAddress", "clause": "CONTAINS @example.com" }, { "ruleType": "Name", "clause": "PROVIDED" }] },
        ],
    });
    let answers = [json!(SEGMENT).to_string()];
    let mut transport = answering(&answers);
    let out = ok("createSegment", &body, &mut transport);
    assert_eq!(sent(&transport), [format!("POST /segments/{LIST}.json")]);
    assert_eq!(
        transport.body(0),
        json!({
            "Title": "Pro plan",
            "RuleGroups": [
                { "Rules": [{ "RuleType": "[plan]", "Clause": "EQUALS pro" }] },
                { "Rules": [
                    { "RuleType": "EmailAddress", "Clause": "CONTAINS @example.com" },
                    { "RuleType": "Name", "Clause": "PROVIDED" },
                ] },
            ],
        })
    );
    assert_eq!(
        out,
        json!({ "segmentId": SEGMENT, "listId": LIST, "title": "Pro plan" })
    );
    let mut transport = answering(&answers);
    ok(
        "createSegment",
        &json!({ "listId": LIST, "title": "All" }),
        &mut transport,
    );
    assert_eq!(transport.body(0), json!({ "Title": "All" }));
    for (body, expected) in [
        (
            json!({ "listId": "", "title": "x" }),
            "listId must not be empty",
        ),
        (
            json!({ "listId": LIST, "title": "" }),
            "title must not be empty",
        ),
        (
            json!({ "listId": LIST, "title": "x", "ruleGroups": [{ "rules": [] }] }),
            "every rule group needs at least one rule",
        ),
        (
            json!({ "listId": LIST, "title": "x", "ruleGroups": [{ "rules": [{ "ruleType": " ", "clause": "x" }] }] }),
            "ruleType must not be empty",
        ),
        (
            json!({ "listId": LIST, "title": "x", "ruleGroups": [{ "rules": [{ "ruleType": "Name", "clause": "" }] }] }),
            "clause must not be empty",
        ),
    ] {
        refuses("createSegment", &body, expected);
    }
}

#[test]
fn create_segment_quotes_a_refusal() {
    let mut transport =
        FakeTransport::answering([(400, r#"{"Code":275,"Message":"Duplicate Segment Title"}"#)]);
    let body = json!({ "listId": LIST, "title": "Pro plan" });
    let text = error_of(call("createSegment", &body, &mut transport));
    assert_eq!(
        text,
        "Campaign Monitor answered 400: Duplicate Segment Title (code 275)"
    );
}
