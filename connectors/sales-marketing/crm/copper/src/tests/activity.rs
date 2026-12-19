// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use serde_json::json;

use super::*;

fn types() -> String {
    json!({
        "user": [
            { "id": 0, "category": "user", "name": "Note", "is_disabled": false },
            { "id": 190711, "category": "user", "name": "Phone Call", "is_disabled": false },
            { "id": 190712, "category": "user", "name": "Meeting", "is_disabled": false },
            { "id": 190713, "category": "user", "name": "Fax", "is_disabled": true }
        ],
        "system": [
            { "id": 1, "category": "system", "name": "Property Changed" },
            { "id": 3, "category": "system", "name": "Pipeline Stage Changed" }
        ]
    })
    .to_string()
}

fn logged(id: u64) -> String {
    json!({
        "id": 3064242301_u64,
        "parent": { "id": 4956209, "type": "opportunity" },
        "type": { "id": id, "category": "user" },
        "details": "Security review booked for Monday.",
        "activity_date": 1798500000
    })
    .to_string()
}

#[test]
fn logs_a_note_unless_told_otherwise() {
    for kind in [None, Some(json!("note")), Some(json!(0)), Some(json!("0"))] {
        let mut transport = answering(&[logged(0)]);
        let mut body = json!({
            "parent": { "type": "opportunity", "id": 4956209 },
            "details": "Security review booked for Monday."
        });
        if let Some(kind) = kind {
            body["type"] = kind;
        }
        let answer = ok("logActivity", &body, &mut transport);
        assert_eq!(sent(&transport), ["POST /activities"]);
        assert_eq!(
            transport.body(0),
            json!({
                "parent": { "type": "opportunity", "id": 4956209 },
                "type": { "category": "user", "id": 0 },
                "details": "Security review booked for Monday."
            })
        );
        assert_eq!(
            answer["activity"]["type"],
            json!({ "id": 0, "category": "user", "name": "Note" })
        );
    }
}

