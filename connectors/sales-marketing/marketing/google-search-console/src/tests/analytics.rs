// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

#![expect(
    clippy::unreadable_literal,
    reason = "rates are written as Google sends them"
)]

use mesher_connectors_kit::fake::{FakeSettings, FakeTransport};
use serde_json::{Value, json};

use super::{API, call, call_with, invalid_of, one_site, sites_answer, structured_of};

const QUERY: &str = "/webmasters/v3/sites/sc-domain%3Aexample.com/searchAnalytics/query";

/// The answers to a call on sc-domain:example.com, which needs no lookup.
fn on_site(body: &Value, answers: &[Value]) -> (Value, FakeTransport) {
    let texts: Vec<String> = answers.iter().map(Value::to_string).collect();
    let mut transport = FakeTransport::answering(texts.iter().map(|a| (200, a.as_str())));
    let mut body = body.clone();
    body["site"] = json!("sc-domain:example.com");
    let out = structured_of(&call("querySearchAnalytics", &body, &mut transport).unwrap());
    (out, transport)
}

#[test]
fn a_grouped_query_sends_every_option_and_adds_totals() {
    let rows = json!({
        "rows": [
            { "keys": ["shoes", "https://www.example.com/a"], "clicks": 10, "impressions": 100, "ctr": 0.1, "position": 3.25 },
            { "keys": ["boots", "https://www.example.com/b"], "clicks": 4, "impressions": 80, "ctr": 0.05, "position": 6 }
        ],
        "responseAggregationType": "byPage",
        "metadata": { "firstIncompleteDate": "2026-12-17" }
    });
    let totals =
        json!({ "rows": [{ "clicks": 30, "impressions": 900, "ctr": 0.033333, "position": 7.1 }] });
    let body = json!({
        "startDate": "2026-11-01", "endDate": "today",
        "dimensions": ["query", "page"],
        "filters": [
            { "dimension": "query", "operator": "contains", "expression": "o" },
            { "dimension": "page", "expression": "https://www.example.com/a" },
            { "dimension": "country", "values": ["usa", "can"] },
            { "dimension": "device", "operator": "equals", "values": ["MOBILE"] }
        ],
        "searchType": "googleNews", "aggregationType": "byPage", "dataState": "all",
        "scope": "generativeAi", "rowLimit": 2
    });
    let (out, transport) = on_site(&body, &[rows, totals]);
    assert_eq!(transport.sent[0].url, format!("{API}{QUERY}"));
    let shared = json!({
        "dimensionFilterGroups": [{
            "groupType": "AND",
            "filters": [
                { "dimension": "QUERY", "operator": "CONTAINS", "expression": "o" },
                { "dimension": "PAGE", "operator": "EQUALS", "expression": "https://www.example.com/a" }
            ],
            "filterLists": [
                { "dimension": "COUNTRY", "expressions": ["usa", "can"] },
                { "dimension": "DEVICE", "expressions": ["MOBILE"] }
            ]
        }],
        "type": "GOOGLE_NEWS", "aggregationType": "BY_PAGE", "dataState": "ALL", "scope": "GENERATIVE_AI"
    });
    let mut first = json!({ "startDate": "2026-11-01", "endDate": "2026-12-19", "dimensions": ["QUERY", "PAGE"], "rowLimit": 2 });
    first
        .as_object_mut()
        .unwrap()
        .extend(shared.as_object().unwrap().clone());
    assert_eq!(transport.body(0), first);
    let mut second = json!({ "startDate": "2026-11-01", "endDate": "2026-12-19" });
    second
        .as_object_mut()
        .unwrap()
        .extend(shared.as_object().unwrap().clone());
    assert_eq!(transport.body(1), second);
    assert_eq!(
        out,
        json!({
            "site": "sc-domain:example.com", "startDate": "2026-11-01", "endDate": "2026-12-19",
            "dimensions": ["query", "page"], "rowCount": 2,
            "rows": [
                { "query": "shoes", "page": "https://www.example.com/a", "clicks": 10, "impressions": 100, "ctr": 0.1, "position": 3.25 },
                { "query": "boots", "page": "https://www.example.com/b", "clicks": 4, "impressions": 80, "ctr": 0.05, "position": 6 }
            ],
            "nextStartRow": 2,
            "totals": { "clicks": 30, "impressions": 900, "ctr": 0.033333, "position": 7.1 },
            "aggregation": "byPage", "firstIncompleteDate": "2026-12-17"
        })
    );
}

