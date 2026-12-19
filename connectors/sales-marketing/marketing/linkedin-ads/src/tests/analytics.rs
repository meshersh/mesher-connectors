// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use serde_json::json;

use super::*;

const ROWS: &str = r#"{"elements":[
    {"pivotValues":["urn:li:sponsoredCampaign:701234567"],"dateRange":{"start":{"year":2027,"month":1,"day":5},"end":{"year":2027,"month":1,"day":31}},"impressions":54494,"clicks":177,"costInLocalCurrency":"1342.17","landingPageClicks":160,"totalEngagements":412,"externalWebsiteConversions":12,"oneClickLeads":0},
    {"pivotValues":["urn:li:sponsoredCampaign:9"],"dateRange":{"start":{"year":2027,"month":1}},"impressions":506,"clicks":3,"costInLocalCurrency":"7.83"}
],"paging":{"count":10,"start":0,"links":[]}}"#;

const NAMES: &str = r#"{"elements":[{"id":701234567,"name":"Winter menu - Berlin"}]}"#;

#[test]
fn a_campaign_report_names_its_campaigns_and_totals() {
    let mut transport = ok(&[ONE_ROLE, ACCOUNT_INFO, ROWS, NAMES]);
    let answer = answer_of(
        "getAdAnalytics",
        &json!({ "start": "2027-01-01", "end": "2027-01-31" }),
        &mut transport,
    );
    assert_eq!(
        answer,
        json!({
            "accountId": ACCOUNT,
            "currency": "USD",
            "start": "2027-01-01",
            "end": "2027-01-31",
            "pivots": ["CAMPAIGN"],
            "count": 2,
            "totals": {
                "impressions": 55000,
                "clicks": 180,
                "costInLocalCurrency": 1350,
                "landingPageClicks": 160,
                "totalEngagements": 412,
                "externalWebsiteConversions": 12,
                "oneClickLeads": 0,
                "ctr": 0.003_273,
                "cpc": 7.5,
                "cpm": 24.5455,
            },
            "rows": [
                {
                    "start": "2027-01-05",
                    "end": "2027-01-31",
                    "names": ["Winter menu - Berlin"],
                    "pivotValues": ["urn:li:sponsoredCampaign:701234567"],
                    "impressions": 54494,
                    "clicks": 177,
                    "costInLocalCurrency": "1342.17",
                    "landingPageClicks": 160,
                    "totalEngagements": 412,
                    "externalWebsiteConversions": 12,
                    "oneClickLeads": 0,
                },
                {
                    "names": [null],
                    "pivotValues": ["urn:li:sponsoredCampaign:9"],
                    "impressions": 506,
                    "clicks": 3,
                    "costInLocalCurrency": "7.83",
                },
            ],
        })
    );
    assert_eq!(
        sent(&transport, 2),
        "Get adAnalytics?q=analytics&pivot=CAMPAIGN&timeGranularity=ALL&dateRange=(start:(year:2027,month:1,day:1),end:(year:2027,month:1,day:31))&accounts=List(urn%3Ali%3AsponsoredAccount%3A512345678)&fields=impressions,clicks,costInLocalCurrency,landingPageClicks,totalEngagements,externalWebsiteConversions,oneClickLeads,dateRange,pivotValues"
    );
    assert_eq!(
        sent(&transport, 3),
        "Get adAccounts/512345678/adCampaigns?q=search&search=(id:(values:List(urn%3Ali%3AsponsoredCampaign%3A701234567,urn%3Ali%3AsponsoredCampaign%3A9)))&pageSize=1000"
    );
}

#[test]
fn several_pivots_use_the_statistics_finder() {
    let rows = r#"{"elements":[{"pivotValues":["urn:li:sponsoredAccount:512345678","urn:li:sponsoredCampaignGroup:615432109","urn:li:sponsoredCreative:1"],"impressions":10,"clicks":0,"costInUsd":"1.5"}]}"#;
    let groups = r#"{"elements":[{"id":615432109,"name":"Winter 2027"}]}"#;
    let mut transport = ok(&[ACCOUNT_INFO, rows, groups]);
    let answer = answer_of(
        "getAdAnalytics",
        &json!({
            "accountId": ACCOUNT,
            "start": "2027-01-01",
            "pivots": ["account", "CAMPAIGN_GROUP", "CREATIVE"],
            "timeGranularity": "DAILY",
            "metrics": ["impressions", "clicks", "costInUsd", "approximateMemberReach"],
            "campaignGroupIds": [GROUP],
        }),
        &mut transport,
    );
    assert_eq!(
        answer["rows"][0]["names"],
        json!(["Example Bakery Ads", "Winter 2027", null])
    );
    assert_eq!(
        answer["totals"],
        json!({ "impressions": 10, "clicks": 0, "costInUsd": 1.5, "ctr": 0 })
    );
    assert_eq!(answer.get("end"), None);
    assert_eq!(
        sent(&transport, 1),
        "Get adAnalytics?q=statistics&pivots=List(ACCOUNT,CAMPAIGN_GROUP,CREATIVE)&timeGranularity=DAILY&dateRange=(start:(year:2027,month:1,day:1))&campaignGroups=List(urn%3Ali%3AsponsoredCampaignGroup%3A615432109)&fields=impressions,clicks,costInUsd,approximateMemberReach,dateRange,pivotValues"
    );
    assert_eq!(
        sent(&transport, 2),
        "Get adAccounts/512345678/adCampaignGroups?q=search&search=(id:(values:List(urn%3Ali%3AsponsoredCampaignGroup%3A615432109)))&pageSize=1000"
    );
}

