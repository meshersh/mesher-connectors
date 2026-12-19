// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use serde_json::json;

use super::*;

#[test]
fn facets_are_listed() {
    let body = r#"{"elements":[
        {"facetName":"seniorities","availableEntityFinders":["AD_TARGETING_FACET"],"entityTypes":["SENIORITY"],"$URN":"urn:li:adTargetingFacet:seniorities"},
        {"facetName":"genders","availableEntityFinders":["AD_TARGETING_FACET"],"entityTypes":["GENDER"],"adTargetingFacetUrn":"urn:li:adTargetingFacet:genders"},
        {}
    ]}"#;
    let mut transport = ok(&[body]);
    let answer = answer_of("findTargeting", &json!({}), &mut transport);
    assert_eq!(
        answer,
        json!({
            "count": 3,
            "facets": [
                { "name": "seniorities", "urn": "urn:li:adTargetingFacet:seniorities", "finders": ["AD_TARGETING_FACET"], "entityTypes": ["SENIORITY"] },
                { "name": "genders", "urn": "urn:li:adTargetingFacet:genders", "finders": ["AD_TARGETING_FACET"], "entityTypes": ["GENDER"] },
                {},
            ],
        })
    );
    assert_eq!(sent(&transport, 0), "Get adTargetingFacets");
}