#[test]
fn defaults_cover_the_last_28_days_and_no_dimensions_give_one_row() {
    let total = json!({ "rows": [{ "clicks": 5, "impressions": 50, "ctr": 0.1, "position": 2 }] });
    let (out, transport) = on_site(&json!({ "startRow": 5, "totals": true }), &[total]);
    assert_eq!(
        transport.body(0),
        json!({ "startDate": "2026-11-21", "endDate": "2026-12-18", "rowLimit": 1000, "startRow": 5 })
    );
    assert_eq!(
        out["rows"],
        json!([{ "clicks": 5, "impressions": 50, "ctr": 0.1, "position": 2 }])
    );
    assert_eq!(out.get("totals"), None);
    assert_eq!(out.get("nextStartRow"), None);
}

#[test]
fn the_hour_dimension_asks_for_hourly_data() {
    let (_, transport) = on_site(
        &json!({ "dimensions": ["hour"], "startDate": "2daysAgo", "totals": false }),
        &[json!({})],
    );
    assert_eq!(transport.body(0)["dataState"], "HOURLY_ALL");
    let (_, transport) = on_site(
        &json!({ "dimensions": ["hour"], "dataState": "hourlyAll", "totals": false }),
        &[json!({})],
    );
    assert_eq!(transport.body(0)["dataState"], "HOURLY_ALL");
}

#[test]
fn a_comparison_with_the_previous_period_joins_rows_and_totals() {
    let now = json!({ "rows": [
        { "keys": ["shoes"], "clicks": 12, "impressions": 100, "ctr": 0.12, "position": 2.4 },
        { "keys": ["boots"], "clicks": 3, "impressions": 40, "ctr": 0.075, "position": 8 }
    ] });
    let totals =
        json!({ "rows": [{ "clicks": 15, "impressions": 140, "ctr": 0.107143, "position": 4 }] });
    let before = json!({ "rows": [{ "keys": ["shoes"], "clicks": 10, "impressions": 90, "ctr": 0.111111, "position": 2.6 }] });
    let (out, transport) = on_site(
        &json!({ "dimensions": ["query"], "startDate": "2026-12-01", "endDate": "2026-12-07", "compareTo": "previousPeriod" }),
        &[now, totals, before, json!({})],
    );
    assert_eq!(
        transport.body(2),
        json!({ "startDate": "2026-11-24", "endDate": "2026-11-30", "dimensions": ["QUERY"], "rowLimit": 25000 })
    );
    assert_eq!(
        transport.body(3),
        json!({ "startDate": "2026-11-24", "endDate": "2026-11-30" })
    );
    assert_eq!(
        out["rows"][0],
        json!({ "query": "shoes", "clicks": 12, "impressions": 100, "ctr": 0.12, "position": 2.4,
                "previous": { "clicks": 10, "impressions": 90, "ctr": 0.111111, "position": 2.6 },
                "change": { "clicks": 2, "impressions": 10, "ctr": 0.008889, "position": -0.2 } })
    );
    assert_eq!(
        out["rows"][1],
        json!({ "query": "boots", "clicks": 3, "impressions": 40, "ctr": 0.075, "position": 8 })
    );
    assert_eq!(
        out["totals"],
        json!({ "clicks": 15, "impressions": 140, "ctr": 0.107143, "position": 4,
                "previous": { "clicks": 0, "impressions": 0 },
                "change": { "clicks": 15, "impressions": 140 } })
    );
    assert_eq!(
        out["comparedWith"],
        json!({ "startDate": "2026-11-24", "endDate": "2026-11-30" })
    );
}

