// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use mesher_connectors_kit::fake::FakeTransport;
use serde_json::{Value, json};

use super::{call, invalid_of, structured_of};

pub(crate) fn campaign() -> Value {
    json!({
        "name": "Trail shoes - Search",
        "dailyBudget": 40,
        "containsEuPoliticalAdvertising": false,
        "locations": ["2840"],
        "languages": ["languageConstants/1000"],
        "startDate": "2027-01-01",
        "endDate": "2027-03-31",
        "keywords": [{ "text": "trail running shoes", "matchType": "PHRASE" }, { "text": "trail shoes", "matchType": "EXACT" }],
        "ad": {
            "finalUrl": "https://www.example.com/shoes/trail",
            "headlines": ["Trail Running Shoes", "Grip On Any Terrain", "Free Returns"],
            "descriptions": ["Lightweight trail shoes built for mud, rock and miles.", "Order today."],
            "path1": "shoes", "path2": "trail"
        }
    })
}

#[test]
fn creates_a_paused_campaign_with_everything_in_one_atomic_mutate() {
    let created = r#"{"mutateOperationResponses":[
        {"campaignBudgetResult":{"resourceName":"customers/1234567890/campaignBudgets/888"}},
        {"campaignResult":{"resourceName":"customers/1234567890/campaigns/222"}},
        {"campaignCriterionResult":{"resourceName":"customers/1234567890/campaignCriteria/222~2840"}},
        {"campaignCriterionResult":{"resourceName":"customers/1234567890/campaignCriteria/222~1000"}},
        {"adGroupResult":{"resourceName":"customers/1234567890/adGroups/666"}},
        {"adGroupCriterionResult":{"resourceName":"customers/1234567890/adGroupCriteria/666~1"}},
        {"adGroupCriterionResult":{"resourceName":"customers/1234567890/adGroupCriteria/666~2"}},
        {"adGroupAdResult":{"resourceName":"customers/1234567890/adGroupAds/666~777"}}]}"#;
    let mut transport = FakeTransport::answering([(200, created)]);
    let answer = call("createSearchCampaign", &campaign(), &mut transport).unwrap();

    let c = "customers/1234567890";
    assert_eq!(
        transport.body(0),
        json!({ "mutateOperations": [
            { "campaignBudgetOperation": { "create": { "resourceName": format!("{c}/campaignBudgets/-1"), "name": "Trail shoes - Search budget",
                "amountMicros": 40_000_000, "deliveryMethod": "STANDARD", "explicitlyShared": false } } },
            { "campaignOperation": { "create": { "resourceName": format!("{c}/campaigns/-2"), "name": "Trail shoes - Search", "status": "PAUSED",
                "advertisingChannelType": "SEARCH", "campaignBudget": format!("{c}/campaignBudgets/-1"),
                "networkSettings": { "targetGoogleSearch": true, "targetSearchNetwork": false, "targetContentNetwork": false, "targetPartnerSearchNetwork": false },
                "containsEuPoliticalAdvertising": "DOES_NOT_CONTAIN_EU_POLITICAL_ADVERTISING",
                "targetSpend": {}, "startDateTime": "2027-01-01 00:00:00", "endDateTime": "2027-03-31 23:59:59" } } },
            { "campaignCriterionOperation": { "create": { "campaign": format!("{c}/campaigns/-2"), "location": { "geoTargetConstant": "geoTargetConstants/2840" } } } },
            { "campaignCriterionOperation": { "create": { "campaign": format!("{c}/campaigns/-2"), "language": { "languageConstant": "languageConstants/1000" } } } },
            { "adGroupOperation": { "create": { "resourceName": format!("{c}/adGroups/-3"), "name": "Trail shoes - Search ad group",
                "campaign": format!("{c}/campaigns/-2"), "status": "ENABLED", "type": "SEARCH_STANDARD" } } },
            { "adGroupCriterionOperation": { "create": { "adGroup": format!("{c}/adGroups/-3"), "status": "ENABLED",
                "keyword": { "text": "trail running shoes", "matchType": "PHRASE" } } } },
            { "adGroupCriterionOperation": { "create": { "adGroup": format!("{c}/adGroups/-3"), "status": "ENABLED",
                "keyword": { "text": "trail shoes", "matchType": "EXACT" } } } },
            { "adGroupAdOperation": { "create": { "adGroup": format!("{c}/adGroups/-3"), "status": "ENABLED", "ad": {
                "finalUrls": ["https://www.example.com/shoes/trail"],
                "responsiveSearchAd": {
                    "headlines": [{ "text": "Trail Running Shoes" }, { "text": "Grip On Any Terrain" }, { "text": "Free Returns" }],
                    "descriptions": [{ "text": "Lightweight trail shoes built for mud, rock and miles." }, { "text": "Order today." }],
                    "path1": "shoes", "path2": "trail" } } } } }
        ] })
    );
    assert_eq!(
        structured_of(&answer),
        json!({
            "customerId": "1234567890", "validateOnly": false, "status": "PAUSED",
            "campaignId": "222", "campaignResourceName": format!("{c}/campaigns/222"),
            "budgetResourceName": format!("{c}/campaignBudgets/888"),
            "adGroupId": "666", "adGroupResourceName": format!("{c}/adGroups/666"),
            "keywordResourceNames": [format!("{c}/adGroupCriteria/666~1"), format!("{c}/adGroupCriteria/666~2")],
            "adResourceName": format!("{c}/adGroupAds/666~777"),
            "operations": 8
        })
    );
}

