// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use super::*;

const PROPERTY: &str = "https://analyticsadmin.googleapis.com/v1beta/properties/1";

fn dimensions() -> String {
    json!({ "customDimensions": [
        { "name": "properties/1/customDimensions/31", "parameterName": "plan", "displayName": "Plan", "scope": "USER" },
        { "name": "properties/1/customDimensions/32", "parameterName": "plan", "displayName": "Plan event", "scope": "EVENT" },
        { "name": "properties/1/customDimensions/33", "parameterName": "author", "displayName": "Author", "scope": "EVENT" }
    ] })
    .to_string()
}

fn metrics() -> String {
    json!({ "customMetrics": [
        { "name": "properties/1/customMetrics/41", "parameterName": "points", "displayName": "Points", "scope": "EVENT", "measurementUnit": "STANDARD" }
    ] })
    .to_string()
}

#[test]
fn creating_definitions_needs_no_list() {
    let dimension = json!({ "name": "properties/1/customDimensions/34", "parameterName": "author", "displayName": "Author",
                            "scope": "EVENT", "description": "Blog post author" })
    .to_string();
    let metric = json!({ "name": "properties/1/customMetrics/42", "parameterName": "discount", "displayName": "Discount", "scope": "EVENT",
                         "measurementUnit": "CURRENCY", "restrictedMetricType": ["REVENUE_DATA"] })
    .to_string();
    let mut transport =
        FakeTransport::answering([(200, dimension.as_str()), (200, metric.as_str())]);
    let body = json!({ "property": "1",
        "dimensions": { "create": [{ "parameterName": "author", "displayName": "Author", "scope": "EVENT", "description": "Blog post author",
                                     "disallowAdsPersonalization": false }] },
        "metrics": { "create": [{ "parameterName": "discount", "displayName": "Discount", "measurementUnit": "CURRENCY", "restrictedMetricType": ["REVENUE_DATA"] }] } });
    let answer = structured_of(&call("manageCustomDefinitions", &body, &mut transport).unwrap());
    assert_eq!(
        transport.sent[0].url,
        format!("{PROPERTY}/customDimensions")
    );
    assert_eq!(
        transport.body(0),
        json!({ "parameterName": "author", "displayName": "Author", "description": "Blog post author", "scope": "EVENT", "disallowAdsPersonalization": false })
    );
    assert_eq!(transport.sent[1].url, format!("{PROPERTY}/customMetrics"));
    assert_eq!(
        transport.body(1),
        json!({ "parameterName": "discount", "displayName": "Discount", "measurementUnit": "CURRENCY", "restrictedMetricType": ["REVENUE_DATA"], "scope": "EVENT" })
    );
    assert_eq!(
        answer,
        json!({ "propertyId": "1", "failed": 0, "results": [
            { "action": "create", "kind": "custom dimension", "name": "author", "definition": { "parameterName": "author", "displayName": "Author",
              "scope": "EVENT", "description": "Blog post author", "apiName": "customEvent:author", "id": "34" } },
            { "action": "create", "kind": "custom metric", "name": "discount", "definition": { "parameterName": "discount", "displayName": "Discount",
              "scope": "EVENT", "measurementUnit": "CURRENCY", "restrictedMetricType": ["REVENUE_DATA"], "apiName": "customEvent:discount", "id": "42" } }
        ] })
    );
}

#[test]
fn updates_and_archives_find_the_definition_by_name() {
    let dimensions = dimensions();
    let metrics = metrics();
    let updated = json!({ "name": "properties/1/customDimensions/33", "parameterName": "author", "displayName": "Post author", "scope": "EVENT" }).to_string();
    let metric = json!({ "name": "properties/1/customMetrics/41", "parameterName": "points", "displayName": "Points", "scope": "EVENT", "measurementUnit": "SECONDS" }).to_string();
    let refused = refusal(400, "Cannot archive.");
    let mut transport = FakeTransport::answering([
        (200, dimensions.as_str()),
        (200, metrics.as_str()),
        (200, updated.as_str()),
        (200, metric.as_str()),
        (200, "{}"),
        (400, refused.as_str()),
    ]);
    let body = json!({ "property": "1",
        "dimensions": { "update": [{ "name": "author", "displayName": "Post author", "description": "Who wrote it", "disallowAdsPersonalization": true },
                                   { "name": "plan", "displayName": "Plan" }],
                        "archive": ["customUser:plan", "missing"] },
        "metrics": { "update": [{ "name": "customEvent:points", "measurementUnit": "SECONDS" }], "archive": ["points"] } });
    let answer = structured_of(&call("manageCustomDefinitions", &body, &mut transport).unwrap());
    assert_eq!(
        transport.sent[0].url,
        format!("{PROPERTY}/customDimensions?pageSize=200")
    );
    assert_eq!(
        transport.sent[1].url,
        format!("{PROPERTY}/customMetrics?pageSize=200")
    );
    assert_eq!(
        transport.sent[2].url,
        format!(
            "{PROPERTY}/customDimensions/33?updateMask=display_name%2Cdescription%2Cdisallow_ads_personalization"
        )
    );
    assert_eq!(transport.sent[2].method, Method::Patch);
    assert_eq!(
        transport.sent[3].url,
        format!("{PROPERTY}/customMetrics/41?updateMask=measurement_unit%2Crestricted_metric_type")
    );
    assert_eq!(transport.body(3), json!({ "measurementUnit": "SECONDS" }));
    assert_eq!(
        transport.sent[4].url,
        format!("{PROPERTY}/customDimensions/31:archive")
    );
    assert_eq!(transport.body(4), json!({}));
    assert_eq!(
        transport.sent[5].url,
        format!("{PROPERTY}/customMetrics/41:archive")
    );
    assert_eq!(answer["failed"], 3);
    assert_eq!(
        answer["results"][0]["definition"]["displayName"],
        "Post author"
    );
    assert_eq!(
        answer["results"][1]["error"],
        "plan names customUser:plan, customEvent:plan: give one of them"
    );
    assert_eq!(
        answer["results"][2]["definition"]["measurementUnit"],
        "SECONDS"
    );
    assert_eq!(
        answer["results"][3],
        json!({ "action": "archive", "kind": "custom dimension", "name": "customUser:plan" })
    );
    assert_eq!(answer["results"][4]["error"], "no custom dimension missing");
    assert_eq!(
        answer["results"][5]["error"],
        "Google Analytics answered 400: Cannot archive."
    );
}

