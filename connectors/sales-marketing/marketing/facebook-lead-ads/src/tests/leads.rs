// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use mesher_connectors_kit::fake::{FakeTransport, response};
use mesher_sdk::http::{HttpError, Method};
use serde_json::json;

use super::{FORM, PAGE, PAGE_TOKEN, call, error_of, param, path, refused, structured_of};
use crate::ConnectorError;
use crate::leads::{LEAD_FIELDS, parse_time};

const LEADS_1: &str = r#"{"data":[
  {"id":"11","created_time":"2026-12-17T09:30:12+0000","form_id":"987654321098765","ad_id":"21","ad_name":"Winter test drive",
   "adset_id":"22","adset_name":"Berlin","campaign_id":"23","campaign_name":"Q4","is_organic":false,"platform":"fb",
   "field_data":[{"name":"full_name","values":["Joe Example"]},{"name":"email","values":["joe@example.com"]},{"name":"cars","values":["Model 3","Model Y"]}],
   "custom_disclaimer_responses":[{"checkbox_key":"newsletter","is_checked":"1"},{"checkbox_key":"terms","is_checked":""}]},
  {"id":"12","created_time":"2026-12-16T18:02:45+0000","form_id":"987654321098765","is_organic":"1","platform":"ig",
   "field_data":[{"name":"full_name","values":["Ana"]},{"name":"age","values":[42]}],
   "custom_disclaimer_responses":[{"checkbox_key":"newsletter","is_checked":1},{"checkbox_key":"terms"}]}
 ],"paging":{"cursors":{"before":"Z","after":"A"},"next":"https://graph.facebook.com/v27.0/987654321098765/leads?after=A"}}"#;

const LEADS_2: &str = r#"{"data":[
  {"id":"13","created_time":"2026-12-15T08:00:00+0000","form_id":"555","is_organic":0,"field_data":[{"name":"email","values":["x@example.com"]}]}
 ],"paging":{"cursors":{"before":"A","after":"B"},"next":"https://graph.facebook.com/v27.0/987654321098765/leads?after=B"}}"#;

const QUESTIONS: &str = r#"{"id":"987654321098765","questions":[
  {"key":"full_name","label":"Full name","type":"FULL_NAME","id":"1"},
  {"key":"email","label":"Email","type":"EMAIL","id":"2"},
  {"key":"cars","type":"CUSTOM","id":"3"},
  {"label":"No key","type":"CUSTOM","id":"4"}]}"#;

