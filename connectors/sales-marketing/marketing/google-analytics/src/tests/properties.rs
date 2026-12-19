// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use super::*;

pub(crate) fn property_json(id: &str, name: &str) -> String {
    json!({
        "name": format!("properties/{id}"), "displayName": name, "timeZone": "Europe/Paris", "currencyCode": "EUR",
        "serviceLevel": "GOOGLE_ANALYTICS_STANDARD", "industryCategory": "SHOPPING", "account": "accounts/1000",
        "parent": "accounts/1000", "propertyType": "PROPERTY_TYPE_ORDINARY", "createTime": "2024-03-04T09:12:44Z"
    })
    .to_string()
}

#[test]
fn list_properties_gives_every_account_with_its_properties() {
    let summaries = summaries();
    let mut transport = FakeTransport::answering([(200, summaries.as_str())]);
    let answer = structured_of(&call("listProperties", &json!({}), &mut transport).unwrap());
    assert_eq!(
        transport.sent[0].url,
        format!("{ADMIN}/accountSummaries?pageSize=200")
    );
    assert_eq!(answer["accounts"][0]["accountId"], "1000");
    assert_eq!(
        answer["accounts"][0]["properties"][1]["propertyId"],
        "987654321"
    );
    assert_eq!(answer["accounts"][0]["properties"][1]["canEdit"], false);
    assert_eq!(
        answer["accounts"][1]["properties"][0]["displayName"],
        "Beta Blog"
    );
}

#[test]
fn list_properties_searches_names_and_ids() {
    let summaries = summaries();
    for (search, accounts, properties) in [
        ("SHOP", vec!["1000"], vec!["123456789", "987654321"]),
        ("beta", vec!["2000"], vec!["555"]),
        ("555", vec!["2000"], vec!["555"]),
        ("nothing", vec![], vec![]),
    ] {
        let mut transport = FakeTransport::answering([(200, summaries.as_str())]);
        let answer = structured_of(
            &call(
                "listProperties",
                &json!({ "search": search }),
                &mut transport,
            )
            .unwrap(),
        );
        let listed = answer["accounts"].as_array().unwrap();
        let found: Vec<&str> = listed
            .iter()
            .map(|a| a["accountId"].as_str().unwrap())
            .collect();
        assert_eq!(found, accounts, "{search}");
        let ids: Vec<&str> = listed
            .iter()
            .flat_map(|a| a["properties"].as_array().unwrap())
            .map(|p| p["propertyId"].as_str().unwrap())
            .collect();
        assert_eq!(ids, properties, "{search}");
    }
}

#[test]
fn list_properties_adds_details_for_at_most_25() {
    let summaries = summaries();
    let detail = property_json("123456789", "Acme Shop");
    let mut transport = FakeTransport::answering([
        (200, summaries.as_str()),
        (200, detail.as_str()),
        (200, detail.as_str()),
    ]);
    let body = json!({ "search": "acme shop", "details": true });
    let answer = structured_of(&call("listProperties", &body, &mut transport).unwrap());
    assert_eq!(
        transport.sent[1].url,
        format!("{ADMIN}/properties/123456789")
    );
    assert_eq!(
        transport.sent[2].url,
        format!("{ADMIN}/properties/987654321")
    );
    let first = &answer["accounts"][0]["properties"][0];
    assert_eq!(first["timeZone"], "Europe/Paris");
    assert_eq!(first["serviceLevel"], "GOOGLE_ANALYTICS_STANDARD");

    let many: Vec<Value> = (0..26)
        .map(|n| json!({ "property": format!("properties/{n}"), "displayName": format!("P{n}") }))
        .collect();
    let page = json!({ "accountSummaries": [{ "account": "accounts/1", "displayName": "A", "propertySummaries": many }] }).to_string();
    let mut answers = vec![(200, page.as_str())];
    answers.extend(std::iter::repeat_n((200, detail.as_str()), 25));
    let mut transport = FakeTransport::answering(answers);
    let answer = structured_of(
        &call(
            "listProperties",
            &json!({ "details": true }),
            &mut transport,
        )
        .unwrap(),
    );
    assert_eq!(transport.sent.len(), 26);
    assert!(
        answer["accounts"][0]["properties"][25]
            .get("timeZone")
            .is_none()
    );
}

#[test]
fn lists_follow_pages_until_none_is_left_or_the_most_pages() {
    let first = json!({ "accountSummaries": [{ "account": "accounts/1", "displayName": "A" }], "nextPageToken": "t/2" }).to_string();
    let last = json!({ "accountSummaries": [{ "account": "accounts/2", "displayName": "B" }], "nextPageToken": "" }).to_string();
    let mut transport = FakeTransport::answering([(200, first.as_str()), (200, last.as_str())]);
    let answer = structured_of(&call("listProperties", &json!({}), &mut transport).unwrap());
    assert_eq!(
        transport.sent[1].url,
        format!("{ADMIN}/accountSummaries?pageSize=200&pageToken=t%2F2")
    );
    assert_eq!(answer["accounts"].as_array().unwrap().len(), 2);

    let mut transport =
        FakeTransport::answering(std::iter::repeat_n((200, first.as_str()), wire::MAX_PAGES));
    let answer = structured_of(&call("listProperties", &json!({}), &mut transport).unwrap());
    assert_eq!(transport.sent.len(), wire::MAX_PAGES);
    assert_eq!(
        answer["accounts"].as_array().unwrap().len(),
        wire::MAX_PAGES
    );
}

