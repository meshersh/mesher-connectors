// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use mesher_connectors_kit::fake::FakeTransport;
use serde_json::{Value, json};

use super::{call, invalid_of, structured_of};

#[test]
fn sends_the_operations_as_given_and_reports_each_result_and_error() {
    let operations = json!([
        { "adGroupOperation": { "update": { "resourceName": "customers/1234567890/adGroups/5", "status": "PAUSED" }, "updateMask": "status" } },
        { "adGroupOperation": { "update": { "resourceName": "customers/1234567890/adGroups/6", "cpcBidMicros": "-1" }, "updateMask": "cpcBidMicros" } },
        { "labelOperation": { "create": { "name": "x" } } },
        { "labelOperation": { "create": { "name": "y" } } }
    ]);
    let mutated = r#"{"mutateOperationResponses":[
        {"adGroupResult":{"resourceName":"customers/1234567890/adGroups/5","adGroup":{"status":"PAUSED"}}},
        {}, null, {"labelResult":{}}],
        "partialFailureError":{"code":3,"message":"Multiple errors.","details":[{"errors":[
          {"errorCode":{"rangeError":"TOO_LOW"},"message":"Too low.","location":{"fieldPathElements":[{"fieldName":"mutate_operations","index":1},{"fieldName":"ad_group_operation"},{"fieldName":"update"},{"fieldName":"cpc_bid_micros"}]}},
          {"message":"Odd.","location":{}}]}]}}"#;
    let mut transport = FakeTransport::answering([(200, mutated)]);
    let body = json!({ "operations": operations, "partialFailure": true, "responseContentType": "MUTABLE_RESOURCE" });
    let answer = call("mutate", &body, &mut transport).unwrap();

    assert_eq!(
        transport.body(0),
        json!({ "mutateOperations": operations, "partialFailure": true, "responseContentType": "MUTABLE_RESOURCE" })
    );
    assert_eq!(
        structured_of(&answer),
        json!({
            "customerId": "1234567890",
            "validateOnly": false,
            "results": [
                { "adGroupResult": { "resourceName": "customers/1234567890/adGroups/5", "adGroup": { "status": "PAUSED" } } },
                {}, null, { "labelResult": {} }
            ],
            "resourceNames": ["customers/1234567890/adGroups/5", null, null, null],
            "errors": [
                { "operationIndex": 1, "message": "Too low.", "errorCode": "rangeError.TOO_LOW",
                  "fieldPath": "mutate_operations[1].ad_group_operation.update.cpc_bid_micros" },
                { "message": "Odd.", "errorCode": "" }
            ]
        })
    );
}

#[test]
fn validate_only_returns_no_results() {
    let mut transport = FakeTransport::answering([(200, "{}")]);
    let body = json!({ "validateOnly": true, "responseContentType": "RESOURCE_NAME_ONLY",
        "operations": [{ "campaignOperation": { "remove": "customers/1234567890/campaigns/1" } }] });
    let answer = call("mutate", &body, &mut transport).unwrap();
    assert_eq!(
        transport.body(0)["responseContentType"],
        "RESOURCE_NAME_ONLY"
    );
    assert_eq!(
        structured_of(&answer),
        json!({ "customerId": "1234567890", "validateOnly": true, "results": [], "resourceNames": [], "errors": [] })
    );
}

#[test]
fn refuses_operations_that_are_not_mutate_operations() {
    let many: Vec<Value> = (0..5001)
        .map(|_| json!({ "campaignOperation": {} }))
        .collect();
    for (operations, message) in [
        (json!([]), "give 1 to 5000 operations".to_owned()),
        (json!(many), "give 1 to 5000 operations".to_owned()),
        (
            json!([{ "campaignOperation": {} }, "remove"]),
            "operations[1] must be an object".to_owned(),
        ),
        (
            json!([{ "create": {} }]),
            "operations[0] must be an object".to_owned(),
        ),
        (
            json!([{ "campaignOperation": {}, "adGroupOperation": {} }]),
            "operations[0] must be an object".to_owned(),
        ),
    ] {
        let message_given = invalid_of(call(
            "mutate",
            &json!({ "operations": operations }),
            &mut FakeTransport::default(),
        ));
        assert!(message_given.starts_with(&message), "{message_given}");
    }
}
