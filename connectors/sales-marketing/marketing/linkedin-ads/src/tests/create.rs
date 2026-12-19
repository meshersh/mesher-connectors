// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use mesher_connectors_kit::fake::{FakeTransport, response};
use serde_json::json;

use super::*;

fn targeting() -> Value {
    json!({
        "include": [
            { "locations": ["urn:li:geo:103035651"] },
            { "seniorities": ["urn:li:seniority:4", "urn:li:seniority:5"] },
        ],
        "exclude": { "seniorities": ["urn:li:seniority:3"] },
    })
}

#[test]
fn a_campaign_group_is_created_as_a_draft() {
    let mut transport = FakeTransport::new([
        Ok(response(200, ACCOUNT_INFO)),
        Ok(created("urn%3Ali%3AsponsoredCampaignGroup%3A615432109")),
    ]);
    let answer = answer_of(
        "createCampaignGroup",
        &json!({
            "accountId": ACCOUNT,
            "name": " Winter 2027 ",
            "start": "2027-01-01",
            "end": "2027-03-01",
            "totalBudget": 3000,
            "objectiveType": "WEBSITE_VISIT",
        }),
        &mut transport,
    );
    assert_eq!(
        answer,
        json!({
            "id": GROUP,
            "urn": "urn:li:sponsoredCampaignGroup:615432109",
            "accountId": ACCOUNT,
            "name": "Winter 2027",
            "status": "DRAFT",
        })
    );
    assert_eq!(
        sent(&transport, 1),
        "Post adAccounts/512345678/adCampaignGroups"
    );
    assert_eq!(
        transport.body(1),
        json!({
            "account": "urn:li:sponsoredAccount:512345678",
            "name": "Winter 2027",
            "status": "DRAFT",
            "runSchedule": { "start": 1_798_761_600_000_i64, "end": 1_803_859_200_000_i64 },
            "totalBudget": { "amount": "3000", "currencyCode": "USD" },
            "objectiveType": "WEBSITE_VISIT",
        })
    );
}

#[test]
fn a_campaign_group_without_a_budget_needs_no_currency() {
    let mut transport = FakeTransport::new([Ok(created("615432109"))]);
    let answer = answer_of(
        "createCampaignGroup",
        &json!({ "accountId": ACCOUNT, "name": "G", "status": "ACTIVE" }),
        &mut transport,
    );
    assert_eq!(answer["status"], "ACTIVE");
    assert_eq!(
        transport.body(0)["runSchedule"].as_object().unwrap().len(),
        1
    );
}

#[test]
fn campaign_group_input_is_checked() {
    let long = "x".repeat(201);
    refuses(
        "createCampaignGroup",
        &json!({ "name": " " }),
        "name must be 1 to 200 bytes",
    );
    refuses(
        "createCampaignGroup",
        &json!({ "name": long }),
        "name must be 1 to 200 bytes",
    );
    refuses(
        "createCampaignGroup",
        &json!({ "name": "G", "status": "PAUSED" }),
        "use DRAFT or ACTIVE",
    );
    refuses(
        "createCampaignGroup",
        &json!({ "name": "G", "objectiveType": "x" }),
        "objectiveType",
    );
    refuses(
        "createCampaignGroup",
        &json!({ "name": "G", "totalBudget": 1 }),
        "totalBudget needs an end",
    );
    refuses(
        "createCampaignGroup",
        &json!({ "name": "G", "end": "2099-01-01", "totalBudget": "lots" }),
        "totalBudget",
    );
}

