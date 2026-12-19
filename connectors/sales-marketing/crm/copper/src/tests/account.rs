// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use serde_json::json;

use super::*;

/// What Copper answers for each section, in the order they are fetched.
pub(crate) fn sections() -> Vec<String> {
    [
        json!({ "id": 10049, "name": "Acme Sales" }),
        json!({ "id": 137658, "name": "Jo Park", "email": "jo@acme.example" }),
        json!([{ "id": 137658, "name": "Jo Park" }]),
        json!([{ "id": 213214, "name": "Sales", "stages": [{ "id": 987790, "name": "Qualified" }] }]),
        json!([{ "id": 208231, "name": "New" }]),
        json!([{ "id": 331242, "name": "Email" }]),
        json!([{ "id": 75341, "name": "Price" }]),
        json!([{ "id": 451490, "name": "Potential Customer" }]),
        json!({
            "user": [{ "id": 0, "category": "user", "name": "Note" }],
            "system": [{ "id": 1, "category": "system", "name": "Property Changed" }]
        }),
        json!([{ "id": 100764, "name": "Source detail", "data_type": "String" }]),
    ]
    .iter()
    .map(Value::to_string)
    .collect()
}

#[test]
fn gives_every_section_by_default() {
    let mut transport = answering(&sections());
    let answer = ok("getAccount", &json!({}), &mut transport);
    assert_eq!(
        sent(&transport),
        [
            "GET /account",
            "GET /users/me",
            "POST /users/search",
            "GET /pipelines",
            "GET /lead_statuses",
            "GET /customer_sources",
            "GET /loss_reasons",
            "GET /contact_types",
            "GET /activity_types",
            "GET /custom_field_definitions",
        ]
    );
    assert_eq!(
        transport.body(2),
        json!({ "page_size": 200, "page_number": 1 })
    );
    assert_eq!(answer["account"]["name"], "Acme Sales");
    assert_eq!(answer["me"]["id"], 137658);
    assert_eq!(answer["users"][0]["name"], "Jo Park");
    assert_eq!(answer["pipelines"][0]["stages"][0]["name"], "Qualified");
    assert_eq!(answer["leadStatuses"][0]["name"], "New");
    assert_eq!(answer["customerSources"][0]["name"], "Email");
    assert_eq!(answer["lossReasons"][0]["name"], "Price");
    assert_eq!(answer["contactTypes"][0]["name"], "Potential Customer");
    assert_eq!(
        answer["activityTypes"],
        json!([
            { "id": 0, "category": "user", "name": "Note" },
            { "id": 1, "category": "system", "name": "Property Changed" }
        ])
    );
    assert_eq!(answer["customFields"][0]["data_type"], "String");
}

#[test]
fn include_narrows_the_requests() {
    let bodies = sections();
    let mut transport = answering(&[bodies[3].clone(), bodies[8].clone()]);
    let body = json!({ "include": ["activityTypes", "pipelines"] });
    let answer = ok("getAccount", &body, &mut transport);
    assert_eq!(sent(&transport), ["GET /pipelines", "GET /activity_types"]);
    let keys: Vec<&String> = answer.as_object().unwrap().keys().collect();
    assert_eq!(keys, ["pipelines", "activityTypes"]);
    let mut transport = answering(&[r#"{"user":[]}"#.to_owned()]);
    let answer = ok(
        "getAccount",
        &json!({ "include": ["activityTypes"] }),
        &mut transport,
    );
    assert_eq!(answer["activityTypes"], json!([]));
}

#[test]
fn any_refusal_stops_it() {
    fails_at_every_step("getAccount", &json!({}), &sections());
    let mut transport = FakeTransport::answering([(401, UNAUTHORIZED)]);
    assert_eq!(
        error_of(call("getAccount", &json!({}), &mut transport)),
        UNAUTHORIZED_TEXT
    );
}
