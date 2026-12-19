// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use serde_json::json;

use super::*;

const GROUPS: &str = r#"{"elements":[{"id":615432109,"name":"Winter 2027","status":"ACTIVE","totalBudget":{"amount":"3000","currencyCode":"USD"},"runSchedule":{"start":1798761600000,"end":1803859200000},"servingStatuses":["RUNNABLE"],"test":false,"account":"urn:li:sponsoredAccount:512345678"}],"metadata":{}}"#;

const CAMPAIGNS: &str = r#"{"elements":[
    {"id":701234567,"name":"Winter menu - Berlin","status":"ACTIVE","type":"SPONSORED_UPDATES","campaignGroup":"urn:li:sponsoredCampaignGroup:615432109","objectiveType":"WEBSITE_VISIT","costType":"CPM","optimizationTargetType":"MAX_CLICK","dailyBudget":{"amount":"50","currencyCode":"USD"},"unitCost":{"amount":"0","currencyCode":"USD"},"runSchedule":{"start":1799107200000},"servingStatuses":["RUNNABLE"],"format":"SINGLE_VIDEO","locale":{"country":"US","language":"en"},"test":false},
    {"id":701234568,"name":"Orphan","campaignGroup":"urn:li:sponsoredCampaignGroup:1","totalBudget":{"amount":100,"currencyCode":"USD"},"locale":{"language":"en"}}
],"metadata":{"nextPageToken":"NEXT"}}"#;

#[test]
fn campaigns_come_with_their_group_names() {
    let mut transport = ok(&[GROUPS, CAMPAIGNS]);
    let answer = answer_of(
        "listCampaigns",
        &json!({
            "accountId": ACCOUNT,
            "statuses": ["ACTIVE", "PAUSED"],
            "types": ["SPONSORED_UPDATES"],
            "campaignGroupIds": [GROUP],
            "campaignIds": ["urn:li:sponsoredCampaign:701234567"],
            "name": " Winter menu - Berlin ",
            "test": false,
            "limit": 2,
            "pageToken": "abc=",
        }),
        &mut transport,
    );
    assert_eq!(
        answer,
        json!({
            "accountId": ACCOUNT,
            "count": 2,
            "campaigns": [
                {
                    "id": CAMPAIGN,
                    "name": "Winter menu - Berlin",
                    "status": "ACTIVE",
                    "type": "SPONSORED_UPDATES",
                    "campaignGroupName": "Winter 2027",
                    "campaignGroupId": GROUP,
                    "objectiveType": "WEBSITE_VISIT",
                    "costType": "CPM",
                    "optimizationTargetType": "MAX_CLICK",
                    "dailyBudget": { "amount": "50", "currency": "USD" },
                    "bid": { "amount": "0", "currency": "USD" },
                    "start": "2027-01-05T00:00:00Z",
                    "servingStatuses": ["RUNNABLE"],
                    "format": "SINGLE_VIDEO",
                    "test": false,
                    "locale": "en_US",
                },
                {
                    "id": "701234568",
                    "name": "Orphan",
                    "campaignGroupId": "1",
                    "totalBudget": { "amount": "100", "currency": "USD" },
                },
            ],
            "campaignGroups": [{
                "id": GROUP,
                "name": "Winter 2027",
                "status": "ACTIVE",
                "totalBudget": { "amount": "3000", "currency": "USD" },
                "start": "2027-01-01T00:00:00Z",
                "end": "2027-03-01T00:00:00Z",
                "servingStatuses": ["RUNNABLE"],
                "test": false,
            }],
            "nextPageToken": "NEXT",
        })
    );
    assert_eq!(
        sent(&transport, 0),
        "Get adAccounts/512345678/adCampaignGroups?q=search&search=(status:(values:List(ACTIVE,PAUSED,ARCHIVED,CANCELED,DRAFT)))&pageSize=1000"
    );
    assert_eq!(
        sent(&transport, 1),
        "Get adAccounts/512345678/adCampaigns?q=search&search=(status:(values:List(ACTIVE,PAUSED)),type:(values:List(SPONSORED_UPDATES)),campaignGroup:(values:List(urn%3Ali%3AsponsoredCampaignGroup%3A615432109)),id:(values:List(urn%3Ali%3AsponsoredCampaign%3A701234567)),name:(values:List(Winter%20menu%20-%20Berlin)),test:false)&pageSize=2&pageToken=abc%3D"
    );
}