#[test]
fn a_campaign_is_created_with_the_accounts_currency_and_organization() {
    let mut transport = FakeTransport::new([
        Ok(response(200, ACCOUNT_INFO)),
        Ok(created("urn:li:sponsoredCampaign:701234567")),
    ]);
    let answer = answer_of(
        "createCampaign",
        &json!({
            "accountId": ACCOUNT,
            "campaignGroupId": GROUP,
            "name": "Winter menu - Berlin",
            "objectiveType": "WEBSITE_VISIT",
            "optimizationTargetType": "MAX_CLICK",
            "dailyBudget": 50,
            "totalBudget": "1500.00",
            "start": "2027-01-05",
            "end": "2027-03-01",
            "targeting": targeting(),
            "locale": "de_DE",
        }),
        &mut transport,
    );
    assert_eq!(
        answer,
        json!({
            "id": CAMPAIGN,
            "urn": "urn:li:sponsoredCampaign:701234567",
            "accountId": ACCOUNT,
            "name": "Winter menu - Berlin",
            "status": "DRAFT",
            "currency": "USD",
        })
    );
    assert_eq!(sent(&transport, 1), "Post adAccounts/512345678/adCampaigns");
    assert_eq!(
        transport.body(1),
        json!({
            "account": "urn:li:sponsoredAccount:512345678",
            "campaignGroup": "urn:li:sponsoredCampaignGroup:615432109",
            "name": "Winter menu - Berlin",
            "type": "SPONSORED_UPDATES",
            "costType": "CPM",
            "dailyBudget": { "amount": "50", "currencyCode": "USD" },
            "totalBudget": { "amount": "1500.00", "currencyCode": "USD" },
            "unitCost": { "amount": "0", "currencyCode": "USD" },
            "locale": { "country": "DE", "language": "de" },
            "runSchedule": { "start": 1_799_107_200_000_i64, "end": 1_803_859_200_000_i64 },
            "targetingCriteria": {
                "include": { "and": [
                    { "or": { "urn:li:adTargetingFacet:locations": ["urn:li:geo:103035651"] } },
                    { "or": { "urn:li:adTargetingFacet:seniorities": ["urn:li:seniority:4", "urn:li:seniority:5"] } },
                    { "or": { "urn:li:adTargetingFacet:interfaceLocales": ["urn:li:locale:de_DE"] } },
                ] },
                "exclude": { "or": { "urn:li:adTargetingFacet:seniorities": ["urn:li:seniority:3"] } },
            },
            "status": "DRAFT",
            "audienceExpansionEnabled": false,
            "offsiteDeliveryEnabled": false,
            "politicalIntent": "NOT_POLITICAL",
            "objectiveType": "WEBSITE_VISIT",
            "optimizationTargetType": "MAX_CLICK",
            "associatedEntity": "urn:li:organization:2414183",
        })
    );
}