/// The answers of a full `getProperty`, in order.
pub(crate) fn setup_answers() -> Vec<String> {
    vec![
        property_json("123456789", "Acme Shop"),
        json!({ "dataStreams": [
            { "name": "properties/123456789/dataStreams/4567", "type": "WEB_DATA_STREAM", "displayName": "www.acme.example",
              "webStreamData": { "measurementId": "G-1A2BCD345E", "defaultUri": "https://www.acme.example", "firebaseAppId": "1:2:web:3" } },
            { "name": "properties/123456789/dataStreams/4568", "type": "ANDROID_APP_DATA_STREAM", "displayName": "App",
              "androidAppStreamData": { "packageName": "com.acme.app", "firebaseAppId": "1:2:android:3" } },
            { "name": "properties/123456789/dataStreams/4569", "type": "IOS_APP_DATA_STREAM", "displayName": "iOS",
              "iosAppStreamData": { "bundleId": "com.acme.ios", "firebaseAppId": "1:2:ios:3" } }
        ] })
        .to_string(),
        json!({ "keyEvents": [
            { "name": "properties/123456789/keyEvents/1", "eventName": "purchase", "countingMethod": "ONCE_PER_EVENT", "custom": false, "deletable": false },
            { "name": "properties/123456789/keyEvents/2", "eventName": "sign_up", "countingMethod": "ONCE_PER_SESSION",
              "defaultValue": { "numericValue": 5, "currencyCode": "EUR" }, "custom": true, "deletable": true }
        ] })
        .to_string(),
        json!({ "customDimensions": [
            { "name": "properties/123456789/customDimensions/3001", "parameterName": "plan", "displayName": "Plan", "scope": "USER" },
            { "name": "properties/123456789/customDimensions/3003", "parameterName": "color", "displayName": "Color", "scope": "ITEM" },
            { "name": "properties/123456789/customDimensions/3004", "parameterName": "author", "displayName": "Author", "scope": "EVENT" }
        ] })
        .to_string(),
        json!({ "customMetrics": [
            { "name": "properties/123456789/customMetrics/3002", "parameterName": "points", "displayName": "Points", "scope": "EVENT", "measurementUnit": "STANDARD" }
        ] })
        .to_string(),
        json!({ "name": "properties/123456789/dataRetentionSettings", "eventDataRetention": "FOURTEEN_MONTHS",
                "userDataRetention": "FOURTEEN_MONTHS", "resetUserDataOnNewActivity": true })
        .to_string(),
        json!({ "googleAdsLinks": [{ "name": "properties/123456789/googleAdsLinks/9", "customerId": "1234567890",
                "adsPersonalizationEnabled": true, "canManageClients": false }] })
        .to_string(),
    ]
}

#[test]
fn get_property_reads_every_section() {
    let answers = setup_answers();
    let mut transport = FakeTransport::answering(answers.iter().map(|a| (200, a.as_str())));
    let body = json!({ "property": "properties/123456789" });
    let answer = structured_of(&call("getProperty", &body, &mut transport).unwrap());
    let urls: Vec<&str> = transport.sent.iter().map(|r| r.url.as_str()).collect();
    assert_eq!(
        urls,
        [
            format!("{ADMIN}/properties/123456789"),
            format!("{ADMIN}/properties/123456789/dataStreams?pageSize=200"),
            format!("{ADMIN}/properties/123456789/keyEvents?pageSize=200"),
            format!("{ADMIN}/properties/123456789/customDimensions?pageSize=200"),
            format!("{ADMIN}/properties/123456789/customMetrics?pageSize=200"),
            format!("{ADMIN}/properties/123456789/dataRetentionSettings"),
            format!("{ADMIN}/properties/123456789/googleAdsLinks?pageSize=200"),
        ]
    );
    assert_eq!(answer["propertyId"], "123456789");
    assert_eq!(answer["accountId"], "1000");
    assert_eq!(answer["timeZone"], "Europe/Paris");
    assert_eq!(
        answer["dataStreams"][0],
        json!({ "streamId": "4567", "type": "WEB_DATA_STREAM", "displayName": "www.acme.example",
                "measurementId": "G-1A2BCD345E", "defaultUri": "https://www.acme.example", "firebaseAppId": "1:2:web:3" })
    );
    assert_eq!(answer["dataStreams"][1]["packageName"], "com.acme.app");
    assert_eq!(answer["dataStreams"][2]["bundleId"], "com.acme.ios");
    assert_eq!(answer["dataStreams"][2]["firebaseAppId"], "1:2:ios:3");
    assert_eq!(
        answer["keyEvents"][1],
        json!({ "eventName": "sign_up", "countingMethod": "ONCE_PER_SESSION",
                "defaultValue": 5, "currencyCode": "EUR", "custom": true, "deletable": true })
    );
    assert_eq!(answer["customDimensions"][0]["apiName"], "customUser:plan");
    assert_eq!(answer["customDimensions"][0]["id"], "3001");
    assert_eq!(answer["customDimensions"][1]["apiName"], "customItem:color");
    assert_eq!(
        answer["customDimensions"][2]["apiName"],
        "customEvent:author"
    );
    assert_eq!(answer["customMetrics"][0]["apiName"], "customEvent:points");
    assert_eq!(answer["customMetrics"][0]["measurementUnit"], "STANDARD");
    assert_eq!(
        answer["dataRetention"]["eventDataRetention"],
        "FOURTEEN_MONTHS"
    );
    assert_eq!(
        answer["googleAdsLinks"][0],
        json!({ "customerId": "1234567890", "adsPersonalizationEnabled": true, "canManageClients": false })
    );
}

