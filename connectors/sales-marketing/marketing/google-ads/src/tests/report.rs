// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use mesher_connectors_kit::fake::FakeTransport;
use serde_json::{Value, json};

use super::{call, invalid_of, structured_of};

const METRICS: &str = "metrics.impressions, metrics.clicks, metrics.ctr, metrics.average_cpc, metrics.cost_micros, \
    metrics.conversions, metrics.conversions_value, metrics.cost_per_conversion";

#[test]
fn reports_campaigns_over_the_last_30_days_in_currency_units() {
    let answer = r#"{"results":[{"customer":{"currencyCode":"EUR"},
        "campaign":{"resourceName":"customers/1234567890/campaigns/111222333","id":"111222333","name":"Shoes - Search","status":"ENABLED","advertisingChannelType":"SEARCH"},
        "metrics":{"impressions":"18342","clicks":"412","ctr":0.02246,"averageCpc":610048.5436,"costMicros":"251340000","conversions":23.0,"conversionsValue":1840.5,"costPerConversion":10927826.08}}],
        "totalResultsCount":"1",
        "summaryRow":{"metrics":{"impressions":"18342","clicks":"412","ctr":0.02246,"averageCpc":610048.5436,"costMicros":"251340000","conversions":23.0,"conversionsValue":1840.5,"costPerConversion":10927826.08}}}"#;
    let mut transport = FakeTransport::answering([(200, answer)]);
    let answer = call("performanceReport", &json!({}), &mut transport).unwrap();

    let query = format!(
        "SELECT campaign.id, campaign.name, campaign.status, campaign.advertising_channel_type, customer.currency_code, {METRICS} \
         FROM campaign WHERE segments.date DURING LAST_30_DAYS ORDER BY metrics.cost_micros DESC LIMIT 100"
    );
    assert_eq!(
        transport.body(0),
        json!({ "query": query, "searchSettings": { "returnTotalResultsCount": true, "returnSummaryRow": true } })
    );
    let metrics = json!({ "impressions": 18342, "clicks": 412, "ctr": 0.02246, "averageCpc": 0.610_049, "cost": 251.34,
        "conversions": 23.0, "conversionsValue": 1840.5, "costPerConversion": 10.927_826 });
    let mut row = json!({ "campaignId": "111222333", "campaignName": "Shoes - Search", "campaignStatus": "ENABLED", "channelType": "SEARCH" });
    row.as_object_mut()
        .unwrap()
        .extend(metrics.as_object().unwrap().clone());
    assert_eq!(
        structured_of(&answer),
        json!({
            "customerId": "1234567890", "currencyCode": "EUR", "level": "campaign", "dateRange": "LAST_30_DAYS",
            "rows": [row], "rowCount": 1, "totalRows": 1, "truncated": false, "totals": metrics, "query": query
        })
    );
}

#[test]
fn filters_keywords_by_date_campaign_ad_group_and_status_by_day() {
    let answer = r#"{"results":[{"customer":{"currencyCode":"USD"},"segments":{"date":"2026-11-02"},
        "campaign":{"id":"1","name":"C"},"adGroup":{"id":"2","name":"G"},
        "adGroupCriterion":{"criterionId":"3","keyword":{"text":"trail shoes","matchType":"PHRASE"},"status":"ENABLED"},
        "metrics":{"impressions":"4"}}],"totalResultsCount":"7"}"#;
    let mut transport = FakeTransport::answering([(200, answer)]);
    let body = json!({
        "level": "keyword", "startDate": "2026-11-01", "endDate": "2026-11-30",
        "campaignIds": ["1"], "adGroupIds": ["2", "5"], "status": ["ENABLED", "PAUSED"],
        "segmentByDate": true, "orderBy": "conversions", "limit": 1
    });
    let answer = call("performanceReport", &body, &mut transport).unwrap();

    let query = format!(
        "SELECT campaign.id, campaign.name, ad_group.id, ad_group.name, ad_group_criterion.criterion_id, \
         ad_group_criterion.keyword.text, ad_group_criterion.keyword.match_type, ad_group_criterion.status, \
         customer.currency_code, segments.date, {METRICS} FROM keyword_view \
         WHERE segments.date BETWEEN '2026-11-01' AND '2026-11-30' AND campaign.id IN (1) AND ad_group.id IN (2, 5) \
         AND ad_group_criterion.status IN ('ENABLED', 'PAUSED') ORDER BY segments.date, metrics.conversions DESC LIMIT 1"
    );
    assert_eq!(transport.body(0)["query"], json!(query));
    let answer = structured_of(&answer);
    assert_eq!(answer["dateRange"], "2026-11-01 to 2026-11-30");
    assert_eq!(answer["truncated"], true);
    assert_eq!(answer["totals"], Value::Null);
    assert_eq!(
        answer["rows"][0],
        json!({ "date": "2026-11-02", "campaignId": "1", "campaignName": "C", "adGroupId": "2", "adGroupName": "G",
            "criterionId": "3", "keyword": "trail shoes", "matchType": "PHRASE", "keywordStatus": "ENABLED",
            "impressions": 4, "clicks": 0, "ctr": 0.0, "averageCpc": 0.0, "cost": 0.0, "conversions": 0.0,
            "conversionsValue": 0.0, "costPerConversion": 0.0 })
    );
}

