// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use mesher_connectors_kit::fake::{FakeSettings, FakeTransport};
use mesher_sdk::http::Method;
use serde_json::json;

use super::{
    PAGE, PAGE_TOKEN, call, call_with, error_of, field, param, path, refused, structured_of,
};

const ACCOUNTS: &str = r#"{"data":[
  {"id":"104729381234567","name":"Example Motors","category":"Car dealership","tasks":["ADVERTISE","MANAGE"],"access_token":"EAAOne"},
  {"id":"104729381234999","name":"Example Bikes","tasks":["ANALYZE"],"access_token":"EAATwo"}
 ],"paging":{"cursors":{"after":"P"},"next":"x"}}"#;

#[test]
fn list_pages_lists_each_page_with_its_forms_read_with_its_own_token() {
    let forms = r#"{"data":[{"id":"987654321098765","name":"Test drive","status":"ACTIVE","leads_count":3}],"paging":{"cursors":{"after":"F"},"next":"x"}}"#;
    let refusal = r#"{"error":{"message":"(#200) No leads access","code":200}}"#;
    let mut transport = FakeTransport::answering([(200, ACCOUNTS), (200, forms), (403, refusal)]);
    let answer = call(
        "listPages",
        &json!({ "limit": 2, "formsPerPage": 5 }),
        &mut transport,
    )
    .unwrap();
    assert_eq!(
        path(&transport, 0),
        "https://graph.facebook.com/v27.0/me/accounts"
    );
    assert_eq!(
        param(&transport, 0, "fields").as_deref(),
        Some("id,name,category,tasks,access_token")
    );
    assert_eq!(param(&transport, 0, "limit").as_deref(), Some("2"));
    assert_eq!(param(&transport, 0, "access_token"), None);
    assert_eq!(
        path(&transport, 1),
        format!("https://graph.facebook.com/v27.0/{PAGE}/leadgen_forms")
    );
    assert_eq!(
        param(&transport, 1, "access_token").as_deref(),
        Some("EAAOne")
    );
    assert_eq!(param(&transport, 1, "limit").as_deref(), Some("5"));
    assert_eq!(
        param(&transport, 1, "fields").as_deref(),
        Some("id,name,status,locale,created_time,leads_count")
    );
    assert_eq!(
        param(&transport, 2, "access_token").as_deref(),
        Some("EAATwo")
    );
    let out = structured_of(&answer);
    assert!(!out.to_string().contains("EAAOne"), "no token comes back");
    assert_eq!(
        out,
        json!({
            "count": 2,
            "pages": [
                { "id": PAGE, "name": "Example Motors", "category": "Car dealership", "tasks": ["ADVERTISE", "MANAGE"],
                  "forms": [ { "id": "987654321098765", "name": "Test drive", "status": "ACTIVE", "leadsCount": 3 } ],
                  "moreForms": true },
                { "id": "104729381234999", "name": "Example Bikes", "tasks": ["ANALYZE"],
                  "formsError": "Facebook answered 403: (#200) No leads access (code 200)" }
            ],
            "next": "P"
        })
    );
}

#[test]
fn list_pages_follows_pages_and_can_skip_forms() {
    let last = r#"{"data":[{"id":"3","name":"Third"}],"paging":{"cursors":{"after":"Q"}}}"#;
    let mut transport = FakeTransport::answering([(200, ACCOUNTS), (200, last)]);
    let input = json!({ "formsPerPage": 0, "after": "O" });
    let answer = call("listPages", &input, &mut transport).unwrap();
    assert_eq!(param(&transport, 0, "after").as_deref(), Some("O"));
    assert_eq!(param(&transport, 0, "limit").as_deref(), Some("100"));
    assert_eq!(param(&transport, 1, "after").as_deref(), Some("P"));
    assert_eq!(param(&transport, 1, "limit").as_deref(), Some("98"));
    assert_eq!(transport.sent.len(), 2);
    let out = structured_of(&answer);
    assert_eq!(out["count"], 3);
    assert_eq!(
        out["pages"][2],
        json!({ "id": "3", "name": "Third", "tasks": [] })
    );
    assert!(out.get("next").is_none());

    let empty = r#"{"data":[],"paging":{"cursors":{"after":"Q"},"next":"x"}}"#;
    let mut transport = FakeTransport::answering([(200, empty)]);
    let answer = call("listPages", &json!({ "after": " " }), &mut transport).unwrap();
    assert_eq!(param(&transport, 0, "after"), None);
    assert_eq!(structured_of(&answer), json!({ "count": 0, "pages": [] }));
}