#[test]
fn get_leads_reads_a_form_with_the_page_token_follows_pages_and_labels_answers() {
    let mut transport = FakeTransport::answering([
        (200, PAGE_TOKEN),
        (200, LEADS_1),
        (200, LEADS_2),
        (200, QUESTIONS),
        (403, r#"{"error":{"message":"no access","code":200}}"#),
    ]);
    let input = json!({ "formId": FORM, "pageId": PAGE, "since": "2026-12-01", "until": 1_797_552_000, "limit": 3 });
    let answer = call("getLeads", &input, &mut transport).unwrap();

    assert_eq!(
        path(&transport, 0),
        format!("https://graph.facebook.com/v27.0/{PAGE}")
    );
    assert_eq!(
        param(&transport, 0, "fields").as_deref(),
        Some("access_token")
    );
    assert_eq!(param(&transport, 0, "access_token"), None);

    assert_eq!(transport.sent[1].method, Method::Get);
    assert_eq!(
        path(&transport, 1),
        format!("https://graph.facebook.com/v27.0/{FORM}/leads")
    );
    assert_eq!(param(&transport, 1, "fields").as_deref(), Some(LEAD_FIELDS));
    assert_eq!(param(&transport, 1, "limit").as_deref(), Some("3"));
    assert_eq!(param(&transport, 1, "after"), None);
    assert_eq!(
        param(&transport, 1, "access_token").as_deref(),
        Some("EAAPage")
    );
    let filtering: serde_json::Value =
        serde_json::from_str(&param(&transport, 1, "filtering").unwrap()).unwrap();
    assert_eq!(
        filtering,
        json!([
            { "field": "time_created", "operator": "GREATER_THAN_OR_EQUAL", "value": 1_796_083_200 },
            { "field": "time_created", "operator": "LESS_THAN", "value": 1_797_552_000 }
        ])
    );
    assert_eq!(param(&transport, 2, "limit").as_deref(), Some("1"));
    assert_eq!(param(&transport, 2, "after").as_deref(), Some("A"));
    assert_eq!(
        path(&transport, 3),
        format!("https://graph.facebook.com/v27.0/{FORM}")
    );
    assert_eq!(param(&transport, 3, "fields").as_deref(), Some("questions"));
    assert_eq!(
        param(&transport, 3, "access_token").as_deref(),
        Some("EAAPage")
    );
    assert_eq!(path(&transport, 4), "https://graph.facebook.com/v27.0/555");
    assert_eq!(transport.sent.len(), 5);

    assert_eq!(
        structured_of(&answer),
        json!({
            "formId": FORM,
            "count": 3,
            "leads": [
                {
                    "id": "11", "createdTime": "2026-12-17T09:30:12+0000", "formId": FORM,
                    "adId": "21", "adName": "Winter test drive", "adsetId": "22", "adsetName": "Berlin",
                    "campaignId": "23", "campaignName": "Q4", "isOrganic": false, "platform": "fb",
                    "answers": { "full_name": "Joe Example", "email": "joe@example.com", "cars": "Model 3, Model Y" },
                    "fields": [
                        { "key": "full_name", "label": "Full name", "values": ["Joe Example"] },
                        { "key": "email", "label": "Email", "values": ["joe@example.com"] },
                        { "key": "cars", "values": ["Model 3", "Model Y"] }
                    ],
                    "disclaimers": [ { "key": "newsletter", "checked": true }, { "key": "terms", "checked": false } ]
                },
                {
                    "id": "12", "createdTime": "2026-12-16T18:02:45+0000", "formId": FORM,
                    "isOrganic": true, "platform": "ig",
                    "answers": { "full_name": "Ana", "age": "42" },
                    "fields": [
                        { "key": "full_name", "label": "Full name", "values": ["Ana"] },
                        { "key": "age", "values": ["42"] }
                    ],
                    "disclaimers": [ { "key": "newsletter", "checked": true }, { "key": "terms", "checked": false } ]
                },
                {
                    "id": "13", "createdTime": "2026-12-15T08:00:00+0000", "formId": "555", "isOrganic": false,
                    "answers": { "email": "x@example.com" },
                    "fields": [ { "key": "email", "values": ["x@example.com"] } ],
                    "disclaimers": []
                }
            ],
            "next": "B"
        })
    );
}

#[test]
fn get_leads_reads_an_ad_with_the_stored_token_until_graph_has_no_more() {
    let last = r#"{"data":[{"id":"31","form_id":"bad id"},{"id":"32"}],"paging":{"cursors":{"before":"A","after":"B"}}}"#;
    let mut transport = FakeTransport::answering([(200, last)]);
    let input = json!({ "adId": "21", "after": "A", "labels": true });
    let answer = call("getLeads", &input, &mut transport).unwrap();
    assert_eq!(
        path(&transport, 0),
        "https://graph.facebook.com/v27.0/21/leads"
    );
    assert_eq!(param(&transport, 0, "access_token"), None);
    assert_eq!(param(&transport, 0, "filtering"), None);
    assert_eq!(param(&transport, 0, "limit").as_deref(), Some("100"));
    assert_eq!(param(&transport, 0, "after").as_deref(), Some("A"));
    assert_eq!(
        structured_of(&answer),
        json!({
            "adId": "21", "count": 2,
            "leads": [
                { "id": "31", "createdTime": "", "formId": "bad id", "answers": {}, "fields": [], "disclaimers": [] },
                { "id": "32", "createdTime": "", "answers": {}, "fields": [], "disclaimers": [] }
            ]
        })
    );
}

#[test]
fn get_leads_stops_on_an_empty_page_and_skips_labels_when_asked() {
    let empty = r#"{"data":[],"paging":{"cursors":{"after":"A"},"next":"x"}}"#;
    let mut transport = FakeTransport::answering([(200, empty)]);
    let input = json!({ "formId": FORM, "after": " ", "labels": false, "since": 5 });
    let answer = call("getLeads", &input, &mut transport).unwrap();
    assert_eq!(param(&transport, 0, "after"), None);
    assert_eq!(
        param(&transport, 0, "filtering").as_deref(),
        Some(r#"[{"field":"time_created","operator":"GREATER_THAN_OR_EQUAL","value":5}]"#)
    );
    assert_eq!(
        structured_of(&answer),
        json!({ "formId": FORM, "count": 0, "leads": [] })
    );

    let no_cursor = r#"{"data":[{"id":"1"}],"paging":{"next":"x"}}"#;
    let mut transport = FakeTransport::answering([(200, no_cursor)]);
    let input = json!({ "formId": FORM, "labels": false, "until": "2026-12-18" });
    let answer = call("getLeads", &input, &mut transport).unwrap();
    assert_eq!(structured_of(&answer)["count"], 1);
    assert!(structured_of(&answer).get("next").is_none());

    let no_paging = r#"{"data":[{"id":"1"}]}"#;
    let mut transport = FakeTransport::answering([(200, no_paging)]);
    let answer = call(
        "getLeads",
        &json!({ "formId": FORM, "labels": false }),
        &mut transport,
    );
    assert_eq!(structured_of(&answer.unwrap())["count"], 1);
}

#[test]
fn get_leads_refuses_input_graph_would_refuse() {
    let cases = [
        (json!({}), "formId or adId"),
        (json!({ "formId": FORM, "adId": "21" }), "formId or adId"),
        (json!({ "formId": "x" }), "formId"),
        (json!({ "adId": "x" }), "adId"),
        (json!({ "formId": FORM, "limit": 0 }), "limit"),
        (json!({ "formId": FORM, "limit": 5001 }), "limit"),
        (json!({ "formId": FORM, "since": "yesterday" }), "since"),
        (json!({ "formId": FORM, "until": -1 }), "until"),
        (
            json!({ "formId": FORM, "since": "2026-12-02", "until": "2026-12-01" }),
            "before until",
        ),
        (json!({ "formId": FORM, "pageId": "me" }), "pageId"),
    ];
    for (input, needle) in cases {
        let answer = call("getLeads", &input, &mut FakeTransport::default());
        assert!(refused(&answer, needle), "{input}: {answer:?}");
    }
}

#[test]
fn get_lead_reads_one_lead_and_its_labels() {
    let lead = r#"{"id":"11","created_time":"2026-12-17T09:30:12+0000","form_id":"987654321098765",
        "field_data":[{"name":"email","values":["joe@example.com"]}]}"#;
    let mut transport = FakeTransport::answering([
        (200, r#"{"id":"104729381234567"}"#),
        (200, lead),
        (200, QUESTIONS),
    ]);
    let input = json!({ "leadId": "11", "pageId": PAGE });
    let answer = call("getLead", &input, &mut transport).unwrap();
    assert_eq!(path(&transport, 1), "https://graph.facebook.com/v27.0/11");
    assert_eq!(param(&transport, 1, "fields").as_deref(), Some(LEAD_FIELDS));
    // A credential that is a Page token gets none back, and is used as it is.
    assert_eq!(param(&transport, 1, "access_token"), None);
    assert_eq!(param(&transport, 2, "access_token"), None);
    assert_eq!(
        structured_of(&answer),
        json!({
            "id": "11", "createdTime": "2026-12-17T09:30:12+0000", "formId": FORM,
            "answers": { "email": "joe@example.com" },
            "fields": [ { "key": "email", "label": "Email", "values": ["joe@example.com"] } ],
            "disclaimers": []
        })
    );
}

#[test]
fn get_lead_fails_when_the_labels_cannot_be_fetched_at_all() {
    let lead = r#"{"id":"11","form_id":"987654321098765"}"#;
    let mut transport = FakeTransport::new([
        Ok(response(200, lead)),
        Err(HttpError::Transport("offline".into())),
    ]);
    let answer = call("getLead", &json!({ "leadId": "11" }), &mut transport);
    assert!(
        matches!(&answer, Err(ConnectorError::Upstream(m)) if m.contains("offline")),
        "{answer:?}"
    );
}

#[test]
fn get_lead_passes_on_a_refusal() {
    let mut transport = FakeTransport::answering([(
        400,
        r#"{"error":{"message":"Unsupported get request","code":100,"error_subcode":33}}"#,
    )]);
    let answer = call("getLead", &json!({ "leadId": "11" }), &mut transport).unwrap();
    assert_eq!(
        error_of(&answer),
        "Facebook answered 400: Unsupported get request (code 100, subcode 33)"
    );
}

#[test]
fn times_parse_as_unix_seconds_or_iso_8601() {
    let good = [
        ("1796083200", 1_796_083_200),
        ("2026-12-01", 1_796_083_200),
        ("2024-02-29", 1_709_164_800),
        ("1969-12-31", -86_400),
        ("2000-03-01", 951_868_800),
        ("2026-12-01T09:30", 1_796_117_400),
        ("2026-12-01t09:30:15Z", 1_796_117_415),
        ("2026-12-01 09:30:15.250z", 1_796_117_415),
        ("2026-12-01T10:30:15+01:00", 1_796_117_415),
        ("2026-12-01T04:00:15-0530", 1_796_117_415),
    ];
    for (text, seconds) in good {
        assert_eq!(parse_time(text), Some(seconds), "{text}");
    }
    let bad = [
        "",
        "2026-12",
        "2026-13-01",
        "2026-00-01",
        "2026-02-29",
        "2026-04-31",
        "2026-12-32",
        "2026-12-1x",
        "2026-1x-01",
        "2026/12/01",
        "2026-12-01X09:30",
        "2026-12-01T9:30",
        "2026-12-01T09",
        "2026-12-01T09:3x",
        "2026-12-01T24:00",
        "2026-12-01T09:60",
        "2026-12-01T09:30:61",
        "2026-12-01T09:30:5",
        "2026-12-01T09:30:15:00",
        "2026-12-01T09:30:15.x",
        "2026-12-01T09:30+1",
        "2026-12-01T09:30+01:6",
        "2026-12-01T09:30+24:00",
        "2026-12-01T09:30+01:60",
        "99999999999999999999",
    ];
    for text in bad {
        assert_eq!(parse_time(text), None, "{text}");
    }
}