#[test]
fn only_the_lists_a_change_needs_are_read() {
    let metrics = metrics();
    let mut transport = FakeTransport::answering([(200, metrics.as_str()), (200, "{}")]);
    let body = json!({ "property": "1", "metrics": { "archive": ["points"] } });
    call("manageCustomDefinitions", &body, &mut transport).unwrap();
    assert_eq!(
        transport.sent[0].url,
        format!("{PROPERTY}/customMetrics?pageSize=200")
    );
    assert_eq!(transport.sent.len(), 2);
}

#[test]
fn definitions_the_api_would_refuse_are_refused_first() {
    let dimension = |parameter: &str, display: &str, scope: &str| json!({ "property": "1", "dimensions": { "create": [{ "parameterName": parameter, "displayName": display, "scope": scope }] } });
    let metric = |unit: &str, restricted: Value| json!({ "property": "1", "metrics": { "create": [{ "parameterName": "m", "displayName": "M", "measurementUnit": unit, "restrictedMetricType": restricted }] } });
    let restricted = "restrictedMetricType: give COST_DATA and/or REVENUE_DATA for a CURRENCY metric, and none for any other unit";
    for (body, message) in [
        (json!({ "property": "1" }), "nothing to change: give dimensions or metrics to create, update or archive".to_owned()),
        (dimension("1plan", "Plan", "EVENT"), "parameterName \"1plan\": a letter, then letters, digits or _, at most 40 characters".to_owned()),
        (dimension("plan-x", "Plan", "ITEM"), "parameterName \"plan-x\": a letter, then letters, digits or _, at most 40 characters".to_owned()),
        (dimension(&"p".repeat(25), "Plan", "USER"), format!("parameterName \"{}\": a letter, then letters, digits or _, at most 24 characters", "p".repeat(25))),
        (dimension("plan", "Plan!", "EVENT"), "displayName \"Plan!\": a letter, then letters, digits, spaces or _, at most 82 characters".to_owned()),
        (dimension("plan", " Plan", "EVENT"), "displayName \" Plan\": a letter, then letters, digits, spaces or _, at most 82 characters".to_owned()),
        (dimension("plan", &"P".repeat(83), "EVENT"), format!("displayName \"{}\": a letter, then letters, digits, spaces or _, at most 82 characters", "P".repeat(83))),
        (json!({ "property": "1", "dimensions": { "update": [{ "name": "plan", "description": "d".repeat(151) }] } }), "description: at most 150 characters".to_owned()),
        (json!({ "property": "1", "dimensions": { "update": [{ "name": "plan" }] } }), "plan: an update needs a field to change".to_owned()),
        (metric("CURRENCY", json!([])), restricted.to_owned()),
        (metric("STANDARD", json!(["COST_DATA"])), restricted.to_owned()),
        (json!({ "property": "1", "metrics": { "update": [{ "name": "m", "measurementUnit": "CURRENCY" }] } }), restricted.to_owned()),
    ] {
        assert_eq!(invalid_of(call("manageCustomDefinitions", &body, &mut FakeTransport::default())), message, "{body}");
    }
    for (body, message) in [
        (
            json!({ "property": "1", "metrics": { "create": [{ "parameterName": "_m", "displayName": "M", "measurementUnit": "FEET" }] } }),
            "parameterName \"_m\": a letter, then letters, digits or _, at most 40 characters",
        ),
        (
            json!({ "property": "1", "metrics": { "create": [{ "parameterName": "m", "displayName": "", "measurementUnit": "FEET" }] } }),
            "displayName \"\": a letter, then letters, digits, spaces or _, at most 82 characters",
        ),
        (
            json!({ "property": "1", "metrics": { "update": [{ "name": "m", "description": "d".repeat(151) }] } }),
            "description: at most 150 characters",
        ),
    ] {
        assert_eq!(
            invalid_of(call(
                "manageCustomDefinitions",
                &body,
                &mut FakeTransport::default()
            )),
            message,
            "{body}"
        );
    }
    let body = metric("FEET", json!([]));
    let created =
        json!({ "name": "properties/1/customMetrics/9", "parameterName": "m" }).to_string();
    let mut transport = FakeTransport::answering([(200, created.as_str())]);
    call("manageCustomDefinitions", &body, &mut transport).unwrap();
    assert_eq!(transport.body(0)["measurementUnit"], "FEET");
    assert!(transport.body(0).get("restrictedMetricType").is_none());
}