#[test]
fn each_bidding_strategy_sets_its_scheme() {
    for (bidding, extra, scheme, group_bid) in [
        (
            "MANUAL_CPC",
            json!({ "maxCpc": 0.5 }),
            json!({ "manualCpc": {} }),
            Some(500_000),
        ),
        (
            "MAXIMIZE_CLICKS",
            json!({ "maxCpc": 2 }),
            json!({ "targetSpend": { "cpcBidCeilingMicros": 2_000_000 } }),
            None,
        ),
        (
            "MAXIMIZE_CONVERSIONS",
            json!({ "targetCpa": 12 }),
            json!({ "maximizeConversions": { "targetCpaMicros": 12_000_000 } }),
            None,
        ),
        (
            "MAXIMIZE_CONVERSIONS",
            json!({}),
            json!({ "maximizeConversions": {} }),
            None,
        ),
    ] {
        let mut body = campaign();
        body["bidding"] = json!(bidding);
        body["validateOnly"] = json!(true);
        body["searchPartners"] = json!(true);
        body["containsEuPoliticalAdvertising"] = json!(true);
        body["adGroupName"] = json!("Group A");
        body.as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        let mut transport = FakeTransport::answering([(200, "{}")]);
        let answer = call("createSearchCampaign", &body, &mut transport).unwrap();
        let sent = transport.body(0);
        assert_eq!(sent["validateOnly"], true);
        let created = &sent["mutateOperations"][1]["campaignOperation"]["create"];
        let (key, value) = scheme.as_object().unwrap().iter().next().unwrap();
        assert_eq!(&created[key], value, "{bidding}");
        assert_eq!(
            created["containsEuPoliticalAdvertising"],
            "CONTAINS_EU_POLITICAL_ADVERTISING"
        );
        assert_eq!(created["networkSettings"]["targetSearchNetwork"], true);
        let group = &sent["mutateOperations"][4]["adGroupOperation"]["create"];
        assert_eq!(group["name"], "Group A");
        assert_eq!(group.get("cpcBidMicros").and_then(Value::as_i64), group_bid);
        assert_eq!(
            structured_of(&answer),
            json!({ "customerId": "1234567890", "validateOnly": true, "status": "PAUSED", "keywordResourceNames": [], "operations": 8 })
        );
    }
}

