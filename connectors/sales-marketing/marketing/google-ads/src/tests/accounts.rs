// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use mesher_connectors_kit::fake::FakeTransport;
use mesher_sdk::http::{HttpError, Method};
use serde_json::json;

use super::{BASE, call, page, structured_of};

fn client(id: &str, name: &str, level: &str, manager: bool) -> serde_json::Value {
    json!({ "customerClient": {
        "resourceName": format!("customers/9876543210/customerClients/{id}"),
        "id": id, "descriptiveName": name, "currencyCode": "EUR", "timeZone": "Europe/Berlin",
        "manager": manager, "status": "ENABLED", "level": level
    } })
}

#[test]
fn lists_direct_accounts_then_the_clients_below_managers() {
    let accessible = r#"{"resourceNames":["customers/9876543210","customers/1234567890","customers/5555555555"]}"#;
    let manager = page(&json!([
        client("2222222222", "Acme Boots", "1", false),
        client("9876543210", "Acme Agency MCC", "0", true),
        client("1234567890", "Acme Shoes", "1", false),
    ]));
    let own = page(&json!([client("1234567890", "Acme Shoes", "0", false)]));
    let cancelled = r#"{"error":{"code":403,"message":"The caller does not have permission","status":"PERMISSION_DENIED",
        "details":[{"errors":[{"errorCode":{"authorizationError":"CUSTOMER_NOT_ENABLED"},"message":"The customer account can't be accessed because it is not yet enabled or has been deactivated."}]}]}}"#;
    let mut transport = FakeTransport::answering([
        (200, accessible),
        (200, manager.as_str()),
        (200, own.as_str()),
        (403, cancelled),
    ]);
    let answer = call("listAccounts", &json!({}), &mut transport).unwrap();

    assert_eq!(transport.sent[0].method, Method::Get);
    assert_eq!(
        transport.sent[0].url,
        format!("{BASE}/customers:listAccessibleCustomers")
    );
    assert_eq!(transport.header(0, "login-customer-id"), None);
    assert_eq!(
        transport.sent[1].url,
        format!("{BASE}/customers/9876543210/googleAds:search")
    );
    assert_eq!(transport.header(1, "login-customer-id"), Some("9876543210"));
    assert_eq!(transport.header(2, "login-customer-id"), Some("1234567890"));
    let query = transport.body(1)["query"].as_str().unwrap().to_owned();
    assert!(query.starts_with("SELECT customer_client.id, "), "{query}");
    assert!(
        query.ends_with("FROM customer_client WHERE customer_client.level <= 1"),
        "{query}"
    );
    assert_eq!(
        structured_of(&answer),
        json!({ "accounts": [
            { "customerId": "9876543210", "descriptiveName": "Acme Agency MCC", "currencyCode": "EUR", "timeZone": "Europe/Berlin",
              "manager": true, "testAccount": false, "status": "ENABLED", "level": 0 },
            { "customerId": "1234567890", "descriptiveName": "Acme Shoes", "currencyCode": "EUR", "timeZone": "Europe/Berlin",
              "manager": false, "testAccount": false, "status": "ENABLED", "level": 0 },
            { "customerId": "5555555555",
              "error": "Google Ads answered 403: The customer account can't be accessed because it is not yet enabled or has been deactivated. (authorizationError.CUSTOMER_NOT_ENABLED)" },
            { "customerId": "2222222222", "descriptiveName": "Acme Boots", "currencyCode": "EUR", "timeZone": "Europe/Berlin",
              "manager": false, "testAccount": false, "status": "ENABLED", "level": 1, "loginCustomerId": "9876543210" }
        ] })
    );
}

#[test]
fn describes_at_most_fifty_accounts_and_lists_the_rest_by_id() {
    let names: Vec<String> = (0..51).map(|n| format!("customers/{}", 1000 + n)).collect();
    let accessible = json!({ "resourceNames": names }).to_string();
    let row = page(&json!([{ "customerClient": { "id": "1", "hidden": true } }]));
    let mut answers = vec![(200, accessible.as_str())];
    answers.extend(std::iter::repeat_n((200, row.as_str()), 50));
    let mut transport = FakeTransport::answering(answers);
    let answer = call("listAccounts", &json!({ "depth": 0 }), &mut transport).unwrap();

    assert_eq!(transport.sent.len(), 51);
    assert!(
        transport.body(1)["query"]
            .as_str()
            .unwrap()
            .ends_with("<= 0")
    );
    let accounts = structured_of(&answer)["accounts"].clone();
    assert_eq!(
        accounts[0],
        json!({ "customerId": "1000", "manager": false, "testAccount": false, "hidden": true, "level": 0 })
    );
    assert_eq!(accounts[50], json!({ "customerId": "1050" }));
}

#[test]
fn a_lost_connection_while_describing_fails_the_call() {
    let mut transport = FakeTransport::new([
        Ok(mesher_connectors_kit::fake::response(
            200,
            r#"{"resourceNames":["customers/1"]}"#,
        )),
        Err(HttpError::Transport("reset".into())),
    ]);
    assert!(call("listAccounts", &json!({}), &mut transport).is_err());
}

#[test]
fn no_accessible_account_lists_none() {
    let mut transport = FakeTransport::answering([(200, "{}")]);
    let answer = call("listAccounts", &json!({ "depth": 99 }), &mut transport).unwrap();
    assert_eq!(structured_of(&answer), json!({ "accounts": [] }));
}