#[test]
fn a_comparison_with_the_year_before_moves_each_date_back_a_year() {
    let (out, transport) = on_site(
        &json!({ "dimensions": ["country"], "startDate": "2024-02-29", "endDate": "2024-03-31", "compareTo": "previousYear", "totals": false }),
        &[json!({}), json!({})],
    );
    assert_eq!(transport.sent.len(), 2);
    assert_eq!(transport.body(1)["startDate"], "2023-02-28");
    assert_eq!(transport.body(1)["endDate"], "2023-03-31");
    assert_eq!(out["rows"], json!([]));
    assert_eq!(out["rowCount"], 0);
}

#[test]
fn queries_the_api_would_refuse_are_refused_before_sending() {
    let cases = [
        (
            json!({ "startDate": "last week" }),
            "startDate \"last week\" is not a date",
        ),
        (
            json!({ "endDate": "2026-02-30" }),
            "endDate \"2026-02-30\" is not a date",
        ),
        (
            json!({ "startDate": "today", "endDate": "yesterday" }),
            "startDate 2026-12-19 is after endDate 2026-12-18",
        ),
        (
            json!({ "dimensions": ["query", "page", "query"] }),
            "dimension query is given twice",
        ),
        (
            json!({ "filters": [{ "dimension": "date", "expression": "2026-12-01" }] }),
            "filters cannot use date",
        ),
        (
            json!({ "filters": [{ "dimension": "query", "values": ["a"] }] }),
            "only country and device",
        ),
        (
            json!({ "filters": [{ "dimension": "country", "operator": "contains", "values": ["a"] }] }),
            "leave operator out",
        ),
        (
            json!({ "filters": [{ "dimension": "device", "values": [] }] }),
            "values holds 1 to 1000",
        ),
        (
            json!({ "filters": [{ "dimension": "searchAppearance", "values": ["a"], "expression": "a" }] }),
            "a searchAppearance filter needs expression or values, not both",
        ),
        (
            json!({ "filters": [{ "dimension": "brandedClassification" }] }),
            "brandedClassification filter needs",
        ),
        (
            json!({ "dimensions": ["hour"], "dataState": "final" }),
            "needs dataState hourlyAll",
        ),
        (
            json!({ "dimensions": ["page"], "aggregationType": "byProperty" }),
            "cannot group or filter by page",
        ),
        (
            json!({ "filters": [{ "dimension": "page", "expression": "x" }], "aggregationType": "byProperty" }),
            "cannot group or filter by page",
        ),
        (
            json!({ "dimensions": ["date"], "compareTo": "previousPeriod" }),
            "query each period",
        ),
        (
            json!({ "dimensions": ["hour"], "compareTo": "previousYear" }),
            "query each period",
        ),
        (json!({ "rowLimit": 0 }), "rowLimit is 1 to 25000"),
        (json!({ "rowLimit": 25001 }), "rowLimit is 1 to 25000"),
    ];
    for (body, expected) in cases {
        let message = invalid_of(call(
            "querySearchAnalytics",
            &body,
            &mut FakeTransport::default(),
        ));
        assert!(message.contains(expected), "{body}: {message}");
    }
}

/// Runs a query naming `site` (or none) against the properties in
/// `sites`: the property it was sent for, or the refusal.
fn resolve(site: Option<&str>, sites: &str, settings: &FakeSettings) -> Result<String, String> {
    let mut transport = FakeTransport::answering([(200, sites), (200, "{}"), (200, "{}")]);
    let body = site.map_or_else(
        || json!({ "totals": false }),
        |s| json!({ "site": s, "totals": false }),
    );
    match call_with("querySearchAnalytics", &body, &mut transport, settings) {
        Ok(answer) => Ok(structured_of(&answer)["site"].as_str().unwrap().to_owned()),
        Err(mesher_sdk::ConnectorError::InvalidInput(message)) => Err(message),
        Err(other) => panic!("{other:?}"),
    }
}

