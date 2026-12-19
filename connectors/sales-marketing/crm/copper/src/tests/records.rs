// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use serde_json::json;

use super::*;

fn person() -> Value {
    json!({
        "id": 27140359,
        "name": "Jane Doe",
        "emails": [{ "email": "jane@acme.example", "category": "work" }],
        "custom_fields": [
            { "custom_field_definition_id": 100764, "value": "Webinar" },
            { "custom_field_definition_id": 126240, "value": 167776 },
            { "custom_field_definition_id": 126241, "value": [167780, 167781] },
            { "custom_field_definition_id": 126242, "value": [167790, 9] },
            { "custom_field_definition_id": 126243, "value": [] },
            { "custom_field_definition_id": 126244, "value": null },
            { "custom_field_definition_id": 999, "value": 5 }
        ]
    })
}

fn definitions() -> Value {
    json!([
        { "id": 100764, "name": "Source detail", "data_type": "String" },
        { "id": 126240, "name": "Tier", "data_type": "Dropdown",
          "options": [{ "id": 167776, "name": "Gold" }] },
        { "id": 126241, "name": "Products", "data_type": "MultiSelect",
          "options": [{ "id": 167780, "name": "CRM" }, { "id": 167781, "name": "API" }] },
        { "id": 126242, "name": "Regions", "data_type": "MultiSelect",
          "options": [{ "id": 167790, "name": "EU" }] }
    ])
}

fn types() -> Value {
    json!({
        "user": [{ "id": 190711, "category": "user", "name": "Phone Call" }],
        "system": [{ "id": 1, "category": "system", "name": "Property Changed" }]
    })
}

/// Copper's answers to a full `getRecord` of a person, in order.
fn full_record() -> Vec<String> {
    [
        person(),
        definitions(),
        json!([
            { "id": 13349319, "type": "company" },
            { "id": 4956209, "type": "opportunity" },
            { "id": 81449125, "type": "task" },
            { "id": 81449126, "type": "task" },
            { "id": 55, "type": "file" }
        ]),
        json!([{ "id": 13349319, "name": "Acme" }]),
        json!([{ "id": 4956209, "name": "Acme - 50 seats" }]),
        json!([{ "id": 81449125, "name": "Call back" }, { "id": 81449126, "name": "Send quote" }]),
        types(),
        json!([
            { "id": 1, "type": { "id": 190711, "category": "user" }, "details": "Demo call" },
            { "id": 2, "type": { "id": 1, "category": "system" } },
            { "id": 3, "type": { "id": 7, "category": "user" } },
            { "id": 4, "type": null }
        ]),
    ]
    .iter()
    .map(Value::to_string)
    .collect()
}

#[test]
fn find_records_sends_copper_filters_with_paging_and_dates_in_seconds() {
    let records = json!([{ "id": 1 }, { "id": 2 }]);
    let mut transport = FakeTransport::new([Ok(with_total(&records, "5"))]);
    let body = json!({
        "type": "task",
        "filters": { "statuses": ["Open"], "maximum_due_date": "2026-12-22" },
        "page": 2,
        "pageSize": 2,
        "sortBy": "due_date",
        "sortDirection": "desc"
    });
    let answer = ok("findRecords", &body, &mut transport);
    assert_eq!(sent(&transport), ["POST /tasks/search"]);
    assert_eq!(
        transport.body(0),
        json!({
            "statuses": ["Open"],
            "maximum_due_date": 1_797_897_600,
            "page_number": 2,
            "page_size": 2,
            "sort_by": "due_date",
            "sort_direction": "desc"
        })
    );
    assert_eq!(
        answer,
        json!({ "type": "task", "page": 2, "pageSize": 2, "more": true, "records": records, "total": 5 })
    );
}

#[test]
fn find_records_without_a_total_pages_by_fullness() {
    let mut transport = answering(&["[]".to_owned()]);
    let body = json!({ "type": "person", "sortDirection": "asc" });
    let answer = ok("findRecords", &body, &mut transport);
    assert_eq!(
        transport.body(0),
        json!({ "page_number": 1, "page_size": 20, "sort_direction": "asc" })
    );
    assert_eq!(
        answer,
        json!({ "type": "person", "page": 1, "pageSize": 20, "more": false, "records": [] })
    );
    let mut transport = FakeTransport::new([Ok(with_total(&json!([]), "many"))]);
    let answer = ok("findRecords", &json!({ "type": "company" }), &mut transport);
    assert!(answer.get("total").is_none());
    assert_eq!(sent(&transport), ["POST /companies/search"]);
}

