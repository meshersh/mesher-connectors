// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use super::*;

fn metadata() -> String {
    json!({
        "name": "properties/1/metadata",
        "dimensions": [
            { "apiName": "country", "uiName": "Country", "category": "Geography", "description": "The country of the user." },
            { "apiName": "customUser:plan", "uiName": "Plan", "category": "Custom", "description": "Plan", "customDefinition": true }
        ],
        "metrics": [
            { "apiName": "totalRevenue", "uiName": "Total revenue", "category": "Revenue", "type": "TYPE_CURRENCY", "description": "Sum of revenue." },
            { "apiName": "averagePurchaseRevenue", "uiName": "Average purchase revenue", "category": "Ecommerce", "type": "TYPE_CURRENCY",
              "expression": "purchaseRevenue/totalPurchasers", "deprecatedApiNames": ["averageRevenue"], "blockedReasons": ["NO_REVENUE_METRICS"] }
        ]
    })
    .to_string()
}

#[test]
fn without_a_property_list_fields_gives_the_fields_every_property_has() {
    let answer = metadata();
    let mut transport = FakeTransport::answering([(200, answer.as_str())]);
    let listed = structured_of(&call("listFields", &json!({}), &mut transport).unwrap());
    assert_eq!(transport.sent.len(), 1);
    assert_eq!(
        transport.sent[0].url,
        format!("{DATA}/properties/0/metadata")
    );
    assert_eq!(listed["propertyId"], "0");
    assert_eq!(
        listed["dimensions"][0],
        json!({ "apiName": "country", "uiName": "Country", "category": "Geography" })
    );
    assert_eq!(
        listed["metrics"][1],
        json!({ "apiName": "averagePurchaseRevenue", "uiName": "Average purchase revenue", "category": "Ecommerce",
                "type": "TYPE_CURRENCY", "expression": "purchaseRevenue/totalPurchasers",
                "deprecatedApiNames": ["averageRevenue"], "blockedReasons": ["NO_REVENUE_METRICS"] })
    );
}

#[test]
fn list_fields_searches_by_kind_custom_and_text() {
    let answer = metadata();
    let settings = FakeSettings::new([("property", "123")]);
    for (body, dimensions, metrics) in [
        (
            json!({ "search": "REVENUE", "kind": "metrics" }),
            vec![],
            vec!["totalRevenue", "averagePurchaseRevenue"],
        ),
        (json!({ "search": "geo" }), vec!["country"], vec![]),
        (
            json!({ "kind": "dimensions" }),
            vec!["country", "customUser:plan"],
            vec![],
        ),
        (
            json!({ "customOnly": true }),
            vec!["customUser:plan"],
            vec![],
        ),
    ] {
        let mut transport = FakeTransport::answering([(200, answer.as_str())]);
        let listed =
            structured_of(&call_with("listFields", &body, &mut transport, &settings).unwrap());
        assert_eq!(
            transport.sent[0].url,
            format!("{DATA}/properties/123/metadata")
        );
        let names = |key: &str| -> Vec<String> {
            listed[key]
                .as_array()
                .unwrap()
                .iter()
                .map(|f| f["apiName"].as_str().unwrap().to_owned())
                .collect()
        };
        assert_eq!(names("dimensions"), dimensions, "{body}");
        assert_eq!(names("metrics"), metrics, "{body}");
    }
    let mut transport = FakeTransport::answering([(200, answer.as_str())]);
    let body = json!({ "property": "123", "descriptions": true, "kind": "dimensions" });
    let listed = structured_of(&call("listFields", &body, &mut transport).unwrap());
    assert_eq!(
        listed["dimensions"][0]["description"],
        "The country of the user."
    );
}

#[test]
fn given_a_reports_fields_list_fields_checks_compatibility() {
    let answer = json!({
        "dimensionCompatibilities": [
            { "dimensionMetadata": { "apiName": "pagePath", "uiName": "Page path", "category": "Page / screen" }, "compatibility": "COMPATIBLE" },
            { "dimensionMetadata": { "apiName": "itemName", "uiName": "Item name", "category": "Ecommerce" }, "compatibility": "INCOMPATIBLE" }
        ],
        "metricCompatibilities": [
            { "metricMetadata": { "apiName": "sessions", "uiName": "Sessions", "category": "Session", "type": "TYPE_INTEGER" }, "compatibility": "COMPATIBLE" }
        ]
    })
    .to_string();
    let mut transport = FakeTransport::answering([(200, answer.as_str()), (200, answer.as_str())]);
    let body = json!({ "property": "123", "dimensions": ["pagePath"], "metrics": ["sessions"] });
    let listed = structured_of(&call("listFields", &body, &mut transport).unwrap());
    assert_eq!(
        transport.sent[0].url,
        format!("{DATA}/properties/123:checkCompatibility")
    );
    assert_eq!(
        transport.body(0),
        json!({ "dimensions": [{ "name": "pagePath" }], "metrics": [{ "name": "sessions" }] })
    );
    assert_eq!(
        listed["dimensions"][1],
        json!({ "apiName": "itemName", "uiName": "Item name", "category": "Ecommerce", "compatible": false })
    );
    assert_eq!(listed["metrics"][0]["compatible"], true);
    let body = json!({ "property": "123", "metrics": ["sessions"], "compatibleOnly": true });
    call("listFields", &body, &mut transport).unwrap();
    assert_eq!(
        transport.body(1),
        json!({ "dimensions": [], "metrics": [{ "name": "sessions" }], "compatibilityFilter": "COMPATIBLE" })
    );
}