#[test]
fn list_pages_reads_forms_with_the_stored_token_when_a_page_has_none() {
    let accounts = r#"{"data":[{"id":"5","name":"Five"}]}"#;
    let forms = r#"{"data":[]}"#;
    let mut transport = FakeTransport::answering([(200, accounts), (200, forms)]);
    let answer = call("listPages", &json!({}), &mut transport).unwrap();
    assert_eq!(param(&transport, 1, "access_token"), None);
    assert_eq!(param(&transport, 1, "limit").as_deref(), Some("25"));
    assert_eq!(
        structured_of(&answer)["pages"][0],
        json!({ "id": "5", "name": "Five", "tasks": [], "forms": [], "moreForms": false })
    );
}

#[test]
fn list_pages_refuses_bad_limits_and_passes_on_refusals() {
    for (input, needle) in [
        (json!({ "limit": 0 }), "limit"),
        (json!({ "limit": 501 }), "limit"),
        (json!({ "formsPerPage": 101 }), "formsPerPage"),
    ] {
        let answer = call("listPages", &input, &mut FakeTransport::default());
        assert!(refused(&answer, needle), "{input}: {answer:?}");
    }
    let refusal = r#"{"error":{"message":"(#100) Tried accessing nonexisting field (accounts) on node type (Page)","code":100}}"#;
    let mut transport = FakeTransport::answering([(400, refusal)]);
    let answer = call("listPages", &json!({}), &mut transport).unwrap();
    assert!(error_of(&answer).contains("nonexisting field (accounts)"));
}

const APPS: &str = r#"{"data":[
  {"id":"777","name":"Other CRM","subscribed_fields":["leadgen"]},
  {"id":"1234","name":"Our app","subscribed_fields":["feed"]}]}"#;

fn app_settings() -> FakeSettings {
    FakeSettings::new([("client_id", "1234")])
}

#[test]
fn lead_webhook_only_looks_without_subscribe() {
    let mut transport = FakeTransport::answering([(200, PAGE_TOKEN), (200, APPS)]);
    let answer = call_with(
        "leadWebhook",
        &json!({ "pageId": PAGE }),
        &mut transport,
        &app_settings(),
    )
    .unwrap();
    assert_eq!(
        path(&transport, 1),
        format!("https://graph.facebook.com/v27.0/{PAGE}/subscribed_apps")
    );
    assert_eq!(
        param(&transport, 1, "fields").as_deref(),
        Some("id,name,subscribed_fields")
    );
    assert_eq!(
        param(&transport, 1, "access_token").as_deref(),
        Some("EAAPage")
    );
    assert_eq!(transport.sent.len(), 2);
    assert_eq!(
        structured_of(&answer),
        json!({
            "pageId": PAGE, "appId": "1234", "subscribed": false, "changed": false, "fields": ["feed"],
            "apps": [ { "id": "777", "name": "Other CRM", "fields": ["leadgen"] }, { "id": "1234", "name": "Our app", "fields": ["feed"] } ]
        })
    );

    // Without an app id it lists the apps and says nothing of its own.
    let mut transport = FakeTransport::answering([(200, PAGE_TOKEN), (200, APPS)]);
    let answer = call("leadWebhook", &json!({ "pageId": PAGE }), &mut transport).unwrap();
    let out = structured_of(&answer);
    assert!(
        out.get("appId").is_none() && out.get("subscribed").is_none(),
        "{out}"
    );
    assert_eq!(out["fields"], json!([]));
}