#[test]
fn get_property_reads_only_the_sections_asked_for() {
    let answers = setup_answers();
    let mut transport =
        FakeTransport::answering([(200, answers[0].as_str()), (200, answers[2].as_str())]);
    let body = json!({ "property": "123456789", "include": ["keyEvents"] });
    let answer = structured_of(&call("getProperty", &body, &mut transport).unwrap());
    assert_eq!(transport.sent.len(), 2);
    assert!(answer.get("dataStreams").is_none());
    assert_eq!(answer["keyEvents"][0]["eventName"], "purchase");
}

#[test]
fn a_property_is_found_by_name_or_is_the_only_one() {
    let summaries = summaries();
    let detail = property_json("123456789", "Acme Shop");
    for (property, id) in [
        ("acme shop", "123456789"),
        ("Staging", "987654321"),
        ("Beta", "555"),
    ] {
        let mut transport =
            FakeTransport::answering([(200, summaries.as_str()), (200, detail.as_str())]);
        let body = json!({ "property": property, "include": [] });
        call("getProperty", &body, &mut transport).unwrap();
        assert_eq!(
            transport.sent[1].url,
            format!("{ADMIN}/properties/{id}"),
            "{property}"
        );
    }
    let only = json!({ "accountSummaries": [{ "account": "accounts/1", "displayName": "A",
        "propertySummaries": [{ "property": "properties/77", "displayName": "Only" }] }] })
    .to_string();
    let mut transport = FakeTransport::answering([(200, only.as_str()), (200, detail.as_str())]);
    call(
        "getProperty",
        &json!({ "property": " ", "include": [] }),
        &mut transport,
    )
    .unwrap();
    assert_eq!(transport.sent[1].url, format!("{ADMIN}/properties/77"));
}

#[test]
fn an_unclear_property_lists_the_choices() {
    let summaries = summaries();
    let cases = [
        (
            json!({}),
            "pass property, an id or a name: 3 match: 123456789 (Acme Shop, account Acme), 987654321 (Acme Shop (staging), account Acme), 555 (Beta Blog, account Beta)",
        ),
        (
            json!({ "property": "shop" }),
            "pass property, an id or a name: 2 match: 123456789 (Acme Shop, account Acme), 987654321 (Acme Shop (staging), account Acme)",
        ),
        (
            json!({ "property": "Gamma" }),
            "no property is named \"Gamma\": you reach 123456789 (Acme Shop, account Acme), 987654321 (Acme Shop (staging), account Acme), 555 (Beta Blog, account Beta)",
        ),
    ];
    for (body, message) in cases {
        let mut transport = FakeTransport::answering([(200, summaries.as_str())]);
        assert_eq!(
            invalid_of(call("getProperty", &body, &mut transport)),
            message
        );
    }
    let mut transport = FakeTransport::answering([(200, "{}")]);
    assert_eq!(
        invalid_of(call("getProperty", &json!({}), &mut transport)),
        "this Google account reaches no Google Analytics 4 property"
    );
    let many: Vec<Value> = (0..22)
        .map(|n| json!({ "property": format!("properties/{n}"), "displayName": "Same" }))
        .collect();
    let page = json!({ "accountSummaries": [{ "account": "accounts/1", "displayName": "A", "propertySummaries": many }] }).to_string();
    let mut transport = FakeTransport::answering([(200, page.as_str())]);
    let message = invalid_of(call(
        "getProperty",
        &json!({ "property": "same" }),
        &mut transport,
    ));
    assert!(
        message.starts_with("pass property, an id or a name: 22 match: 0 (Same, account A)"),
        "{message}"
    );
    assert!(
        message.ends_with("19 (Same, account A), and 2 more"),
        "{message}"
    );
}
