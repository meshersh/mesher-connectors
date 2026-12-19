// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use mesher_connectors_kit::fake::FakeTransport;
use serde_json::{Value, json};

use super::{API, answering, call, error_of, fails_at_every_step, ok, urls, workspaces_body};

fn users_body() -> String {
    json!({ "users": [
        { "email": "jane@acme.example", "id": "1001", "name": "Jane Agent" },
        { "email": "lee@acme.example", "id": 1003, "name": "Lee Manager" },
        { "name": "No Email" },
    ] })
    .to_string()
}

fn scorecards_body() -> String {
    json!({ "data": [
        {
            "basePoints": null, "createdAt": "2026-01-01T00:00:00Z", "groups": [], "id": "111",
            "minTotalPoints": null, "name": "Support Quality", "passThreshold": 80,
            "scoringMode": "WEIGHTED", "updatedAt": "2026-10-15T12:00:00Z", "internal": "dropped",
            "categories": [{
                "name": "Resolution accuracy", "position": 0, "ratingCategoryId": "5002",
                "ratingOptions": [{ "label": "1", "rating": 0 }], "scale": "SCALE_4",
                "skippable": false, "weight": 2, "extra": "dropped",
            }],
        },
        { "id": "112", "name": "Bare" },
    ], "total": 2 })
    .to_string()
}

#[test]
fn list_workspaces_lists_them() {
    let mut transport = answering(&[workspaces_body()]);
    let answer = ok("listWorkspaces", &json!({}), &mut transport);
    assert_eq!(
        answer,
        json!({ "workspaces": [
            { "id": "12345", "name": "Support Team" },
            { "id": "12346", "name": "Sales Team" },
        ] })
    );
}

#[test]
fn list_workspaces_adds_one_workspaces_users_and_scorecards() {
    let mut transport = answering(&[workspaces_body(), users_body(), scorecards_body()]);
    let body = json!({ "workspaceId": 12346, "include": ["users", "scorecards"] });
    let answer = ok("listWorkspaces", &body, &mut transport);
    assert_eq!(
        urls(&transport),
        [
            format!("{API}/export/workspaces"),
            format!("{API}/export/workspace/12346/users"),
            format!("{API}/export/workspace/12346/scorecards"),
        ]
    );
    assert_eq!(
        answer,
        json!({ "workspaces": [{
            "id": "12346",
            "name": "Sales Team",
            "users": [
                { "id": "1001", "name": "Jane Agent", "email": "jane@acme.example" },
                { "id": "1003", "name": "Lee Manager", "email": "lee@acme.example" },
                { "id": "", "name": "No Email", "email": "" },
            ],
            "scorecards": [
                {
                    "id": "111", "name": "Support Quality", "scoringMode": "WEIGHTED",
                    "passThreshold": 80, "basePoints": null, "minTotalPoints": null,
                    "createdAt": "2026-01-01T00:00:00Z", "updatedAt": "2026-10-15T12:00:00Z",
                    "groups": [],
                    "categories": [{
                        "ratingCategoryId": "5002", "name": "Resolution accuracy",
                        "position": 0, "weight": 2, "scale": "SCALE_4", "skippable": false,
                        "ratingOptions": [{ "label": "1", "rating": 0 }],
                    }],
                },
                { "id": "112", "name": "Bare" },
            ],
        }] })
    );
    fails_at_every_step(
        "listWorkspaces",
        &body,
        &[workspaces_body(), users_body(), scorecards_body()],
    );
}

#[test]
fn list_workspaces_says_which_workspaces_there_are_when_one_is_missing() {
    let mut transport = answering(&[workspaces_body()]);
    let answer = call(
        "listWorkspaces",
        &json!({ "workspaceId": "9" }),
        &mut transport,
    );
    assert_eq!(
        error_of(answer),
        "no workspace 9; the account has 12345 (Support Team), 12346 (Sales Team)"
    );
    let mut transport = FakeTransport::answering([(200, r#"{"workspaces":[]}"#)]);
    let answer = call(
        "listWorkspaces",
        &json!({ "workspaceId": "9" }),
        &mut transport,
    );
    assert_eq!(error_of(answer), "no workspace 9; the account has none");
}

#[test]
fn list_workspaces_stops_adding_parts_when_the_budget_runs_out() {
    let many: Vec<Value> = (0..31)
        .map(|n| json!({ "id": n.to_string(), "name": format!("W{n}") }))
        .collect();
    let mut bodies = vec![json!({ "workspaces": many }).to_string()];
    for _ in 0..30 {
        bodies.push(users_body());
        bodies.push(scorecards_body());
    }
    let mut transport = answering(&bodies);
    let body = json!({ "include": ["users", "scorecards"] });
    let answer = ok("listWorkspaces", &body, &mut transport);
    assert_eq!(transport.sent.len(), 61);
    let workspaces = answer["workspaces"].as_array().unwrap();
    assert_eq!(workspaces.len(), 31);
    assert!(workspaces[30].get("users").is_none());
    assert_eq!(
        answer["note"],
        "2 workspace parts were left out to keep the call short: name a workspace with \
         workspaceId"
    );
}

#[test]
fn find_users_matches_names_and_emails_ignoring_case() {
    let mut transport = answering(&[users_body()]);
    let answer = ok("findUsers", &json!({ "query": " JANE " }), &mut transport);
    assert_eq!(transport.sent[0].url, format!("{API}/export/users"));
    assert_eq!(
        answer,
        json!({ "users": [{ "id": "1001", "name": "Jane Agent", "email": "jane@acme.example" }], "count": 1 })
    );
    let mut transport = answering(&[users_body()]);
    let answer = ok("findUsers", &json!({ "query": "lee@" }), &mut transport);
    assert_eq!(answer["count"], 1);
    let mut transport = answering(&[users_body()]);
    let answer = ok(
        "findUsers",
        &json!({ "workspaceId": "12345" }),
        &mut transport,
    );
    assert_eq!(
        transport.sent[0].url,
        format!("{API}/export/workspace/12345/users")
    );
    assert_eq!(answer["count"], 3);
}