#[test]
fn lead_webhook_subscribes_keeping_the_other_fields() {
    let mut transport =
        FakeTransport::answering([(200, PAGE_TOKEN), (200, APPS), (200, r#"{"success":true}"#)]);
    let input = json!({ "pageId": PAGE, "subscribe": true });
    let answer = call_with("leadWebhook", &input, &mut transport, &app_settings()).unwrap();
    assert_eq!(transport.sent[2].method, Method::Post);
    assert_eq!(
        param(&transport, 2, "access_token").as_deref(),
        Some("EAAPage")
    );
    assert_eq!(
        field(&transport, 2, "subscribed_fields").as_deref(),
        Some("feed,leadgen")
    );
    let out = structured_of(&answer);
    assert_eq!(out["subscribed"], true);
    assert_eq!(out["changed"], true);
    assert_eq!(out["fields"], json!(["feed", "leadgen"]));
    assert_eq!(out["apps"][1]["fields"], json!(["feed", "leadgen"]));

    // An app not yet on the Page is added.
    let mut transport = FakeTransport::answering([
        (200, PAGE_TOKEN),
        (200, r#"{"data":[]}"#),
        (200, r#"{"success":true}"#),
    ]);
    let input = json!({ "pageId": PAGE, "subscribe": true, "appId": "999" });
    let answer = call_with("leadWebhook", &input, &mut transport, &app_settings()).unwrap();
    assert_eq!(
        field(&transport, 2, "subscribed_fields").as_deref(),
        Some("leadgen")
    );
    assert_eq!(
        structured_of(&answer)["apps"],
        json!([ { "id": "999", "fields": ["leadgen"] } ])
    );

    // Already subscribed: nothing changes.
    let mut transport = FakeTransport::answering([(200, PAGE_TOKEN), (200, APPS)]);
    let input = json!({ "pageId": PAGE, "subscribe": true, "appId": "777" });
    let answer = call("leadWebhook", &input, &mut transport).unwrap();
    assert_eq!(transport.sent.len(), 2);
    assert_eq!(structured_of(&answer)["changed"], false);
    assert_eq!(structured_of(&answer)["subscribed"], true);
}

#[test]
fn lead_webhook_unsubscribes_and_removes_an_app_left_with_nothing() {
    let apps = r#"{"data":[{"id":"1234","subscribed_fields":["leadgen","feed"]}]}"#;
    let mut transport =
        FakeTransport::answering([(200, PAGE_TOKEN), (200, apps), (200, r#"{"success":true}"#)]);
    let input = json!({ "pageId": PAGE, "subscribe": false });
    let answer = call_with("leadWebhook", &input, &mut transport, &app_settings()).unwrap();
    assert_eq!(transport.sent[2].method, Method::Post);
    assert_eq!(
        field(&transport, 2, "subscribed_fields").as_deref(),
        Some("feed")
    );
    assert_eq!(structured_of(&answer)["fields"], json!(["feed"]));

    let apps = r#"{"data":[{"id":"1234","subscribed_fields":["leadgen"]}]}"#;
    let mut transport =
        FakeTransport::answering([(200, PAGE_TOKEN), (200, apps), (200, r#"{"success":true}"#)]);
    let answer = call_with("leadWebhook", &input, &mut transport, &app_settings()).unwrap();
    assert_eq!(transport.sent[2].method, Method::Delete);
    assert_eq!(
        path(&transport, 2),
        format!("https://graph.facebook.com/v27.0/{PAGE}/subscribed_apps")
    );
    assert_eq!(
        param(&transport, 2, "access_token").as_deref(),
        Some("EAAPage")
    );
    assert_eq!(
        structured_of(&answer),
        json!({ "pageId": PAGE, "appId": "1234", "subscribed": false, "changed": true, "fields": [], "apps": [] })
    );

    // Not subscribed: nothing changes.
    let mut transport = FakeTransport::answering([(200, PAGE_TOKEN), (200, r#"{"data":[]}"#)]);
    let answer = call_with("leadWebhook", &input, &mut transport, &app_settings()).unwrap();
    assert_eq!(structured_of(&answer)["changed"], false);
}

#[test]
fn lead_webhook_says_when_graph_does_not_confirm() {
    let mut transport = FakeTransport::answering([
        (200, PAGE_TOKEN),
        (200, APPS),
        (200, r#"{"success":false}"#),
    ]);
    let input = json!({ "pageId": PAGE, "subscribe": true });
    let answer = call_with("leadWebhook", &input, &mut transport, &app_settings()).unwrap();
    assert!(error_of(&answer).contains("did not change"));

    let apps = r#"{"data":[{"id":"1234","subscribed_fields":["leadgen"]}]}"#;
    let mut transport = FakeTransport::answering([
        (200, PAGE_TOKEN),
        (200, apps),
        (200, r#"{"success":false}"#),
    ]);
    let input = json!({ "pageId": PAGE, "subscribe": false });
    let answer = call_with("leadWebhook", &input, &mut transport, &app_settings()).unwrap();
    assert!(error_of(&answer).contains("did not change"));
}

#[test]
fn lead_webhook_refuses_bad_input() {
    for (input, needle) in [
        (json!({ "pageId": "x" }), "pageId"),
        (json!({ "pageId": PAGE, "appId": "x" }), "appId"),
        (json!({ "pageId": PAGE, "subscribe": true }), "app_id input"),
    ] {
        let answer = call("leadWebhook", &input, &mut FakeTransport::default());
        assert!(refused(&answer, needle), "{input}: {answer:?}");
    }
}
