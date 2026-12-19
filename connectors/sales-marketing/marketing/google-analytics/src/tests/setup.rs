// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use super::properties::property_json;
use super::*;

fn web_stream(id: &str, name: &str, url: &str) -> String {
    json!({ "name": format!("properties/555000111/dataStreams/{id}"), "type": "WEB_DATA_STREAM", "displayName": name,
            "webStreamData": { "measurementId": "G-9Z8YXW765V", "defaultUri": url }, "createTime": "2026-12-19T06:00:01Z" })
    .to_string()
}

#[test]
fn create_property_makes_the_property_and_its_web_stream() {
    let created = property_json("555000111", "Acme Blog");
    let stream = web_stream("7788", "blog.acme.example", "https://blog.acme.example/");
    let mut transport = FakeTransport::answering([(200, created.as_str()), (200, stream.as_str())]);
    let body = json!({ "account": "accounts/1000", "displayName": "Acme Blog", "timeZone": "Europe/Paris", "currencyCode": "EUR",
                       "industryCategory": "SHOPPING", "websiteUrl": "https://blog.acme.example/" });
    let answer = structured_of(&call("createProperty", &body, &mut transport).unwrap());
    assert_eq!(transport.sent[0].url, format!("{ADMIN}/properties"));
    assert_eq!(transport.sent[0].method, Method::Post);
    assert_eq!(
        transport.body(0),
        json!({ "parent": "accounts/1000", "displayName": "Acme Blog", "timeZone": "Europe/Paris", "currencyCode": "EUR", "industryCategory": "SHOPPING" })
    );
    assert_eq!(
        transport.sent[1].url,
        format!("{ADMIN}/properties/555000111/dataStreams")
    );
    assert_eq!(
        transport.body(1),
        json!({ "type": "WEB_DATA_STREAM", "displayName": "blog.acme.example", "webStreamData": { "defaultUri": "https://blog.acme.example/" } })
    );
    assert_eq!(answer["propertyId"], "555000111");
    assert_eq!(answer["accountId"], "1000");
    assert_eq!(answer["dataStream"]["measurementId"], "G-9Z8YXW765V");
    assert_eq!(answer["dataStream"]["streamId"], "7788");
}

#[test]
fn create_property_finds_the_account_by_name_or_takes_the_only_one() {
    let summaries = summaries();
    let created = property_json("1", "New");
    let mut transport =
        FakeTransport::answering([(200, summaries.as_str()), (200, created.as_str())]);
    let body = json!({ "account": "beta", "displayName": "New", "timeZone": "UTC" });
    let answer = structured_of(&call("createProperty", &body, &mut transport).unwrap());
    assert_eq!(transport.body(1)["parent"], "accounts/2000");
    assert!(answer.get("dataStream").is_none());
    let only = json!({ "accountSummaries": [{ "account": "accounts/9", "displayName": "Solo" }] })
        .to_string();
    let mut transport = FakeTransport::answering([(200, only.as_str()), (200, created.as_str())]);
    call(
        "createProperty",
        &json!({ "displayName": "New", "timeZone": "UTC" }),
        &mut transport,
    )
    .unwrap();
    assert_eq!(transport.body(1)["parent"], "accounts/9");
}

#[test]
fn an_unclear_account_lists_the_choices() {
    let summaries = summaries();
    for body in [
        json!({ "displayName": "New", "timeZone": "UTC" }),
        json!({ "account": "Gamma", "displayName": "New", "timeZone": "UTC" }),
    ] {
        let mut transport = FakeTransport::answering([(200, summaries.as_str())]);
        assert_eq!(
            invalid_of(call("createProperty", &body, &mut transport)),
            "pass account, an id or a name: you reach 1000 (Acme), 2000 (Beta)"
        );
    }
    let mut transport = FakeTransport::answering([(200, "{}")]);
    let body = json!({ "displayName": "New", "timeZone": "UTC" });
    assert_eq!(
        invalid_of(call("createProperty", &body, &mut transport)),
        "this Google account reaches no Google Analytics account"
    );
}

#[test]
fn a_refused_stream_leaves_the_new_property() {
    let created = property_json("555000111", "Acme Blog");
    let refused = refusal(400, "Invalid default URI.");
    let mut transport =
        FakeTransport::answering([(200, created.as_str()), (400, refused.as_str())]);
    let body = json!({ "account": "1000", "displayName": "Acme Blog", "timeZone": "UTC", "websiteUrl": "http://x.example", "streamName": "Blog" });
    let answer = structured_of(&call("createProperty", &body, &mut transport).unwrap());
    assert_eq!(transport.body(1)["displayName"], "Blog");
    assert_eq!(answer["propertyId"], "555000111");
    assert_eq!(
        answer["streamError"],
        "Google Analytics answered 400: Invalid default URI."
    );
}

#[test]
fn a_property_the_api_would_refuse_is_refused_first() {
    let long = "x".repeat(101);
    for (body, message) in [
        (
            json!({ "displayName": "", "timeZone": "UTC" }),
            "displayName must hold 1 to 100 characters",
        ),
        (
            json!({ "displayName": long, "timeZone": "UTC" }),
            "displayName must hold 1 to 100 characters",
        ),
        (
            json!({ "displayName": "A", "timeZone": "" }),
            "timeZone must hold 1 to 64 characters",
        ),
        (
            json!({ "displayName": "A", "timeZone": "UTC", "websiteUrl": "ftp://x" }),
            "websiteUrl \"ftp://x\" is not a website address: give one such as https://www.example.com",
        ),
        (
            json!({ "displayName": "A", "timeZone": "UTC", "websiteUrl": "https://" }),
            "websiteUrl \"https://\" is not a website address: give one such as https://www.example.com",
        ),
        (
            json!({ "displayName": "A", "timeZone": "UTC", "websiteUrl": "https://a b" }),
            "websiteUrl \"https://a b\" is not a website address: give one such as https://www.example.com",
        ),
        (
            json!({ "displayName": "A", "timeZone": "UTC", "streamName": "S" }),
            "streamName needs websiteUrl",
        ),
        (
            json!({ "displayName": "A", "timeZone": "UTC", "websiteUrl": "https://a", "streamName": "" }),
            "stream name must hold 1 to 255 characters",
        ),
    ] {
        assert_eq!(
            invalid_of(call("createProperty", &body, &mut FakeTransport::default())),
            message,
            "{body}"
        );
    }
}

