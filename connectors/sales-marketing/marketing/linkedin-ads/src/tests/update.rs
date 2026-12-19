// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use mesher_connectors_kit::fake::{FakeTransport, response};
use mesher_sdk::http::HttpError;
use serde_json::json;

use super::*;

const CURRENT: &str =
    r#"{"id":701234567,"runSchedule":{"start":1798761600000,"end":1803859200000}}"#;

#[test]
fn a_campaigns_budget_and_bid_change_in_the_accounts_currency() {
    let mut transport = ok(&[ACCOUNT_INFO, ""]);
    let answer = answer_of(
        "updateCampaign",
        &json!({ "accountId": ACCOUNT, "campaignId": CAMPAIGN, "dailyBudget": 80, "bid": "6.50" }),
        &mut transport,
    );
    assert_eq!(
        answer,
        json!({ "id": CAMPAIGN, "accountId": ACCOUNT, "changed": ["dailyBudget", "unitCost"] })
    );
    assert_eq!(
        sent(&transport, 1),
        "Post adAccounts/512345678/adCampaigns/701234567"
    );
    assert_eq!(
        transport.header(1, "x-restli-method"),
        Some("PARTIAL_UPDATE")
    );
    assert_eq!(
        transport.body(1),
        json!({ "patch": { "$set": {
            "dailyBudget": { "amount": "80", "currencyCode": "USD" },
            "unitCost": { "amount": "6.50", "currencyCode": "USD" },
        } } })
    );
}

#[test]
fn removing_the_total_budget_and_end_keeps_the_start() {
    let mut transport = ok(&[CURRENT, ""]);
    let answer = answer_of(
        "updateCampaign",
        &json!({ "accountId": ACCOUNT, "campaignId": CAMPAIGN, "totalBudget": null, "end": null, "name": " New " }),
        &mut transport,
    );
    assert_eq!(
        answer["changed"],
        json!(["name", "runSchedule", "totalBudget"])
    );
    assert_eq!(
        sent(&transport, 0),
        "Get adAccounts/512345678/adCampaigns/701234567"
    );
    assert_eq!(
        transport.body(1),
        json!({ "patch": {
            "$set": { "name": "New", "runSchedule": { "start": 1_798_761_600_000_i64 } },
            "$delete": ["totalBudget"],
        } })
    );
}

#[test]
fn a_new_end_and_targeting_change_together() {
    let mut transport = ok(&[ACCOUNT_INFO, CURRENT, ""]);
    answer_of(
        "updateCampaign",
        &json!({
            "accountId": ACCOUNT,
            "campaignId": CAMPAIGN,
            "totalBudget": 900,
            "end": "2027-03-01",
            "targeting": { "include": [{ "locations": ["urn:li:geo:1"] }] },
            "locale": "fr_FR",
        }),
        &mut transport,
    );
    assert_eq!(
        transport.body(2),
        json!({ "patch": { "$set": {
            "targetingCriteria": { "include": { "and": [
                { "or": { "urn:li:adTargetingFacet:locations": ["urn:li:geo:1"] } },
                { "or": { "urn:li:adTargetingFacet:interfaceLocales": ["urn:li:locale:fr_FR"] } },
            ] } },
            "totalBudget": { "amount": "900", "currencyCode": "USD" },
            "runSchedule": { "start": 1_798_761_600_000_i64, "end": 1_803_859_200_000_i64 },
        } } })
    );
}

#[test]
fn a_new_end_must_follow_the_start_linkedin_has() {
    let body = json!({ "accountId": ACCOUNT, "campaignId": CAMPAIGN, "end": "2026-01-01" });
    let answer = call("updateCampaign", &body, &mut ok(&[CURRENT]));
    assert!(
        refused(&answer, "end must be after the campaign's start"),
        "{answer:?}"
    );
    let answer = tool_error_of("updateCampaign", &body, &[(200, "{}")]);
    assert_eq!(
        answer,
        "LinkedIn sent the campaign without a start date to keep: nothing changed"
    );
}

#[test]
fn campaign_changes_are_checked() {
    refuses(
        "updateCampaign",
        &json!({ "campaignId": "x", "name": "a" }),
        "campaignId",
    );
    refuses(
        "updateCampaign",
        &json!({ "campaignId": CAMPAIGN }),
        "nothing to change",
    );
    refuses(
        "updateCampaign",
        &json!({ "campaignId": CAMPAIGN, "name": " " }),
        "name must not be blank",
    );
    refuses(
        "updateCampaign",
        &json!({ "campaignId": CAMPAIGN, "bid": "x" }),
        "unitCost",
    );
    refuses(
        "updateCampaign",
        &json!({ "campaignId": CAMPAIGN, "end": "soon" }),
        "end",
    );
    refuses(
        "updateCampaign",
        &json!({ "campaignId": CAMPAIGN, "targeting": { "include": [] } }),
        "targeting.include needs at least one group",
    );
    refuses(
        "updateCampaign",
        &json!({ "campaignId": CAMPAIGN, "targeting": { "include": [{ "locations": ["urn:li:geo:1"] }] }, "locale": "x" }),
        "locale",
    );
}

