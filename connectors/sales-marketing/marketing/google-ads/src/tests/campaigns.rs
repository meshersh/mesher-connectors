// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use mesher_connectors_kit::fake::FakeTransport;
use serde_json::{Value, json};

use super::{BASE, call, error_of, invalid_of, page, structured_of};

fn found(budget: &Value) -> String {
    page(&json!([{
        "customer": { "currencyCode": "EUR" },
        "campaign": { "id": "111222333", "name": "Shoes - Search", "status": "ENABLED",
                      "campaignBudget": "customers/1234567890/campaignBudgets/777888999" },
        "campaignBudget": budget
    }]))
}

const NAME: &str = "customers/1234567890/campaigns/111222333";

#[test]
fn pauses_renames_and_rebudgets_in_one_mutate() {
    let row =
        found(&json!({ "amountMicros": "50000000", "period": "DAILY", "referenceCount": "1" }));
    let mutated = r#"{"mutateOperationResponses":[{"campaignBudgetResult":{"resourceName":"customers/1234567890/campaignBudgets/777888999"}},
        {"campaignResult":{"resourceName":"customers/1234567890/campaigns/111222333"}}]}"#;
    let mut transport = FakeTransport::answering([(200, row.as_str()), (200, mutated)]);
    let body = json!({ "campaignId": "111222333", "status": "PAUSED", "name": " Shoes - EU ", "dailyBudget": 75.5 });
    let answer = call("updateCampaign", &body, &mut transport).unwrap();

    let query = transport.body(0)["query"].as_str().unwrap().to_owned();
    assert!(
        query.ends_with("FROM campaign WHERE campaign.id = 111222333"),
        "{query}"
    );
    assert_eq!(
        transport.sent[1].url,
        format!("{BASE}/customers/1234567890/googleAds:mutate")
    );
    assert_eq!(
        transport.body(1),
        json!({ "mutateOperations": [
            { "campaignBudgetOperation": { "update": { "resourceName": "customers/1234567890/campaignBudgets/777888999", "amountMicros": 75_500_000 }, "updateMask": "amountMicros" } },
            { "campaignOperation": { "update": { "resourceName": NAME, "name": "Shoes - EU", "status": "PAUSED" }, "updateMask": "name,status" } }
        ] })
    );
    assert_eq!(
        structured_of(&answer),
        json!({
            "customerId": "1234567890", "campaignId": "111222333", "resourceName": NAME, "validateOnly": false,
            "currencyCode": "EUR", "budgetResourceName": "customers/1234567890/campaignBudgets/777888999",
            "before": { "name": "Shoes - Search", "status": "ENABLED", "dailyBudget": 50.0 },
            "after": { "name": "Shoes - EU", "status": "PAUSED", "dailyBudget": 75.5 }
        })
    );
}

#[test]
fn removes_with_a_remove_operation_and_validates_only_when_asked() {
    let row =
        page(&json!([{ "campaign": { "id": "111222333", "name": "Old", "status": "PAUSED" } }]));
    let mut transport = FakeTransport::answering([(200, row.as_str()), (200, "{}")]);
    let body = json!({ "campaignId": "111222333", "status": "REMOVED", "validateOnly": true });
    let answer = call("updateCampaign", &body, &mut transport).unwrap();

    assert_eq!(
        transport.body(1),
        json!({ "mutateOperations": [{ "campaignOperation": { "remove": NAME } }], "validateOnly": true })
    );
    assert_eq!(
        structured_of(&answer),
        json!({
            "customerId": "1234567890", "campaignId": "111222333", "resourceName": NAME, "validateOnly": true,
            "before": { "name": "Old", "status": "PAUSED" },
            "after": { "name": "Old", "status": "REMOVED" }
        })
    );
}

#[test]
fn a_budget_alone_changes_only_the_budget() {
    let row = found(&json!({ "amountMicros": "50000000", "referenceCount": "3" }));
    let mut transport = FakeTransport::answering([(200, row.as_str()), (200, "{}")]);
    let body = json!({ "campaignId": "111222333", "dailyBudget": 20, "changeSharedBudget": true });
    let answer = call("updateCampaign", &body, &mut transport).unwrap();
    assert_eq!(
        transport.body(1)["mutateOperations"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        structured_of(&answer)["after"],
        json!({ "name": "Shoes - Search", "status": "ENABLED", "dailyBudget": 20.0 })
    );
}

#[test]
fn refuses_budgets_it_cannot_change_safely() {
    let shared =
        found(&json!({ "amountMicros": "50000000", "period": "DAILY", "referenceCount": "2" }));
    let custom = found(&json!({ "period": "CUSTOM_PERIOD" }));
    let mut transport =
        FakeTransport::answering([(200, shared.as_str()), (200, custom.as_str()), (200, "{}")]);
    let body = json!({ "campaignId": "111222333", "dailyBudget": 20 });
    let answer = call("updateCampaign", &body, &mut transport).unwrap();
    assert_eq!(
        error_of(&answer),
        "campaign 111222333's budget is shared by 2 campaigns: pass changeSharedBudget: true to change it for all of them"
    );
    let answer = call("updateCampaign", &body, &mut transport).unwrap();
    assert_eq!(
        error_of(&answer),
        "campaign 111222333's budget is not daily (CUSTOM_PERIOD): change it in Google Ads"
    );
    let answer = call("updateCampaign", &body, &mut transport).unwrap();
    assert_eq!(
        error_of(&answer),
        "Google Ads has no campaign 111222333 in account 1234567890"
    );
    assert_eq!(transport.sent.len(), 3, "nothing was mutated");
}

#[test]
fn refuses_changes_that_say_nothing_or_too_much() {
    for (body, message) in [
        (
            json!({ "campaignId": "1" }),
            "nothing to change: give status, name or dailyBudget",
        ),
        (
            json!({ "campaignId": "1", "status": "REMOVED", "name": "x" }),
            "a campaign being removed takes no other change",
        ),
        (
            json!({ "campaignId": "1", "status": "REMOVED", "dailyBudget": 5 }),
            "a campaign being removed takes no other change",
        ),
        (
            json!({ "campaignId": "1", "name": "a\nb" }),
            "name must be one line of text",
        ),
        (
            json!({ "campaignId": "1", "name": " " }),
            "name must be one line of text",
        ),
        (
            json!({ "campaignId": "1", "dailyBudget": -5 }),
            "dailyBudget must be a positive amount in the account's currency, such as 25 or 0.75",
        ),
        (
            json!({ "campaignId": "c1", "status": "PAUSED" }),
            "campaignId \"c1\" is not an id: digits only",
        ),
    ] {
        assert_eq!(
            invalid_of(call("updateCampaign", &body, &mut FakeTransport::default())),
            message,
            "{body}"
        );
    }
}

#[test]
fn enabling_sends_only_the_status() {
    let row = page(&json!([{ "campaign": { "id": "1", "name": "N", "status": "PAUSED" } }]));
    let mut transport = FakeTransport::answering([(200, row.as_str()), (200, "{}")]);
    call(
        "updateCampaign",
        &json!({ "campaignId": "1", "status": "ENABLED" }),
        &mut transport,
    )
    .unwrap();
    assert_eq!(
        transport.body(1)["mutateOperations"][0],
        json!({ "campaignOperation": { "update": { "resourceName": "customers/1234567890/campaigns/1", "status": "ENABLED" }, "updateMask": "status" } })
    );
}