#[test]
fn campaigns_default_to_every_status_but_deleted() {
    let mut transport = ok(&[EMPTY, EMPTY]);
    let answer = answer_of(
        "listCampaigns",
        &json!({ "accountId": 512_345_678 }),
        &mut transport,
    );
    assert_eq!(
        answer,
        json!({ "accountId": ACCOUNT, "count": 0, "campaigns": [], "campaignGroups": [] })
    );
    assert_eq!(
        sent(&transport, 1),
        "Get adAccounts/512345678/adCampaigns?q=search&search=(status:(values:List(ACTIVE,PAUSED,ARCHIVED,COMPLETED,CANCELED,DRAFT)))&pageSize=100"
    );
}

#[test]
fn campaign_filters_are_checked() {
    refuses(
        "listCampaigns",
        &json!({ "campaignGroupIds": ["x"] }),
        "campaignGroupIds",
    );
    refuses(
        "listCampaigns",
        &json!({ "campaignIds": ["x"] }),
        "campaignIds",
    );
    refuses(
        "listCampaigns",
        &json!({ "limit": 0 }),
        "limit must be 1 to 1000",
    );
    refuses(
        "listCampaigns",
        &json!({ "limit": 1001 }),
        "limit must be 1 to 1000",
    );
    refuses(
        "listCampaigns",
        &json!({ "accountId": "acme" }),
        "accountId",
    );
}

#[test]
fn creatives_show_review_and_serving() {
    let body = r#"{"elements":[
        {"id":"urn:li:sponsoredCreative:801234567","name":"Stollen video","campaign":"urn:li:sponsoredCampaign:701234567","intendedStatus":"ACTIVE","isServing":false,"review":{"status":"REJECTED","rejectionReasons":["LOW_QUALITY"]},"servingHoldReasons":["UNDER_REVIEW"],"content":{"reference":"urn:li:ugcPost:7140000000000000000"},"createdAt":1799057700000,"lastModifiedAt":1799057700000,"account":"urn:li:sponsoredAccount:512345678"},
        {"id":"urn:li:sponsoredCreative:9"}
    ],"metadata":{"nextPageToken":"T2"}}"#;
    let mut transport = ok(&[body]);
    let answer = answer_of(
        "listCreatives",
        &json!({
            "accountId": ACCOUNT,
            "campaignIds": [CAMPAIGN],
            "creativeIds": [CREATIVE],
            "statuses": ["ACTIVE", "PAUSED"],
            "limit": 10,
            "pageToken": "T1",
        }),
        &mut transport,
    );
    assert_eq!(
        answer,
        json!({
            "accountId": ACCOUNT,
            "count": 2,
            "creatives": [
                {
                    "id": CREATIVE,
                    "urn": "urn:li:sponsoredCreative:801234567",
                    "name": "Stollen video",
                    "campaignId": CAMPAIGN,
                    "status": "ACTIVE",
                    "isServing": false,
                    "review": "REJECTED",
                    "rejectionReasons": ["LOW_QUALITY"],
                    "servingHoldReasons": ["UNDER_REVIEW"],
                    "content": { "reference": "urn:li:ugcPost:7140000000000000000" },
                    "createdAt": "2027-01-04T10:15:00Z",
                    "lastModifiedAt": "2027-01-04T10:15:00Z",
                },
                { "id": "9", "urn": "urn:li:sponsoredCreative:9" },
            ],
            "nextPageToken": "T2",
        })
    );
    assert_eq!(
        sent(&transport, 0),
        "Get adAccounts/512345678/creatives?q=criteria&pageSize=10&campaigns=List(urn%3Ali%3AsponsoredCampaign%3A701234567)&creatives=List(urn%3Ali%3AsponsoredCreative%3A801234567)&intendedStatuses=List(ACTIVE,PAUSED)&pageToken=T1"
    );
    assert_eq!(transport.header(0, "x-restli-method"), Some("FINDER"));
}

#[test]
fn creative_filters_are_checked() {
    refuses(
        "listCreatives",
        &json!({ "campaignIds": ["x"] }),
        "campaignIds",
    );
    refuses(
        "listCreatives",
        &json!({ "creativeIds": ["x"] }),
        "creativeIds",
    );
    refuses(
        "listCreatives",
        &json!({ "limit": 101 }),
        "limit must be 1 to 100",
    );
    let mut transport = ok(&[EMPTY]);
    answer_of(
        "listCreatives",
        &json!({ "accountId": ACCOUNT, "pageToken": "  " }),
        &mut transport,
    );
    assert_eq!(
        sent(&transport, 0),
        "Get adAccounts/512345678/creatives?q=criteria&pageSize=100"
    );
}