#[test]
fn find_records_refuses_paging_in_filters_and_bad_dates() {
    let mut transport = FakeTransport::default();
    for (filters, message) in [
        (
            json!({ "page_size": 5 }),
            "filters.page_size: give page, pageSize, sortBy and sortDirection on their own",
        ),
        (
            json!({ "minimum_created_date": "last week" }),
            "minimum_created_date must be Unix seconds or an ISO 8601 date such as 2026-12-22 or 2026-12-22T17:00:00Z, not \"last week\"",
        ),
    ] {
        let body = json!({ "type": "lead", "filters": filters });
        assert_eq!(
            invalid_of(call("findRecords", &body, &mut transport)),
            message
        );
    }
    let body = json!({ "type": "lead", "page": 0 });
    assert_eq!(
        invalid_of(call("findRecords", &body, &mut transport)),
        "page counts from 1"
    );
    assert_eq!(transport.sent.len(), 0);
}

#[test]
fn get_record_reads_custom_fields_by_name_related_records_and_activities() {
    let mut transport = answering(&full_record());
    let body = json!({ "type": "person", "id": 27140359, "activities": 5 });
    let answer = ok("getRecord", &body, &mut transport);
    assert_eq!(
        sent(&transport),
        [
            "GET /people/27140359",
            "GET /custom_field_definitions",
            "GET /people/27140359/related",
            "POST /companies/search",
            "POST /opportunities/search",
            "POST /tasks/search",
            "GET /activity_types",
            "POST /activities/search",
        ]
    );
    assert_eq!(
        transport.body(5),
        json!({ "ids": [81449125, 81449126], "page_size": 2, "page_number": 1 })
    );
    assert_eq!(
        transport.body(7),
        json!({ "parent": { "type": "person", "id": 27140359 }, "page_size": 5, "page_number": 1 })
    );
    assert_eq!(
        answer["customFields"],
        json!([
            { "id": 100764, "name": "Source detail", "type": "String", "value": "Webinar" },
            { "id": 126240, "name": "Tier", "type": "Dropdown", "value": 167776, "label": "Gold" },
            { "id": 126241, "name": "Products", "type": "MultiSelect", "value": [167780, 167781], "label": ["CRM", "API"] },
            { "id": 126242, "name": "Regions", "type": "MultiSelect", "value": [167790, 9] },
            { "id": 999, "name": "", "type": "", "value": 5 }
        ])
    );
    assert_eq!(answer["related"]["company"][0]["name"], "Acme");
    assert_eq!(answer["related"]["opportunity"][0]["id"], 4956209);
    assert_eq!(answer["related"]["task"].as_array().unwrap().len(), 2);
    assert_eq!(
        answer["related"]["other"],
        json!([{ "id": 55, "type": "file" }])
    );
    assert_eq!(
        answer["activities"],
        json!([
            { "id": 1, "type": { "id": 190711, "category": "user", "name": "Phone Call" }, "details": "Demo call" },
            { "id": 2, "type": { "id": 1, "category": "system", "name": "Property Changed" } },
            { "id": 3, "type": { "id": 7, "category": "user", "name": "" } },
            { "id": 4, "type": null }
        ])
    );
    assert_eq!(answer["record"]["name"], "Jane Doe");
    assert_eq!(answer["type"], "person");
}

#[test]
fn get_record_any_refusal_stops_it() {
    let body = json!({ "type": "person", "id": 27140359, "activities": 5 });
    fails_at_every_step("getRecord", &body, &full_record());
}

#[test]
fn get_record_finds_a_person_by_email_alone() {
    let mut transport = answering(&[json!({ "id": 9, "custom_fields": [] }).to_string()]);
    let body = json!({ "type": "person", "email": " jane@acme.example ", "related": false, "activities": 0 });
    let answer = ok("getRecord", &body, &mut transport);
    assert_eq!(sent(&transport), ["POST /people/fetch_by_email"]);
    assert_eq!(transport.body(0), json!({ "email": "jane@acme.example" }));
    assert_eq!(
        answer,
        json!({ "type": "person", "record": { "id": 9, "custom_fields": [] } })
    );
}

#[test]
fn get_record_gives_a_lead_no_related_records_and_tolerates_none() {
    let mut transport = answering(&[
        json!({ "id": 7, "custom_fields": "odd" }).to_string(),
        types().to_string(),
        "[]".to_owned(),
    ]);
    let answer = ok(
        "getRecord",
        &json!({ "type": "lead", "id": 7 }),
        &mut transport,
    );
    assert_eq!(
        sent(&transport),
        [
            "GET /leads/7",
            "GET /activity_types",
            "POST /activities/search"
        ]
    );
    assert_eq!(transport.body(2)["page_size"], 10);
    assert_eq!(answer["activities"], json!([]));
    assert!(answer.get("related").is_none());
    let mut transport = answering(&[json!({ "id": 3 }).to_string(), "[]".to_owned()]);
    let body = json!({ "type": "project", "id": 3, "activities": 0 });
    let answer = ok("getRecord", &body, &mut transport);
    assert_eq!(
        sent(&transport),
        ["GET /projects/3", "GET /projects/3/related"]
    );
    assert_eq!(answer["related"], json!({}));
}