#[test]
fn a_facets_values_are_searched_or_listed() {
    let body = r#"{"elements":[{"urn":"urn:li:geo:103035651","facetUrn":"urn:li:adTargetingFacet:locations","name":"Berlin, Germany"}]}"#;
    let mut transport = ok(&[body]);
    let answer = answer_of(
        "findTargeting",
        &json!({ "facet": "locations", "query": " berlin mitte ", "locale": "de_DE" }),
        &mut transport,
    );
    assert_eq!(
        answer,
        json!({
            "facet": "urn:li:adTargetingFacet:locations",
            "count": 1,
            "values": [{ "urn": "urn:li:geo:103035651", "name": "Berlin, Germany" }],
        })
    );
    assert_eq!(
        sent(&transport, 0),
        "Get adTargetingEntities?q=typeahead&query=berlin%20mitte&queryVersion=QUERY_USES_URNS&facet=urn%3Ali%3AadTargetingFacet%3Alocations&locale=(language:de,country:DE)"
    );

    let mut transport = ok(&[r#"{"elements":[{}]}"#]);
    let answer = answer_of(
        "findTargeting",
        &json!({ "facet": "urn:li:adTargetingFacet:seniorities", "query": "" }),
        &mut transport,
    );
    assert_eq!(answer["values"], json!([{}]));
    assert_eq!(
        sent(&transport, 0),
        "Get adTargetingEntities?q=adTargetingFacet&queryVersion=QUERY_USES_URNS&facet=urn%3Ali%3AadTargetingFacet%3Aseniorities&locale=(language:en,country:US)"
    );
}

#[test]
fn targeting_input_is_checked() {
    refuses("findTargeting", &json!({ "facet": "job titles" }), "facet");
    refuses("findTargeting", &json!({ "facet": "" }), "facet");
    refuses("findTargeting", &json!({ "locale": "xx" }), "locale");
    let estimate = |targeting: Value| json!({ "targeting": targeting });
    refuses(
        "estimateAudience",
        &estimate(json!({ "include": [] })),
        "at least one group",
    );
    refuses(
        "estimateAudience",
        &estimate(json!({ "include": [{}] })),
        "a group needs at least one facet",
    );
    refuses(
        "estimateAudience",
        &estimate(json!({ "include": [{ "locations": [] }] })),
        "targeting.include.locations",
    );
    refuses(
        "estimateAudience",
        &estimate(json!({ "include": [{ "locations": "urn:li:geo:1" }] })),
        "targeting.include.locations",
    );
    refuses(
        "estimateAudience",
        &estimate(json!({ "include": [{ "locations": ["Berlin"] }] })),
        "targeting.include.locations",
    );
    refuses(
        "estimateAudience",
        &estimate(
            json!({ "include": [{ "locations": ["urn:li:geo:1"] }], "exclude": { "a b": ["urn:li:x:1"] } }),
        ),
        "targeting.exclude",
    );
    let many: Vec<String> = (0..201).map(|n| format!("urn:li:geo:{n}")).collect();
    refuses(
        "estimateAudience",
        &estimate(json!({ "include": [{ "locations": many }] })),
        "at most 200",
    );
    refuses(
        "estimateAudience",
        &estimate(json!({ "include": [{ "x": ["urn:li:x:1"] }], "other": 1 })),
        "other",
    );
    let valid = json!({ "include": [{ "locations": ["urn:li:geo:1"] }] });
    refuses(
        "estimateAudience",
        &json!({ "targeting": valid, "campaignType": "text ad" }),
        "campaignType",
    );
    refuses(
        "estimateAudience",
        &json!({ "targeting": valid, "dailyBudget": "lots" }),
        "dailyBudget",
    );
}

#[test]
fn an_audience_is_counted() {
    let mut transport = ok(&[r#"{"elements":[{"total":170000000,"active":0}]}"#]);
    let answer = answer_of(
        "estimateAudience",
        &json!({
            "targeting": {
                "include": [
                    { "locations": ["urn:li:geo:101174742", "urn:li:geo:103644278"] },
                    { "staffCountRanges": ["urn:li:staffCountRange:(501,1000)"], "skills": ["urn:li:skill:17"] },
                ],
                "exclude": { "seniorities": ["urn:li:seniority:3"] },
            },
        }),
        &mut transport,
    );
    assert_eq!(
        answer,
        json!({ "total": 170_000_000, "active": 0, "runnable": true })
    );
    assert_eq!(
        sent(&transport, 0),
        "Get audienceCounts?q=targetingCriteriaV2&targetingCriteria=(include:(and:List((or:(urn%3Ali%3AadTargetingFacet%3Alocations:List(urn%3Ali%3Ageo%3A101174742,urn%3Ali%3Ageo%3A103644278))),(or:(urn%3Ali%3AadTargetingFacet%3AstaffCountRanges:List(urn%3Ali%3AstaffCountRange%3A%28501%2C1000%29),urn%3Ali%3AadTargetingFacet%3Askills:List(urn%3Ali%3Askill%3A17))))),exclude:(or:(urn%3Ali%3AadTargetingFacet%3Aseniorities:List(urn%3Ali%3Aseniority%3A3))))"
    );

    let mut transport = ok(&[EMPTY]);
    let answer = answer_of(
        "estimateAudience",
        &json!({ "targeting": { "include": [{ "locations": ["urn:li:geo:1"] }] }, "accountId": ACCOUNT }),
        &mut transport,
    );
    assert_eq!(
        answer,
        json!({ "total": 0, "active": 0, "runnable": false })
    );
}

#[test]
fn bids_are_suggested_for_a_campaign_type() {
    let pricing = r#"{"elements":[{"suggestedBid":{"default":{"amount":"24.50","currencyCode":"USD"},"min":{"amount":"18.20","currencyCode":"USD"},"max":{"amount":"31.75","currencyCode":"USD"}},"bidLimits":{"min":{"amount":"2","currencyCode":"USD"},"max":{"amount":"200.0","currencyCode":"USD"}},"dailyBudgetLimits":{"default":{"amount":"25.00","currencyCode":"USD"},"min":{"amount":"10.00","currencyCode":"USD"},"max":{"amount":"1000000.00","currencyCode":"USD"}}}]}"#;
    let mut transport = ok(&[
        r#"{"elements":[{"total":170000,"active":12}]}"#,
        ACCOUNT_INFO,
        pricing,
    ]);
    let answer = answer_of(
        "estimateAudience",
        &json!({
            "targeting": { "include": [{ "locations": ["urn:li:geo:103035651"] }] },
            "accountId": ACCOUNT,
            "campaignType": "SPONSORED_UPDATES",
            "bidType": "CPC",
            "dailyBudget": 50,
            "objectiveType": "WEBSITE_VISIT",
            "optimizationTargetType": "MAX_CLICK",
            "audienceExpansion": true,
        }),
        &mut transport,
    );
    assert_eq!(
        answer,
        json!({
            "total": 170_000,
            "active": 12,
            "runnable": true,
            "currency": "USD",
            "suggestedBid": { "min": "18.20", "default": "24.50", "max": "31.75" },
            "bidLimits": { "min": "2", "max": "200.0" },
            "dailyBudgetLimits": { "min": "10.00", "default": "25.00", "max": "1000000.00" },
        })
    );
    assert_eq!(
        sent(&transport, 2),
        "Get adBudgetPricing?q=criteriaV2&account=urn%3Ali%3AsponsoredAccount%3A512345678&campaignType=SPONSORED_UPDATES&bidType=CPC&matchType=AUDIENCE_EXPANDED&currency=USD&targetingCriteria=(include:(and:List((or:(urn%3Ali%3AadTargetingFacet%3Alocations:List(urn%3Ali%3Ageo%3A103035651))))))&dailyBudget=(amount:50,currencyCode:USD)&objectiveType=WEBSITE_VISIT&optimizationTargetType=MAX_CLICK"
    );

    let mut transport = ok(&[EMPTY, ACCOUNT_INFO, EMPTY]);
    let answer = answer_of(
        "estimateAudience",
        &json!({
            "targeting": { "include": [{ "locations": ["urn:li:geo:1"] }] },
            "accountId": ACCOUNT,
            "campaignType": "TEXT_AD",
        }),
        &mut transport,
    );
    assert_eq!(
        answer,
        json!({ "total": 0, "active": 0, "runnable": false, "currency": "USD" })
    );
    assert!(sent(&transport, 2).contains("&bidType=CPM&matchType=EXACT&"));
}