#[test]
fn update_property_patches_settings_and_retention_and_adds_a_stream() {
    let changed = property_json("123456789", "Acme Shop (EU)");
    let retention = json!({ "eventDataRetention": "FOURTEEN_MONTHS", "userDataRetention": "TWO_MONTHS", "resetUserDataOnNewActivity": false }).to_string();
    let stream = web_stream("4590", "Shop", "https://shop.acme.example");
    let mut transport = FakeTransport::answering([
        (200, changed.as_str()),
        (200, retention.as_str()),
        (200, stream.as_str()),
    ]);
    let body = json!({ "property": "123456789", "displayName": "Acme Shop (EU)", "timeZone": "Europe/Berlin", "currencyCode": "EUR",
                       "industryCategory": "SHOPPING", "eventDataRetention": "FOURTEEN_MONTHS", "userDataRetention": "TWO_MONTHS",
                       "resetUserDataOnNewActivity": false, "addWebStream": { "url": "https://shop.acme.example", "name": "Shop" } });
    let answer = structured_of(&call("updateProperty", &body, &mut transport).unwrap());
    assert_eq!(transport.sent[0].method, Method::Patch);
    assert_eq!(
        transport.sent[0].url,
        format!(
            "{ADMIN}/properties/123456789?updateMask=display_name%2Ctime_zone%2Ccurrency_code%2Cindustry_category"
        )
    );
    assert_eq!(
        transport.body(0),
        json!({ "displayName": "Acme Shop (EU)", "timeZone": "Europe/Berlin", "currencyCode": "EUR", "industryCategory": "SHOPPING" })
    );
    assert_eq!(
        transport.sent[1].url,
        format!(
            "{ADMIN}/properties/123456789/dataRetentionSettings?updateMask=event_data_retention%2Cuser_data_retention%2Creset_user_data_on_new_activity"
        )
    );
    assert_eq!(
        transport.body(1),
        json!({ "eventDataRetention": "FOURTEEN_MONTHS", "userDataRetention": "TWO_MONTHS", "resetUserDataOnNewActivity": false })
    );
    assert_eq!(
        transport.sent[2].url,
        format!("{ADMIN}/properties/123456789/dataStreams")
    );
    assert_eq!(answer["property"]["displayName"], "Acme Shop (EU)");
    assert_eq!(answer["dataRetention"]["userDataRetention"], "TWO_MONTHS");
    assert_eq!(answer["dataStream"]["displayName"], "Shop");
}

#[test]
fn update_property_changes_only_what_is_given() {
    let retention = json!({ "eventDataRetention": "FIFTY_MONTHS" }).to_string();
    let refused = refusal(400, "Invalid default URI.");
    for (body, url) in [
        (
            json!({ "property": "1", "eventDataRetention": "FIFTY_MONTHS" }),
            "dataRetentionSettings?updateMask=event_data_retention",
        ),
        (
            json!({ "property": "1", "userDataRetention": "TWENTY_SIX_MONTHS" }),
            "dataRetentionSettings?updateMask=user_data_retention",
        ),
        (
            json!({ "property": "1", "eventDataRetention": "THIRTY_EIGHT_MONTHS" }),
            "dataRetentionSettings?updateMask=event_data_retention",
        ),
    ] {
        let mut transport = FakeTransport::answering([(200, retention.as_str())]);
        let answer = structured_of(&call("updateProperty", &body, &mut transport).unwrap());
        assert_eq!(transport.sent[0].url, format!("{ADMIN}/properties/1/{url}"));
        assert!(answer.get("property").is_none());
    }
    let mut transport = FakeTransport::answering([(400, refused.as_str())]);
    let body =
        json!({ "property": "1", "addWebStream": { "url": "https://www.acme.example/shop?x=1" } });
    let answer = structured_of(&call("updateProperty", &body, &mut transport).unwrap());
    assert_eq!(transport.body(0)["displayName"], "www.acme.example");
    assert_eq!(
        answer,
        json!({ "propertyId": "1", "streamError": "Google Analytics answered 400: Invalid default URI." })
    );
}

#[test]
fn an_update_the_api_would_refuse_is_refused_first() {
    for (body, message) in [
        (
            json!({ "property": "1" }),
            "nothing to change: give a setting, a data retention or addWebStream",
        ),
        (
            json!({ "property": "1", "displayName": "" }),
            "displayName must hold 1 to 100 characters",
        ),
        (
            json!({ "property": "1", "addWebStream": { "url": "www.acme.example" } }),
            "websiteUrl \"www.acme.example\" is not a website address: give one such as https://www.example.com",
        ),
    ] {
        assert_eq!(
            invalid_of(call("updateProperty", &body, &mut FakeTransport::default())),
            message
        );
    }
    let message = invalid_of(call(
        "updateProperty",
        &json!({ "property": "1", "eventDataRetention": "ONE_MONTH" }),
        &mut FakeTransport::default(),
    ));
    assert!(message.contains("unknown variant `ONE_MONTH`"), "{message}");
}