#[test]
fn each_level_reads_its_own_resource() {
    for (level, from, order, status) in [
        ("account", "customer", "clicks", None),
        (
            "ad_group",
            "ad_group",
            "impressions",
            Some("ad_group.status IN ('REMOVED')"),
        ),
        (
            "ad",
            "ad_group_ad",
            "conversionsValue",
            Some("ad_group_ad.status IN ('REMOVED')"),
        ),
        ("search_term", "search_term_view", "cost", None),
        (
            "campaign",
            "campaign",
            "cost",
            Some("campaign.status IN ('REMOVED')"),
        ),
    ] {
        let mut transport = FakeTransport::answering([(200, r#"{"results":[{}]}"#)]);
        let mut body = json!({ "level": level, "dateRange": "YESTERDAY", "orderBy": order });
        if status.is_some() {
            body["status"] = json!(["REMOVED"]);
        }
        let answer = call("performanceReport", &body, &mut transport).unwrap();
        let query = transport.body(0)["query"].as_str().unwrap().to_owned();
        assert!(
            query.contains(&format!(
                " FROM {from} WHERE segments.date DURING YESTERDAY"
            )),
            "{query}"
        );
        if let Some(status) = status {
            assert!(query.contains(status), "{query}");
        }
        let answer = structured_of(&answer);
        assert_eq!(
            answer["rows"][0]["clicks"], 0,
            "a row with nothing but zeros"
        );
        assert_eq!(answer["rows"][0].get("campaignId"), None);
        assert_eq!(
            answer["currencyCode"],
            Value::Null,
            "no currency in the row"
        );
    }
}

#[test]
fn refuses_what_the_query_cannot_say() {
    for (body, message) in [
        (
            json!({ "dateRange": "LAST_30_DAYS", "startDate": "2026-01-01" }),
            "give dateRange or startDate and endDate, not both",
        ),
        (
            json!({ "dateRange": "LAST_30_DAYS", "endDate": "2026-01-01" }),
            "give dateRange or startDate and endDate, not both",
        ),
        (
            json!({ "startDate": "2026-01-01" }),
            "give both startDate and endDate",
        ),
        (
            json!({ "endDate": "2026-01-01" }),
            "give both startDate and endDate",
        ),
        (
            json!({ "startDate": "2026-02-01", "endDate": "2026-01-01" }),
            "startDate is after endDate",
        ),
        (
            json!({ "startDate": "2026-02-01", "endDate": "Jan 1" }),
            "endDate \"Jan 1\" is not a date: use YYYY-MM-DD",
        ),
        (
            json!({ "startDate": "yesterday", "endDate": "2026-01-01" }),
            "startDate \"yesterday\" is not a date: use YYYY-MM-DD",
        ),
        (json!({ "limit": 0 }), "limit must be 1 to 10000"),
        (
            json!({ "level": "account", "campaignIds": ["1"] }),
            "campaignIds filters campaign level and below, not account",
        ),
        (
            json!({ "campaignIds": ["one"] }),
            "campaignIds \"one\" is not an id: digits only",
        ),
        (
            json!({ "adGroupIds": ["2"] }),
            "adGroupIds filters ad_group level and below",
        ),
        (
            json!({ "level": "ad", "adGroupIds": ["x"] }),
            "adGroupIds \"x\" is not an id: digits only",
        ),
        (
            json!({ "level": "search_term", "status": ["ENABLED"] }),
            "status filters campaign, ad_group, ad and keyword levels only",
        ),
    ] {
        assert_eq!(
            invalid_of(call(
                "performanceReport",
                &body,
                &mut FakeTransport::default()
            )),
            message,
            "{body}"
        );
    }
    let message = invalid_of(call(
        "performanceReport",
        &json!({ "dateRange": "LAST_YEAR" }),
        &mut FakeTransport::default(),
    ));
    assert!(
        message.starts_with("dateRange \"LAST_YEAR\" is not one of TODAY, "),
        "{message}"
    );
}