#[test]
fn get_record_refuses_what_it_cannot_look_up() {
    let mut transport = FakeTransport::default();
    for (body, message) in [
        (
            json!({ "type": "company", "email": "a@b.example" }),
            "email finds people only: give the id",
        ),
        (
            json!({ "type": "person" }),
            "give the record's id, or a person's email",
        ),
        (
            json!({ "type": "person", "id": 1, "email": "a@b.example" }),
            "give the record's id, or a person's email",
        ),
        (
            json!({ "type": "person", "id": 1, "activities": 201 }),
            "activities must be 0 to 200",
        ),
    ] {
        assert_eq!(
            invalid_of(call("getRecord", &body, &mut transport)),
            message
        );
    }
    assert_eq!(transport.sent.len(), 0);
}

#[test]
fn save_record_creates_with_dates_in_seconds() {
    let task = json!({ "id": 81449125, "name": "Send the security questionnaire" });
    let mut transport = answering(&[task.to_string()]);
    let body = json!({
        "type": "task",
        "fields": {
            "name": "Send the security questionnaire",
            "related_resource": { "type": "opportunity", "id": 4956209 },
            "due_date": "2026-12-22T17:00:00Z"
        }
    });
    let answer = ok("saveRecord", &body, &mut transport);
    assert_eq!(sent(&transport), ["POST /tasks"]);
    assert_eq!(
        transport.body(0),
        json!({
            "name": "Send the security questionnaire",
            "related_resource": { "type": "opportunity", "id": 4956209 },
            "due_date": 1_797_958_800
        })
    );
    assert_eq!(
        answer,
        json!({ "type": "task", "action": "created", "record": task })
    );
}

#[test]
fn save_record_updates_by_id() {
    let mut transport = answering(&[json!({ "id": 5, "status": "Completed" }).to_string()]);
    let body = json!({ "type": "task", "id": 5, "fields": { "status": "Completed" } });
    let answer = ok("saveRecord", &body, &mut transport);
    assert_eq!(sent(&transport), ["PUT /tasks/5"]);
    assert_eq!(transport.body(0), json!({ "status": "Completed" }));
    assert_eq!(answer["action"], "updated");
}

#[test]
fn save_record_upserts_a_lead() {
    let mut transport = answering(&[json!({ "id": 8982702 }).to_string()]);
    let body = json!({
        "type": "lead",
        "match": { "field": "email", "value": "sam@globex.example" },
        "fields": { "name": "Sam Lee" }
    });
    let answer = ok("saveRecord", &body, &mut transport);
    assert_eq!(sent(&transport), ["PUT /leads/upsert"]);
    assert_eq!(
        transport.body(0),
        json!({
            "properties": { "name": "Sam Lee" },
            "match": { "field_name": "email", "field_value": "sam@globex.example" }
        })
    );
    assert_eq!(answer["action"], "upserted");
    let mut transport = FakeTransport::answering([(
        422,
        r#"{"success":false,"status":422,"message":"Multiple matches found: 1, 2"}"#,
    )]);
    assert_eq!(
        error_of(call("saveRecord", &body, &mut transport)),
        "Copper answered 422: Multiple matches found: 1, 2"
    );
}

#[test]
fn save_record_finds_updates_or_creates_a_person_by_email() {
    let jane = json!({ "id": 27140359, "name": "Jane Doe" });
    let matching = json!({ "field": "email", "value": " jane@acme.example " });

    let mut transport = answering(&[jane.to_string()]);
    let body = json!({ "type": "person", "match": matching });
    let answer = ok("saveRecord", &body, &mut transport);
    assert_eq!(sent(&transport), ["POST /people/fetch_by_email"]);
    assert_eq!(transport.body(0), json!({ "email": "jane@acme.example" }));
    assert_eq!(answer["action"], "found");

    let mut transport = answering(&[jane.to_string(), jane.to_string()]);
    let body = json!({ "type": "person", "match": matching, "fields": { "title": "CTO" } });
    let answer = ok("saveRecord", &body, &mut transport);
    assert_eq!(
        sent(&transport),
        ["POST /people/fetch_by_email", "PUT /people/27140359"]
    );
    assert_eq!(transport.body(1), json!({ "title": "CTO" }));
    assert_eq!(answer["action"], "updated");

    let not_found = r#"{"success":false,"status":404,"message":"Resource not found"}"#;
    let created = jane.to_string();
    let mut transport = FakeTransport::answering([(404, not_found), (200, created.as_str())]);
    let body = json!({ "type": "person", "match": matching, "fields": { "name": "Jane Doe" } });
    let answer = ok("saveRecord", &body, &mut transport);
    assert_eq!(
        sent(&transport),
        ["POST /people/fetch_by_email", "POST /people"]
    );
    assert_eq!(
        transport.body(1),
        json!({ "name": "Jane Doe", "emails": [{ "email": "jane@acme.example", "category": "work" }] })
    );
    assert_eq!(answer["action"], "created");

    let mut transport = FakeTransport::answering([(404, not_found), (200, created.as_str())]);
    let emails = json!([{ "email": "jane@acme.example", "category": "personal" }]);
    let body = json!({ "type": "person", "match": matching, "fields": { "name": "Jane", "emails": emails } });
    ok("saveRecord", &body, &mut transport);
    assert_eq!(transport.body(1)["emails"], emails);
}