#[test]
fn the_property_is_found_however_it_is_written() {
    let none = FakeSettings::default();
    let sites = sites_answer();
    for (given, found) in [
        ("example.com", "sc-domain:example.com"),
        ("EXAMPLE.com", "sc-domain:example.com"),
        ("https://shop.example.com", "https://shop.example.com/"),
        ("shop.example.com", "https://shop.example.com/"),
        ("www.example.org", "https://www.example.org/"),
        ("http://example.org", "https://www.example.org/"),
    ] {
        assert_eq!(
            resolve(Some(given), &sites, &none),
            Ok(found.into()),
            "{given}"
        );
    }
    assert_eq!(
        resolve(Some("https://exact.example/"), "{}", &none),
        Ok("https://exact.example/".into())
    );
    assert_eq!(
        resolve(None, &one_site(), &none),
        Ok("sc-domain:example.com".into())
    );
    let input = FakeSettings::new([("site", "shop.example.com")]);
    assert_eq!(
        resolve(None, &sites, &input),
        Ok("https://shop.example.com/".into())
    );
}

#[test]
fn a_property_that_is_missing_or_ambiguous_is_refused_with_choices() {
    let none = FakeSettings::default();
    let sites = sites_answer();
    assert_eq!(
        resolve(None, &sites, &none),
        Err("pass site as Search Console writes it: 3 match: sc-domain:example.com (SITE_OWNER), https://shop.example.com/ (SITE_FULL_USER), https://www.example.org/ (SITE_UNVERIFIED_USER)".into())
    );
    assert_eq!(
        resolve(Some("example.net"), &sites, &none),
        Err("no property matches \"example.net\": you have sc-domain:example.com (SITE_OWNER), https://shop.example.com/ (SITE_FULL_USER), https://www.example.org/ (SITE_UNVERIFIED_USER)".into())
    );
    assert_eq!(
        resolve(None, "{}", &none),
        Err("this Google account has no Search Console property: add one with manageSites".into())
    );
    let twins = json!({ "siteEntry": [
        { "siteUrl": "http://example.net/", "permissionLevel": "SITE_OWNER" },
        { "siteUrl": "https://www.example.net/", "permissionLevel": "SITE_OWNER" }
    ] })
    .to_string();
    let message = resolve(Some("example.net"), &twins, &none).unwrap_err();
    assert!(
        message.starts_with("pass site as Search Console writes it: 2 match"),
        "{message}"
    );
    let many: Vec<Value> = (0..22)
        .map(|i| json!({ "siteUrl": format!("sc-domain:s{i}.example"), "permissionLevel": "SITE_OWNER" }))
        .collect();
    let message = resolve(None, &json!({ "siteEntry": many }).to_string(), &none).unwrap_err();
    assert!(
        message.ends_with("sc-domain:s19.example (SITE_OWNER), and 2 more"),
        "{message}"
    );
}

#[test]
fn filters_of_one_kind_send_only_that_kind() {
    let (_, transport) = on_site(
        &json!({ "filters": [{ "dimension": "query", "operator": "excludingRegex", "expression": "^brand" }] }),
        &[json!({})],
    );
    assert_eq!(
        transport.body(0)["dimensionFilterGroups"],
        json!([{ "groupType": "AND", "filters": [{ "dimension": "QUERY", "operator": "EXCLUDING_REGEX", "expression": "^brand" }] }])
    );
    let (_, transport) = on_site(
        &json!({ "filters": [{ "dimension": "country", "values": ["fra"] }] }),
        &[json!({})],
    );
    assert_eq!(
        transport.body(0)["dimensionFilterGroups"],
        json!([{ "groupType": "AND", "filterLists": [{ "dimension": "COUNTRY", "expressions": ["fra"] }] }])
    );
}