#[test]
fn a_campaign_takes_its_own_choices() {
    let mut transport = FakeTransport::new([
        Ok(response(200, r#"{"currency":"EUR"}"#)),
        Ok(created("701234999")),
    ]);
    let targeting = json!({ "include": [{
        "urn:li:adTargetingFacet:interfaceLocales": ["urn:li:locale:en_US"],
        "locations": ["urn:li:geo:1"],
    }] });
    answer_of(
        "createCampaign",
        &json!({
            "accountId": ACCOUNT,
            "campaignGroupId": GROUP,
            "name": "Text",
            "type": "TEXT_AD",
            "costType": "CPC",
            "dailyBudget": 20,
            "bid": "4.5",
            "targeting": targeting,
            "status": "ACTIVE",
            "associatedEntity": " urn:li:organization:9 ",
            "audienceExpansion": true,
            "offsiteDelivery": true,
            "political": true,
        }),
        &mut transport,
    );
    let body = transport.body(1);
    assert_eq!(body["type"], "TEXT_AD");
    assert_eq!(body["costType"], "CPC");
    assert_eq!(
        body["unitCost"],
        json!({ "amount": "4.5", "currencyCode": "EUR" })
    );
    assert_eq!(body["status"], "ACTIVE");
    assert_eq!(body["associatedEntity"], "urn:li:organization:9");
    assert_eq!(body["audienceExpansionEnabled"], true);
    assert_eq!(body["offsiteDeliveryEnabled"], true);
    assert_eq!(body["politicalIntent"], "POLITICAL");
    assert_eq!(
        body["targetingCriteria"]["include"]["and"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert_eq!(body.get("exclude"), None);
    assert_eq!(body.get("totalBudget"), None);
}

#[test]
fn campaign_input_is_checked() {
    let base = || json!({ "campaignGroupId": GROUP, "name": "C", "dailyBudget": 5, "targeting": targeting() });
    let with = |key: &str, value: Value| {
        let mut body = base();
        body[key] = value;
        body
    };
    refuses(
        "createCampaign",
        &with("campaignGroupId", json!("x")),
        "campaignGroupId",
    );
    refuses("createCampaign", &with("name", json!("")), "name");
    refuses(
        "createCampaign",
        &with("status", json!("ARCHIVED")),
        "status",
    );
    refuses("createCampaign", &with("type", json!("text")), "type");
    refuses(
        "createCampaign",
        &with("costType", json!("cpc")),
        "costType",
    );
    refuses(
        "createCampaign",
        &with("objectiveType", json!("visits")),
        "objectiveType",
    );
    refuses(
        "createCampaign",
        &with("optimizationTargetType", json!("")),
        "optimizationTargetType",
    );
    refuses("createCampaign", &with("locale", json!("German")), "locale");
    refuses("createCampaign", &with("start", json!("soon")), "start");
    refuses("createCampaign", &with("bid", json!("free")), "unitCost");
    let mut body = base();
    body.as_object_mut().unwrap().remove("dailyBudget");
    refuses(
        "createCampaign",
        &body,
        "give dailyBudget, totalBudget or both",
    );
}

#[test]
fn a_creative_sponsors_a_post_or_shows_a_text_ad() {
    let mut transport = FakeTransport::new([Ok(created("urn:li:sponsoredCreative:801234567"))]);
    let answer = answer_of(
        "createCreative",
        &json!({
            "accountId": ACCOUNT,
            "campaignId": CAMPAIGN,
            "postUrn": " urn:li:ugcPost:7140000000000000000 ",
            "name": "Stollen video",
        }),
        &mut transport,
    );
    assert_eq!(
        answer,
        json!({
            "id": CREATIVE,
            "urn": "urn:li:sponsoredCreative:801234567",
            "accountId": ACCOUNT,
            "campaignId": CAMPAIGN,
            "status": "ACTIVE",
        })
    );
    assert_eq!(sent(&transport, 0), "Post adAccounts/512345678/creatives");
    assert_eq!(
        transport.body(0),
        json!({
            "campaign": "urn:li:sponsoredCampaign:701234567",
            "intendedStatus": "ACTIVE",
            "content": { "reference": "urn:li:ugcPost:7140000000000000000" },
            "name": "Stollen video",
        })
    );

    let mut transport = FakeTransport::new([Ok(created("2"))]);
    answer_of(
        "createCreative",
        &json!({
            "accountId": ACCOUNT,
            "campaignId": CAMPAIGN,
            "textAd": {
                "headline": "Fresh stollen daily",
                "description": "Order online, pick up warm.",
                "landingPage": "https://examplebakery.test/stollen",
                "image": "urn:li:image:C4E22AQGX",
            },
            "name": " ",
            "status": "DRAFT",
        }),
        &mut transport,
    );
    assert_eq!(
        transport.body(0),
        json!({
            "campaign": "urn:li:sponsoredCampaign:701234567",
            "intendedStatus": "DRAFT",
            "content": { "textAd": {
                "headline": "Fresh stollen daily",
                "description": "Order online, pick up warm.",
                "landingPage": "https://examplebakery.test/stollen",
                "image": "urn:li:image:C4E22AQGX",
            } },
        })
    );
}

#[test]
fn creative_input_is_checked() {
    let ad = |headline: &str, description: &str, page: &str| json!({ "campaignId": CAMPAIGN, "textAd": { "headline": headline, "description": description, "landingPage": page } });
    let long = "x".repeat(76);
    refuses(
        "createCreative",
        &json!({ "campaignId": "x", "postUrn": "urn:li:share:1" }),
        "campaignId",
    );
    refuses(
        "createCreative",
        &json!({ "campaignId": CAMPAIGN }),
        "give either postUrn or textAd",
    );
    refuses(
        "createCreative",
        &json!({ "campaignId": CAMPAIGN, "postUrn": "1" }),
        "postUrn",
    );
    refuses(
        "createCreative",
        &json!({ "campaignId": CAMPAIGN, "postUrn": "urn:li:share:1", "status": "ARCHIVED" }),
        "status",
    );
    refuses("createCreative", &ad("", "d", "https://a.test"), "headline");
    refuses(
        "createCreative",
        &ad("h", &long, "https://a.test"),
        "description",
    );
    refuses("createCreative", &ad("h", "d", "a.test"), "landingPage");
}

#[test]
fn schedules_and_targeting_are_checked_before_creating() {
    refuses(
        "createCampaignGroup",
        &json!({ "name": "G", "start": "soon" }),
        "start",
    );
    refuses(
        "createCampaignGroup",
        &json!({ "name": "G", "end": "later" }),
        "end",
    );
    refuses(
        "createCampaign",
        &json!({ "campaignGroupId": GROUP, "name": "C", "dailyBudget": 5, "targeting": { "include": [{ "locations": [1] }] } }),
        "targeting.include.locations",
    );
}