#[test]
fn save_record_by_email_stops_at_a_refusal_or_an_unreadable_person() {
    let body = json!({ "type": "person", "match": { "field": "email", "value": "a@b.example" } });
    let mut transport = FakeTransport::answering([(401, UNAUTHORIZED)]);
    assert_eq!(
        error_of(call("saveRecord", &body, &mut transport)),
        UNAUTHORIZED_TEXT
    );
    let mut transport = FakeTransport::answering([(200, "[]")]);
    let answer = call("saveRecord", &body, &mut transport);
    assert!(
        matches!(answer, Err(ConnectorError::Upstream(_))),
        "{answer:?}"
    );
    let mut transport = FakeTransport::answering([(404, ""), (500, "")]);
    let body = json!({ "type": "person", "match": { "field": "email", "value": "a@b.example" }, "fields": { "name": "A" } });
    assert_eq!(
        error_of(call("saveRecord", &body, &mut transport)),
        "Copper answered 500"
    );
    let mut transport = FakeTransport::answering([(200, r#"{"id":1}"#), (500, "")]);
    assert_eq!(
        error_of(call("saveRecord", &body, &mut transport)),
        "Copper answered 500"
    );
}

#[test]
fn save_record_refuses_what_copper_would() {
    let mut transport = FakeTransport::default();
    for (body, message) in [
        (
            json!({ "type": "task", "id": 1, "match": { "field": "email", "value": "a" } }),
            "give id or match, not both",
        ),
        (
            json!({ "type": "task", "id": 1 }),
            "fields: nothing to change",
        ),
        (json!({ "type": "task" }), "fields: nothing to create"),
        (
            json!({ "type": "company", "match": { "field": "name", "value": "Acme" } }),
            "match finds a person by email or upserts a lead; save other records by id",
        ),
        (
            json!({ "type": "lead", "match": { "field": "phone", "value": "1" } }),
            "match.field for a lead is email, name or custom",
        ),
        (
            json!({ "type": "person", "match": { "field": "name", "value": "Jane" } }),
            "match for a person is {field: \"email\", value: \"…\"}",
        ),
        (
            json!({ "type": "person", "match": { "field": "email", "value": " " } }),
            "match for a person is {field: \"email\", value: \"…\"}",
        ),
        (
            json!({ "type": "person", "match": { "field": "email", "value": 5 } }),
            "match for a person is {field: \"email\", value: \"…\"}",
        ),
        (
            json!({ "type": "task", "fields": { "due_date": "friday" } }),
            "due_date must be Unix seconds or an ISO 8601 date such as 2026-12-22 or 2026-12-22T17:00:00Z, not \"friday\"",
        ),
    ] {
        assert_eq!(
            invalid_of(call("saveRecord", &body, &mut transport)),
            message,
            "{body}"
        );
    }
    assert_eq!(transport.sent.len(), 0);
}

#[test]
fn every_save_stops_at_a_refusal() {
    let by_email = json!({ "type": "person", "email": "a@b.example" });
    let created = json!({ "type": "company", "fields": { "name": "Acme" } });
    let updated = json!({ "type": "company", "id": 1, "fields": { "name": "Acme" } });
    for (tool, body) in [
        ("getRecord", by_email),
        ("saveRecord", created),
        ("saveRecord", updated),
    ] {
        fails_at_every_step(tool, &body, &["{}".to_owned()]);
    }
    let body = json!({ "type": "person", "match": { "field": "email", "value": "a@b.example" } });
    let mut transport = FakeTransport::new([Err(HttpError::Transport("down".into()))]);
    assert_eq!(
        call("saveRecord", &body, &mut transport),
        Err(ConnectorError::Upstream("request failed: down".into()))
    );
}