#[test]
fn refuses_a_campaign_the_api_would_refuse() {
    let cases: Vec<(Value, &str)> = vec![
        (
            json!({ "name": "" }),
            "name \"\": give one line of 1 to 255 characters",
        ),
        (
            json!({ "dailyBudget": 0 }),
            "dailyBudget must be a positive amount in the account's currency, such as 25 or 0.75",
        ),
        (
            json!({ "maxCpc": -1 }),
            "maxCpc must be a positive amount in the account's currency, such as 25 or 0.75",
        ),
        (
            json!({ "targetCpa": -1, "bidding": "MAXIMIZE_CONVERSIONS" }),
            "targetCpa must be a positive amount in the account's currency, such as 25 or 0.75",
        ),
        (
            json!({ "targetCpa": 5 }),
            "targetCpa goes with bidding MAXIMIZE_CONVERSIONS",
        ),
        (
            json!({ "bidding": "MAXIMIZE_CONVERSIONS", "maxCpc": 1 }),
            "maxCpc goes with MAXIMIZE_CLICKS (a cap) or MANUAL_CPC (the bid)",
        ),
        (
            json!({ "bidding": "MANUAL_CPC" }),
            "bidding MANUAL_CPC needs maxCpc, the ad group's bid",
        ),
        (
            json!({ "startDate": "2027-04-01" }),
            "startDate is after endDate",
        ),
        (
            json!({ "startDate": "soon" }),
            "startDate \"soon\" is not a date: use YYYY-MM-DD",
        ),
        (
            json!({ "endDate": "later" }),
            "endDate \"later\" is not a date: use YYYY-MM-DD",
        ),
        (json!({ "keywords": [] }), "give at least one keyword"),
        (
            json!({ "keywords": [{ "text": "", "matchType": "EXACT" }] }),
            "keyword \"\": give 1 to 80 characters and at most 10 words",
        ),
        (
            json!({ "adGroupName": "a\nb" }),
            "adGroupName \"a\\nb\": give one line of 1 to 255 characters",
        ),
        (
            json!({ "locations": ["USA"] }),
            "locations \"USA\" is not an id: digits only",
        ),
        (
            json!({ "languages": ["en"] }),
            "languages \"en\" is not an id: digits only",
        ),
    ];
    for (change, message) in cases {
        let mut body = campaign();
        body.as_object_mut()
            .unwrap()
            .extend(change.as_object().unwrap().clone());
        assert_eq!(
            invalid_of(call(
                "createSearchCampaign",
                &body,
                &mut FakeTransport::default()
            )),
            message,
            "{change}"
        );
    }
}

#[test]
fn refuses_an_ad_the_api_would_refuse() {
    let cases: Vec<(Value, &str)> = vec![
        (json!({ "headlines": ["a", "b"] }), "give 3 to 15 headlines"),
        (
            json!({ "headlines": ["a", "b", "This headline is far longer than thirty"] }),
            "headlines \"This headline is far longer than thirty\": give one line of 1 to 30 characters",
        ),
        (
            json!({ "descriptions": ["one"] }),
            "give 2 to 4 descriptions",
        ),
        (
            json!({ "finalUrl": "www.example.com" }),
            "ad.finalUrl must be an http(s) URL",
        ),
        (
            json!({ "path1": "a-path-that-is-too-long" }),
            "path1 \"a-path-that-is-too-long\": give one line of 1 to 15 characters",
        ),
        (json!({ "path2": "x", "path1": null }), "path2 needs path1"),
        (
            json!({ "path2": "" }),
            "path2 \"\": give one line of 1 to 15 characters",
        ),
    ];
    for (change, message) in cases {
        let mut body = campaign();
        let ad = body["ad"].as_object_mut().unwrap();
        for (key, value) in change.as_object().unwrap() {
            if value.is_null() {
                ad.remove(key);
            } else {
                ad.insert(key.clone(), value.clone());
            }
        }
        assert_eq!(
            invalid_of(call(
                "createSearchCampaign",
                &body,
                &mut FakeTransport::default()
            )),
            message,
            "{change}"
        );
    }
}

#[test]
fn an_http_final_url_and_no_dates_are_fine() {
    let mut body = campaign();
    let object = body.as_object_mut().unwrap();
    object.remove("startDate");
    object.remove("endDate");
    object.remove("locations");
    object.remove("languages");
    body["ad"]["finalUrl"] = json!("http://example.com");
    body["ad"].as_object_mut().unwrap().remove("path2");
    let mut transport = FakeTransport::answering([(200, "{}")]);
    call("createSearchCampaign", &body, &mut transport).unwrap();
    let created = &transport.body(0)["mutateOperations"][1]["campaignOperation"]["create"];
    assert_eq!(created.get("startDateTime"), None);
    assert_eq!(created.get("endDateTime"), None);
    assert_eq!(
        transport.body(0)["mutateOperations"]
            .as_array()
            .unwrap()
            .len(),
        6
    );
}