#[test]
fn logs_a_call_by_type_name_at_a_given_time() {
    let mut transport = answering(&[types(), logged(190711)]);
    let body = json!({
        "parent": { "type": "person", "id": 27140359 },
        "type": "phone call",
        "details": "Demo call: wants SSO before signing.",
        "activityDate": "2026-12-18T15:00:00Z"
    });
    let answer = ok("logActivity", &body, &mut transport);
    assert_eq!(
        sent(&transport),
        ["GET /activity_types", "POST /activities"]
    );
    assert_eq!(
        transport.body(1),
        json!({
            "parent": { "type": "person", "id": 27140359 },
            "type": { "category": "user", "id": 190711 },
            "details": "Demo call: wants SSO before signing.",
            "activity_date": 1_797_606_000
        })
    );
    assert_eq!(answer["activity"]["type"]["name"], "Phone Call");
    let mut transport = answering(&[types(), r#"{"id":1,"type":null}"#.to_owned()]);
    let body = json!({ "parent": { "type": "lead", "id": 1 }, "type": 190712, "details": "Met" });
    let answer = ok("logActivity", &body, &mut transport);
    assert_eq!(answer["activity"], json!({ "id": 1, "type": null }));
}

#[test]
fn a_disabled_or_unknown_type_lists_the_enabled_ones() {
    for kind in ["Fax", "Property Changed", "Lunch"] {
        let mut transport = answering(&[types()]);
        let body = json!({ "parent": { "type": "person", "id": 1 }, "type": kind, "details": "x" });
        assert_eq!(
            error_of(call("logActivity", &body, &mut transport)),
            format!(
                "no enabled user activity type {kind:?}; there is: Note (0), Phone Call (190711), Meeting (190712)"
            )
        );
    }
}

#[test]
fn logging_refuses_no_details_a_bad_date_or_parent() {
    let mut transport = FakeTransport::default();
    for (body, message) in [
        (
            json!({ "parent": { "type": "person", "id": 1 }, "details": " " }),
            "details: say what happened".to_owned(),
        ),
        (
            json!({ "parent": { "type": "person", "id": 1 }, "details": "x", "activityDate": "yesterday" }),
            "activityDate must be Unix seconds or an ISO 8601 date such as 2026-12-22 or 2026-12-22T17:00:00Z, not \"yesterday\"".to_owned(),
        ),
    ] {
        assert_eq!(invalid_of(call("logActivity", &body, &mut transport)), message);
    }
    let body = json!({ "parent": { "type": "deal", "id": 1 }, "details": "x" });
    let message = invalid_of(call("logActivity", &body, &mut transport));
    assert!(message.contains("unknown variant `deal`"), "{message}");
    assert_eq!(transport.sent.len(), 0);
}

#[test]
fn logging_stops_at_any_refusal() {
    let body =
        json!({ "parent": { "type": "person", "id": 1 }, "type": "Meeting", "details": "x" });
    fails_at_every_step("logActivity", &body, &[types(), logged(190712)]);
}

#[test]
fn finds_activities_by_record_type_and_dates_with_type_names() {
    let activities = json!([
        { "id": 1, "type": { "id": 190711, "category": "user" } },
        { "id": 2, "type": { "id": 3, "category": "system" } }
    ]);
    let mut transport = FakeTransport::new([
        Ok(response(200, &types())),
        Ok(with_total(&activities, "3")),
    ]);
    let body = json!({
        "parent": { "type": "person", "id": 27140359 },
        "types": ["Phone Call", 3],
        "from": "2026-12-14",
        "to": 1_798_847_999,
        "pageSize": 2
    });
    let answer = ok("findActivities", &body, &mut transport);
    assert_eq!(
        sent(&transport),
        ["GET /activity_types", "POST /activities/search"]
    );
    assert_eq!(
        transport.body(1),
        json!({
            "parent": { "type": "person", "id": 27140359 },
            "minimum_activity_date": 1_797_206_400,
            "maximum_activity_date": 1_798_847_999,
            "activity_types": [
                { "id": 190711, "category": "user" },
                { "id": 3, "category": "system" }
            ],
            "page_number": 1,
            "page_size": 2
        })
    );
    assert_eq!(
        answer,
        json!({
            "page": 1,
            "pageSize": 2,
            "more": true,
            "activities": [
                { "id": 1, "type": { "id": 190711, "category": "user", "name": "Phone Call" } },
                { "id": 2, "type": { "id": 3, "category": "system", "name": "Pipeline Stage Changed" } }
            ]
        })
    );
}

#[test]
fn finds_every_activity_of_the_account() {
    let mut transport = answering(&[types(), "[]".to_owned()]);
    let answer = ok("findActivities", &json!({ "page": 3 }), &mut transport);
    assert_eq!(
        transport.body(1),
        json!({ "page_number": 3, "page_size": 20 })
    );
    assert_eq!(answer["more"], false);
}

#[test]
fn finding_refuses_unknown_types_bad_dates_and_paging() {
    let mut transport = answering(&[types()]);
    let body = json!({ "types": ["Lunch"] });
    assert_eq!(
        error_of(call("findActivities", &body, &mut transport)),
        "no activity type \"Lunch\"; there is: Note (0), Phone Call (190711), Meeting (190712), Fax (190713), Property Changed (1), Pipeline Stage Changed (3)"
    );
    let mut transport = FakeTransport::default();
    for (body, message) in [
        (
            json!({ "from": true }),
            "from must be Unix seconds or an ISO 8601 date such as 2026-12-22 or 2026-12-22T17:00:00Z, not true",
        ),
        (
            json!({ "to": "later" }),
            "to must be Unix seconds or an ISO 8601 date such as 2026-12-22 or 2026-12-22T17:00:00Z, not \"later\"",
        ),
        (json!({ "pageSize": 500 }), "pageSize must be 1 to 200"),
    ] {
        assert_eq!(
            invalid_of(call("findActivities", &body, &mut transport)),
            message
        );
    }
    assert_eq!(transport.sent.len(), 0);
}

#[test]
fn finding_stops_at_any_refusal() {
    fails_at_every_step("findActivities", &json!({}), &[types(), "[]".to_owned()]);
}