#[test]
fn other_pivots_need_no_names() {
    let rows = r#"{"elements":[{"pivotValues":["urn:li:seniority:4"],"impressions":0,"costInLocalCurrency":"0"}]}"#;
    let mut transport = ok(&[r#"{"currency":"EUR"}"#, rows]);
    let answer = answer_of(
        "getAdAnalytics",
        &json!({
            "accountId": ACCOUNT,
            "start": "2027-01-01",
            "pivots": ["MEMBER_SENIORITY"],
            "campaignIds": [CAMPAIGN],
            "metrics": ["impressions", "costInLocalCurrency", "clicks"],
        }),
        &mut transport,
    );
    assert_eq!(answer["rows"][0].get("names"), None);
    assert_eq!(
        answer["totals"],
        json!({ "impressions": 0, "costInLocalCurrency": 0, "clicks": 0 })
    );
    assert!(
        sent(&transport, 1).contains("&campaigns=List(urn%3Ali%3AsponsoredCampaign%3A701234567)&")
    );

    let mut transport = ok(&[
        r#"{"currency":"EUR"}"#,
        r#"{"elements":[{"pivotValues":["urn:li:sponsoredAccount:1"],"clicks":true}]}"#,
    ]);
    let answer = answer_of(
        "getAdAnalytics",
        &json!({ "accountId": ACCOUNT, "start": "2027-01-01", "pivots": ["ACCOUNT"], "metrics": ["clicks"] }),
        &mut transport,
    );
    assert_eq!(answer["rows"][0]["names"], json!([null]));
    assert_eq!(answer["totals"], json!({ "clicks": 0 }));
}

#[test]
fn report_input_is_checked() {
    let report = |extra: Value| {
        let mut body = json!({ "start": "2027-01-01" });
        for (key, value) in extra.as_object().unwrap() {
            body[key] = value.clone();
        }
        body
    };
    refuses("getAdAnalytics", &json!({ "start": "2027-1-1" }), "start");
    refuses("getAdAnalytics", &json!({ "start": "2027-02-30" }), "start");
    refuses("getAdAnalytics", &json!({ "start": "+027-01-01" }), "start");
    refuses("getAdAnalytics", &report(json!({ "end": "x" })), "end");
    refuses(
        "getAdAnalytics",
        &report(json!({ "end": "2026-12-31" })),
        "end must not be before start",
    );
    refuses(
        "getAdAnalytics",
        &report(json!({ "pivots": ["A", "B", "C", "D"] })),
        "pivots: at most 3",
    );
    refuses(
        "getAdAnalytics",
        &report(json!({ "pivots": ["CAMPAIGN-X"] })),
        "pivots: use values",
    );
    refuses(
        "getAdAnalytics",
        &report(json!({ "pivots": [" "] })),
        "pivots: use values",
    );
    refuses(
        "getAdAnalytics",
        &report(json!({ "pivots": ["CAMPAIGN", "MEMBER_INDUSTRY"] })),
        "a MEMBER_ pivot goes alone",
    );
    let many: Vec<String> = (0..19).map(|n| format!("m{n}")).collect();
    refuses(
        "getAdAnalytics",
        &report(json!({ "metrics": many })),
        "metrics: at most 18",
    );
    refuses(
        "getAdAnalytics",
        &report(json!({ "metrics": ["cost,usd"] })),
        "metrics: use",
    );
    refuses(
        "getAdAnalytics",
        &report(json!({ "metrics": [""] })),
        "metrics: use",
    );
    refuses(
        "getAdAnalytics",
        &report(json!({ "timeGranularity": "WEEKLY" })),
        "timeGranularity",
    );
    refuses(
        "getAdAnalytics",
        &report(json!({ "campaignIds": ["x"] })),
        "campaignIds",
    );
    refuses(
        "getAdAnalytics",
        &report(json!({ "campaignGroupIds": ["x"] })),
        "campaignGroupIds",
    );
}

#[test]
fn names_are_looked_up_a_hundred_at_a_time() {
    let rows: Vec<Value> = (1..=150)
        .map(|n| json!({ "pivotValues": [format!("urn:li:sponsoredCampaign:{n}")], "impressions": 1 }))
        .collect();
    let rows = json!({ "elements": rows }).to_string();
    let mut transport = ok(&[ACCOUNT_INFO, &rows, EMPTY, EMPTY]);
    let answer = answer_of(
        "getAdAnalytics",
        &json!({ "accountId": ACCOUNT, "start": "2027-01-01", "metrics": ["impressions"] }),
        &mut transport,
    );
    assert_eq!(answer["count"], 150);
    assert_eq!(answer["totals"], json!({ "impressions": 150 }));
    assert_eq!(transport.sent.len(), 4);
}

#[test]
fn totals_round_and_skip_what_does_not_add_up() {
    assert_eq!(analytics_rounded(0.1 + 0.2), json!(0.3));
    assert_eq!(analytics_rounded(f64::NAN), Value::Null);
    assert_eq!(analytics_rounded(1e16), json!(1e16));
}

fn analytics_rounded(value: f64) -> Value {
    crate::analytics::rounded(value, 6)
}

#[test]
fn names_skip_items_without_an_id_or_a_name() {
    let names = r#"{"elements":[{"name":"No id"},{"id":701234567},{"id":"urn:li:sponsoredCampaign:9","name":"Nine"}]}"#;
    let mut transport = ok(&[ACCOUNT_INFO, ROWS, names]);
    let answer = answer_of(
        "getAdAnalytics",
        &json!({ "accountId": ACCOUNT, "start": "2027-01-01" }),
        &mut transport,
    );
    assert_eq!(answer["rows"][0]["names"], json!([null]));
    assert_eq!(answer["rows"][1]["names"], json!(["Nine"]));
}
