// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use serde_json::json;

use super::*;

const TWO_ROLES: &str = r#"{"elements":[
    {"account":"urn:li:sponsoredAccount:512345678","role":"ACCOUNT_MANAGER"},
    {"account":"urn:li:sponsoredAccount:512345678","role":"VIEWER"},
    {"account":"urn:li:sponsoredAccount:599999999"},
    {"role":"VIEWER"}
]}"#;

#[test]
fn accounts_come_with_the_members_role_page_by_page() {
    let first = r#"{"elements":[{"id":512345678,"name":"Example Bakery Ads","currency":"USD","status":"ACTIVE","type":"BUSINESS","test":false,"servingStatuses":["RUNNABLE"],"reference":"urn:li:organization:2414183","version":{"versionTag":"4"}}],"metadata":{"nextPageToken":"a b"}}"#;
    let second = r#"{"elements":[{"id":599999999,"name":"Test","currency":"EUR"}],"metadata":{"nextPageToken":""}}"#;
    let mut transport = ok(&[TWO_ROLES, first, second]);
    let answer = answer_of(
        "listAdAccounts",
        &json!({ "statuses": ["ACTIVE", "DRAFT"], "test": false }),
        &mut transport,
    );
    assert_eq!(
        answer,
        json!({
            "count": 2,
            "accounts": [
                {
                    "id": "512345678",
                    "name": "Example Bakery Ads",
                    "currency": "USD",
                    "status": "ACTIVE",
                    "type": "BUSINESS",
                    "test": false,
                    "servingStatuses": ["RUNNABLE"],
                    "reference": "urn:li:organization:2414183",
                    "role": "ACCOUNT_MANAGER",
                },
                { "id": "599999999", "name": "Test", "currency": "EUR" },
            ],
        })
    );
    assert_eq!(
        sent(&transport, 0),
        "Get adAccountUsers?q=authenticatedUser&count=1000"
    );
    assert_eq!(
        sent(&transport, 1),
        "Get adAccounts?q=search&search=(status:(values:List(ACTIVE,DRAFT)),test:false)&pageSize=1000"
    );
    assert_eq!(
        sent(&transport, 2),
        "Get adAccounts?q=search&search=(status:(values:List(ACTIVE,DRAFT)),test:false)&pageSize=1000&pageToken=a%20b"
    );
}

#[test]
fn accounts_stop_after_ten_pages() {
    let page = r#"{"elements":[{"id":1,"name":"A"}],"metadata":{"nextPageToken":"n"}}"#;
    let mut bodies = vec![EMPTY];
    bodies.extend([page; 10]);
    let mut transport = ok(&bodies);
    let answer = answer_of("listAdAccounts", &json!({}), &mut transport);
    assert_eq!(answer["count"], 10);
    assert_eq!(sent(&transport, 1), "Get adAccounts?q=search&pageSize=1000");
}

#[test]
fn the_account_is_found_when_the_member_has_one() {
    let mut transport = ok(&[ONE_ROLE, EMPTY]);
    let answer = answer_of("listCreatives", &json!({}), &mut transport);
    assert_eq!(answer["accountId"], ACCOUNT);

    let answer = tool_error_of("listCreatives", &json!({}), &[(200, TWO_ROLES)]);
    assert_eq!(
        answer,
        "You reach 2 ad accounts: pass accountId, one of 512345678, 599999999 (listAdAccounts gives their names)"
    );
    let answer = tool_error_of("listCreatives", &json!({}), &[(200, EMPTY)]);
    assert!(answer.starts_with("You have no role on any LinkedIn ad account"));
    let answer = tool_error_of("listCreatives", &json!({}), &[(200, "{}")]);
    assert!(answer.starts_with("You have no role"), "{answer}");
}

#[test]
fn account_info_defaults_to_usd() {
    let mut transport = ok(&[r#"{"id":1}"#, EMPTY]);
    let answer = answer_of(
        "getAdAnalytics",
        &json!({ "accountId": "1", "start": "2027-01-01", "pivots": ["CREATIVE"] }),
        &mut transport,
    );
    assert_eq!(answer["currency"], "USD");
    assert_eq!(sent(&transport, 0), "Get adAccounts/1");
}
