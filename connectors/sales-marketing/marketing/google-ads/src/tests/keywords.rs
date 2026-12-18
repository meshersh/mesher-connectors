// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use mesher_connectors_kit::fake::FakeTransport;
use serde_json::json;

use super::{call, invalid_of, structured_of};

#[test]
fn adds_updates_removes_and_excludes_in_one_mutate() {
    let mutated = r#"{"mutateOperationResponses":[
        {"adGroupCriterionResult":{"resourceName":"customers/1234567890/adGroupCriteria/555~901"}},
        {},
        {"adGroupCriterionResult":{"resourceName":"customers/1234567890/adGroupCriteria/555~77"}},
        {"adGroupCriterionResult":{"resourceName":"customers/1234567890/adGroupCriteria/666~78"}},
        {"campaignCriterionResult":{"resourceName":"customers/1234567890/campaignCriteria/111~902"}},
        {"adGroupCriterionResult":{"resourceName":"customers/1234567890/adGroupCriteria/555~903"}}],
        "partialFailureError":{"code":3,"message":"Multiple errors in 'details'.","details":[{"errors":[
          {"errorCode":{"criterionError":"KEYWORD_HAS_INVALID_CHARS"},"message":"Keyword has invalid characters.",
           "location":{"fieldPathElements":[{"fieldName":"mutate_operations","index":1},{"fieldName":"ad_group_criterion_operation"}]}}]}]}}"#;
    let mut transport = FakeTransport::answering([(200, mutated)]);
    let body = json!({
        "adGroupId": "555",
        "campaignId": "111",
        "add": [
            { "text": "running shoes", "matchType": "PHRASE", "cpcBid": 0.8 },
            { "text": "shoes!!", "matchType": "BROAD", "adGroupId": "666", "status": "PAUSED" }
        ],
        "update": [{ "criterionId": "77", "status": "PAUSED", "cpcBid": 1.25 }],
        "remove": [{ "criterionId": "78", "adGroupId": "666" }],
        "addNegatives": [
            { "text": "free", "matchType": "BROAD" },
            { "text": "jobs", "matchType": "EXACT", "adGroupId": "555" }
        ],
        "partialFailure": true
    });
    let answer = call("manageKeywords", &body, &mut transport).unwrap();

    assert_eq!(
        transport.body(0),
        json!({ "mutateOperations": [
            { "adGroupCriterionOperation": { "create": { "adGroup": "customers/1234567890/adGroups/555", "status": "ENABLED",
                "keyword": { "text": "running shoes", "matchType": "PHRASE" }, "cpcBidMicros": 800_000 } } },
            { "adGroupCriterionOperation": { "create": { "adGroup": "customers/1234567890/adGroups/666", "status": "PAUSED",
                "keyword": { "text": "shoes!!", "matchType": "BROAD" } } } },
            { "adGroupCriterionOperation": { "update": { "resourceName": "customers/1234567890/adGroupCriteria/555~77",
                "status": "PAUSED", "cpcBidMicros": 1_250_000 }, "updateMask": "status,cpcBidMicros" } },
            { "adGroupCriterionOperation": { "remove": "customers/1234567890/adGroupCriteria/666~78" } },
            { "campaignCriterionOperation": { "create": { "campaign": "customers/1234567890/campaigns/111", "negative": true,
                "keyword": { "text": "free", "matchType": "BROAD" } } } },
            { "adGroupCriterionOperation": { "create": { "adGroup": "customers/1234567890/adGroups/555", "negative": true,
                "keyword": { "text": "jobs", "matchType": "EXACT" } } } }
        ], "partialFailure": true })
    );
    assert_eq!(
        structured_of(&answer),
        json!({ "customerId": "1234567890", "validateOnly": false, "succeeded": 5, "failed": 1, "results": [
            { "action": "add", "text": "running shoes", "matchType": "PHRASE", "adGroupId": "555", "criterionId": "901",
              "resourceName": "customers/1234567890/adGroupCriteria/555~901" },
            { "action": "add", "text": "shoes!!", "matchType": "BROAD", "adGroupId": "666",
              "error": "Keyword has invalid characters. (criterionError.KEYWORD_HAS_INVALID_CHARS at mutate_operations[1].ad_group_criterion_operation)" },
            { "action": "update", "adGroupId": "555", "criterionId": "77", "resourceName": "customers/1234567890/adGroupCriteria/555~77" },
            { "action": "remove", "adGroupId": "666", "criterionId": "78", "resourceName": "customers/1234567890/adGroupCriteria/666~78" },
            { "action": "addNegative", "text": "free", "matchType": "BROAD", "campaignId": "111", "criterionId": "902",
              "resourceName": "customers/1234567890/campaignCriteria/111~902" },
            { "action": "addNegative", "text": "jobs", "matchType": "EXACT", "adGroupId": "555", "criterionId": "903",
              "resourceName": "customers/1234567890/adGroupCriteria/555~903" }
        ] })
    );
}