#[test]
fn statuses_change_one_by_one_and_report_each() {
    let mut transport = FakeTransport::new([
        Ok(response(204, "")),
        Ok(response(
            400,
            r#"{"message":"Cannot pause a creative under review","status":400}"#,
        )),
        Ok(response(204, "")),
    ]);
    let answer = answer_of(
        "setStatus",
        &json!({
            "accountId": ACCOUNT,
            "status": "PAUSED",
            "campaignGroupIds": [GROUP],
            "creativeIds": ["urn:li:sponsoredCreative:801234567"],
            "campaignIds": [CAMPAIGN],
        }),
        &mut transport,
    );
    assert_eq!(
        answer,
        json!({
            "accountId": ACCOUNT,
            "status": "PAUSED",
            "changed": 2,
            "failed": 1,
            "results": [
                { "kind": "campaignGroup", "id": GROUP, "ok": true },
                { "kind": "campaign", "id": CAMPAIGN, "ok": false, "error": "LinkedIn answered 400: Cannot pause a creative under review" },
                { "kind": "creative", "id": CREATIVE, "ok": true },
            ],
        })
    );
    assert_eq!(
        sent(&transport, 0),
        "Post adAccounts/512345678/adCampaignGroups/615432109"
    );
    assert_eq!(
        sent(&transport, 1),
        "Post adAccounts/512345678/adCampaigns/701234567"
    );
    assert_eq!(
        sent(&transport, 2),
        "Post adAccounts/512345678/creatives/urn%3Ali%3AsponsoredCreative%3A801234567"
    );
    assert_eq!(
        transport.body(0),
        json!({ "patch": { "$set": { "status": "PAUSED" } } })
    );
    assert_eq!(
        transport.body(2),
        json!({ "patch": { "$set": { "intendedStatus": "PAUSED" } } })
    );
    assert_eq!(
        transport.header(2, "x-restli-method"),
        Some("PARTIAL_UPDATE")
    );
}

#[test]
fn status_changes_are_checked() {
    refuses(
        "setStatus",
        &json!({ "status": "STOPPED", "campaignIds": [CAMPAIGN] }),
        "status",
    );
    refuses(
        "setStatus",
        &json!({ "status": "PAUSED" }),
        "give 1 to 50 ids",
    );
    let many: Vec<String> = (1..=51).map(|n| n.to_string()).collect();
    refuses(
        "setStatus",
        &json!({ "status": "PAUSED", "campaignIds": many }),
        "give 1 to 50 ids",
    );
    refuses(
        "setStatus",
        &json!({ "status": "PAUSED", "creativeIds": ["x"] }),
        "creativeIds",
    );
}

#[test]
fn a_transport_error_while_changing_stops_the_tool() {
    let mut transport = FakeTransport::new([
        Ok(response(200, ONE_ROLE)),
        Err(HttpError::Transport("offline".into())),
    ]);
    let answer = call(
        "setStatus",
        &json!({ "status": "ACTIVE", "campaignIds": [CAMPAIGN] }),
        &mut transport,
    );
    assert!(
        matches!(&answer, Err(ConnectorError::Upstream(m)) if m.contains("offline")),
        "{answer:?}"
    );
}

#[test]
fn only_removing_the_total_budget_sends_just_a_delete() {
    let mut transport = ok(&[""]);
    let answer = answer_of(
        "updateCampaign",
        &json!({ "accountId": ACCOUNT, "campaignId": CAMPAIGN, "totalBudget": null }),
        &mut transport,
    );
    assert_eq!(answer["changed"], json!(["totalBudget"]));
    assert_eq!(
        transport.body(0),
        json!({ "patch": { "$delete": ["totalBudget"] } })
    );
}

#[test]
fn set_status_needs_the_account() {
    let answer = tool_error_of(
        "setStatus",
        &json!({ "status": "PAUSED", "campaignIds": [CAMPAIGN] }),
        &[(500, r#"{"message":"down"}"#)],
    );
    assert_eq!(answer, "LinkedIn answered 500: down");
}