#[test]
fn validate_only_returns_no_resource_names() {
    let mut transport = FakeTransport::answering([(200, "{}")]);
    let body = json!({ "update": [{ "criterionId": "77", "adGroupId": "555", "cpcBid": 2 }], "validateOnly": true });
    let answer = call("manageKeywords", &body, &mut transport).unwrap();
    assert_eq!(
        transport.body(0)["mutateOperations"][0]["adGroupCriterionOperation"]["updateMask"],
        "cpcBidMicros"
    );
    assert_eq!(transport.body(0)["validateOnly"], true);
    assert_eq!(
        structured_of(&answer),
        json!({ "customerId": "1234567890", "validateOnly": true, "succeeded": 1, "failed": 0,
            "results": [{ "action": "update", "adGroupId": "555", "criterionId": "77" }] })
    );
}

#[test]
fn refuses_changes_it_cannot_place() {
    let many: Vec<_> = (0..5001)
        .map(|n| json!({ "criterionId": n.to_string(), "adGroupId": "1" }))
        .collect();
    for (body, message) in [
        (
            json!({}),
            "nothing to do: give add, update, remove or addNegatives",
        ),
        (json!({ "remove": many }), "at most 5000 changes per call"),
        (
            json!({ "add": [{ "text": "a", "matchType": "EXACT" }] }),
            "a keyword change names no ad group: give adGroupId",
        ),
        (
            json!({ "adGroupId": "1", "add": [{ "text": "a", "matchType": "EXACT", "cpcBid": 0 }] }),
            "cpcBid must be a positive amount in the account's currency, such as 25 or 0.75",
        ),
        (
            json!({ "adGroupId": "1", "add": [{ "text": " ", "matchType": "EXACT" }] }),
            "keyword \"\": give 1 to 80 characters and at most 10 words",
        ),
        (
            json!({ "adGroupId": "x", "remove": [{ "criterionId": "1" }] }),
            "adGroupId \"x\" is not an id: digits only",
        ),
        (
            json!({ "adGroupId": "1", "remove": [{ "criterionId": "a~b" }] }),
            "criterionId \"a~b\" is not an id: digits only",
        ),
        (
            json!({ "adGroupId": "1", "update": [{ "criterionId": "2" }] }),
            "update of keyword 2 changes nothing: give status or cpcBid",
        ),
        (
            json!({ "adGroupId": "1", "update": [{ "criterionId": "z", "status": "PAUSED" }] }),
            "criterionId \"z\" is not an id: digits only",
        ),
        (
            json!({ "adGroupId": "1", "update": [{ "criterionId": "2", "cpcBid": -1 }] }),
            "cpcBid must be a positive amount in the account's currency, such as 25 or 0.75",
        ),
        (
            json!({ "update": [{ "criterionId": "2", "status": "PAUSED" }] }),
            "a keyword change names no ad group: give adGroupId",
        ),
        (
            json!({ "remove": [{ "criterionId": "2" }] }),
            "a keyword change names no ad group: give adGroupId",
        ),
        (
            json!({ "adGroupId": "1", "addNegatives": [{ "text": "free", "matchType": "BROAD" }] }),
            "a negative keyword names no campaign: give campaignId (or adGroupId)",
        ),
        (
            json!({ "addNegatives": [{ "text": "free", "matchType": "BROAD", "campaignId": "c" }] }),
            "campaignId \"c\" is not an id: digits only",
        ),
        (
            json!({ "addNegatives": [{ "text": "free", "matchType": "BROAD", "adGroupId": "g" }] }),
            "adGroupId \"g\" is not an id: digits only",
        ),
        (
            json!({ "addNegatives": [{ "text": "", "matchType": "BROAD", "adGroupId": "1" }] }),
            "keyword \"\": give 1 to 80 characters and at most 10 words",
        ),
    ] {
        assert_eq!(
            invalid_of(call("manageKeywords", &body, &mut FakeTransport::default())),
            message,
        );
    }
}
