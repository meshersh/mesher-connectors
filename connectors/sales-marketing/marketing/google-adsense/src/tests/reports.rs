// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use mesher_connectors_kit::fake::FakeTransport;
use serde_json::{Value, json};

use super::{ACCOUNT, API, answer_of, call, invalid_of, refused};

/// The account by its publisher ID, so no lookup is sent.
const PUB: &str = "pub-1234567890123456";

/// The URL of an ad hoc report with `query`.
fn generate(query: &str) -> String {
    format!("{API}/{ACCOUNT}/reports:generate?{query}")
}

/// A report by country, 19 November to 18 December 2026: Germany and
/// France, with totals and averages.
pub(crate) fn report_answer() -> String {
    report(
        &[("Germany", "140.22", "50"), ("France", "10.5", "7")],
        (11, 19),
        (12, 18),
    )
}

/// A report by country of `rows` as `(country, earnings, clicks)`, from
/// and to a `(month, day)` of 2026.
fn report(rows: &[(&str, &str, &str)], start: (i64, i64), end: (i64, i64)) -> String {
    let rows: Vec<Value> = rows
        .iter()
        .map(|(country, earnings, clicks)| {
            json!({ "cells": [{ "value": country }, { "value": earnings }, { "value": clicks }] })
        })
        .collect();
    json!({
        "headers": [
            { "name": "COUNTRY_NAME", "type": "DIMENSION" },
            { "name": "ESTIMATED_EARNINGS", "type": "METRIC_CURRENCY", "currencyCode": "EUR" },
            { "name": "CLICKS", "type": "METRIC_TALLY" }
        ],
        "rows": rows,
        "totals": { "cells": [{}, { "value": "150.72" }, { "value": "57" }] },
        "averages": { "cells": [{}, { "value": "75.36" }, { "value": "28.5" }] },
        "totalMatchedRows": "2",
        "startDate": { "year": 2026, "month": start.0, "day": start.1 },
        "endDate": { "year": 2026, "month": end.0, "day": end.1 }
    })
    .to_string()
}

/// The URL `runReport` sends for `body`.
fn url_of(body: &Value) -> String {
    let (_, transport) = answer_of("runReport", body, &["{}".into()]);
    transport.sent[0].url.clone()
}

const DEFAULT_METRICS: &str = "metrics=ESTIMATED_EARNINGS&metrics=PAGE_VIEWS&metrics=PAGE_VIEWS_RPM&metrics=IMPRESSIONS&metrics=IMPRESSIONS_RPM&metrics=CLICKS&metrics=COST_PER_CLICK";

#[test]
fn a_report_defaults_to_the_last_30_days_of_the_home_page_metrics() {
    assert_eq!(
        url_of(&json!({ "account": PUB })),
        generate(&format!(
            "dateRange=LAST_30_DAYS&{DEFAULT_METRICS}&limit=1000"
        ))
    );
    assert_eq!(
        url_of(&json!({ "account": PUB, "metrics": [], "orderBy": [] })),
        generate(&format!(
            "dateRange=LAST_30_DAYS&{DEFAULT_METRICS}&limit=1000"
        ))
    );
}

#[test]
fn a_report_sends_dates_filters_order_and_options() {
    let body = json!({
        "account": PUB,
        "startDate": "2026-11-01",
        "endDate": "yesterday",
        "metrics": ["estimated_earnings", "CLICKS", "CLICKS"],
        "dimensions": ["COUNTRY_CODE", "AD_UNIT_NAME"],
        "filters": [
            { "dimension": "country_code", "values": ["US", "G,B\\"] },
            { "dimension": "AD_UNIT_NAME", "operator": "contains", "values": ["side"] }
        ],
        "orderBy": ["-clicks", "AD_UNIT_NAME"],
        "limit": 20,
        "currencyCode": "eur",
        "languageCode": "de",
        "reportingTimeZone": "GOOGLE_TIME_ZONE"
    });
    assert_eq!(
        url_of(&body),
        generate(concat!(
            "dateRange=CUSTOM&startDate.year=2026&startDate.month=11&startDate.day=1",
            "&endDate.year=2026&endDate.month=12&endDate.day=18",
            "&currencyCode=EUR&languageCode=de&reportingTimeZone=GOOGLE_TIME_ZONE",
            "&metrics=ESTIMATED_EARNINGS&metrics=CLICKS",
            "&dimensions=COUNTRY_CODE&dimensions=AD_UNIT_NAME",
            "&filters=COUNTRY_CODE%3D%3DUS%2CCOUNTRY_CODE%3D%3DG%5C%2CB%5C%5C",
            "&filters=AD_UNIT_NAME%3D%40side",
            "&orderBy=-CLICKS&orderBy=%2BAD_UNIT_NAME&limit=20"
        ))
    );
    let zone = url_of(
        &json!({ "account": PUB, "reportingTimeZone": "ACCOUNT_TIME_ZONE", "dimensions": ["MONTH"] }),
    );
    assert!(
        zone.contains("reportingTimeZone=ACCOUNT_TIME_ZONE"),
        "{zone}"
    );
    assert!(zone.contains("&orderBy=%2BMONTH&"), "{zone}");
    let by_site = url_of(
        &json!({ "account": PUB, "dimensions": ["OWNED_SITE_DOMAIN_NAME"], "metrics": ["CLICKS"] }),
    );
    assert!(
        by_site.ends_with("&orderBy=-CLICKS&limit=1000"),
        "{by_site}"
    );
}

#[test]
fn presets_go_to_the_api_or_become_dates() {
    for (preset, query) in [
        ("TODAY", "dateRange=TODAY"),
        ("YESTERDAY", "dateRange=YESTERDAY"),
        ("LAST_7_DAYS", "dateRange=LAST_7_DAYS"),
        ("MONTH_TO_DATE", "dateRange=MONTH_TO_DATE"),
        ("YEAR_TO_DATE", "dateRange=YEAR_TO_DATE"),
        (
            "LAST_90_DAYS",
            "dateRange=CUSTOM&startDate.year=2026&startDate.month=9&startDate.day=20&endDate.year=2026&endDate.month=12&endDate.day=18",
        ),
        (
            "LAST_MONTH",
            "dateRange=CUSTOM&startDate.year=2026&startDate.month=11&startDate.day=1&endDate.year=2026&endDate.month=11&endDate.day=30",
        ),
        (
            "LAST_YEAR",
            "dateRange=CUSTOM&startDate.year=2025&startDate.month=1&startDate.day=1&endDate.year=2025&endDate.month=12&endDate.day=31",
        ),
    ] {
        let url = url_of(&json!({ "account": PUB, "dateRange": preset, "metrics": ["CLICKS"] }));
        assert_eq!(
            url,
            generate(&format!("{query}&metrics=CLICKS&limit=1000")),
            "{preset}"
        );
    }
}

#[test]
fn input_the_api_would_refuse_is_refused() {
    let cases = [
        (
            json!({ "dateRange": "TODAY", "startDate": "today" }),
            "not both",
        ),
        (
            json!({ "dateRange": "TODAY", "endDate": "today" }),
            "not both",
        ),
        (
            json!({ "startDate": "today" }),
            "give both startDate and endDate",
        ),
        (
            json!({ "endDate": "today" }),
            "give both startDate and endDate",
        ),
        (
            json!({ "startDate": "today", "endDate": "yesterday" }),
            "is after endDate",
        ),
        (
            json!({ "startDate": "soon", "endDate": "today" }),
            "startDate \"soon\" is not a date",
        ),
        (
            json!({ "startDate": "today", "endDate": "later" }),
            "endDate \"later\" is not a date",
        ),
        (
            json!({ "metrics": ["MONEY"] }),
            "\"MONEY\" is not one of the API's metrics",
        ),
        (
            json!({ "dimensions": ["CITY"] }),
            "\"CITY\" is not one of the API's dimensions",
        ),
        (
            json!({ "filters": [{ "dimension": "DATE", "values": ["x"] }] }),
            "DATE cannot be filtered",
        ),
        (
            json!({ "filters": [{ "dimension": "COUNTRY_CODE", "values": [] }] }),
            "has no values",
        ),
        (
            json!({ "filters": [{ "dimension": "NOPE", "values": ["x"] }] }),
            "\"NOPE\" is not one",
        ),
        (
            json!({ "orderBy": ["-PAGE_URL"] }),
            "orderBy \"-PAGE_URL\" is not one",
        ),
        (json!({ "limit": 0 }), "limit is 1 to 100000"),
        (json!({ "limit": 100_001 }), "limit is 1 to 100000"),
        (
            json!({ "dimensions": ["WEEK"], "compareTo": "previousYear" }),
            "compareTo cannot be used with WEEK",
        ),
        (json!({ "dateRange": "NEXT_WEEK" }), "NEXT_WEEK"),
    ];
    for (body, expected) in cases {
        let message = refused("runReport", &body);
        assert!(message.contains(expected), "{body}: {message}");
    }
}

#[test]
fn rows_become_objects_with_numbers() {
    let mut answer: Value = serde_json::from_str(&report_answer()).unwrap();
    answer["rows"][1]["cells"]
        .as_array_mut()
        .unwrap()
        .push(json!({ "value": "extra" }));
    answer["rows"][1]["cells"][1] = json!({ "value": "NaN" });
    answer["warnings"] = json!(["Some data is estimated."]);
    answer["totalMatchedRows"] = json!("5");
    let (out, _) = answer_of(
        "runReport",
        &json!({ "account": PUB, "dimensions": ["COUNTRY_NAME"], "metrics": ["ESTIMATED_EARNINGS", "CLICKS"] }),
        &[answer.to_string()],
    );
    assert_eq!(
        out,
        json!({
            "startDate": "2026-11-19",
            "endDate": "2026-12-18",
            "headers": [
                { "name": "COUNTRY_NAME", "type": "DIMENSION" },
                { "name": "ESTIMATED_EARNINGS", "type": "METRIC_CURRENCY", "currencyCode": "EUR" },
                { "name": "CLICKS", "type": "METRIC_TALLY" }
            ],
            "rows": [
                { "COUNTRY_NAME": "Germany", "ESTIMATED_EARNINGS": 140.22, "CLICKS": 50 },
                { "COUNTRY_NAME": "France", "ESTIMATED_EARNINGS": "NaN", "CLICKS": 7 }
            ],
            "totals": { "ESTIMATED_EARNINGS": 150.72, "CLICKS": 57 },
            "averages": { "ESTIMATED_EARNINGS": 75.36, "CLICKS": 28.5 },
            "totalMatchedRows": 5,
            "truncated": true,
            "warnings": ["Some data is estimated."],
            "account": ACCOUNT
        })
    );
    let bare = json!({ "headers": [{ "name": "CLICKS", "type": "METRIC_TALLY" }], "rows": [{ "cells": [{ "value": 3 }, {}] }] });
    let (out, _) = answer_of("runReport", &json!({ "account": PUB }), &[bare.to_string()]);
    assert_eq!(out["rows"], json!([{ "CLICKS": 3 }]));
    assert_eq!(out["totalMatchedRows"], 1);
    assert_eq!(out["truncated"], false);
    assert!(out.get("totals").is_none() && out.get("startDate").is_none());
}

/// Runs a comparison of `before` with the report answer and gives the
/// structured answer and the second URL.
fn compared(body: &Value, first: &str, before: &str) -> (Value, String) {
    let (out, transport) = answer_of("runReport", body, &[first.into(), before.into()]);
    (out, transport.sent[1].url.clone())
}

#[test]
fn comparisons_add_previous_and_change() {
    let body = json!({ "account": PUB, "dimensions": ["COUNTRY_NAME"], "metrics": ["ESTIMATED_EARNINGS", "CLICKS"], "compareTo": "previousPeriod" });
    let before = report(
        &[("Germany", "100", "60"), ("Spain", "1", "1")],
        (10, 20),
        (11, 18),
    );
    let (out, url) = compared(&body, &report_answer(), &before);
    assert!(
        url.contains("dateRange=CUSTOM&startDate.year=2026&startDate.month=10&startDate.day=20&endDate.year=2026&endDate.month=11&endDate.day=18&"),
        "{url}"
    );
    assert_eq!(
        out["comparedWith"],
        json!({ "startDate": "2026-10-20", "endDate": "2026-11-18" })
    );
    assert_eq!(
        out["rows"][0],
        json!({
            "COUNTRY_NAME": "Germany",
            "ESTIMATED_EARNINGS": 140.22,
            "CLICKS": 50,
            "previous": { "ESTIMATED_EARNINGS": 100, "CLICKS": 60 },
            "change": { "ESTIMATED_EARNINGS": 40.22, "CLICKS": -10 }
        })
    );
    assert!(
        out["rows"][1].get("previous").is_none(),
        "France had no data"
    );
    assert_eq!(
        out["totals"]["change"],
        json!({ "ESTIMATED_EARNINGS": 0.0, "CLICKS": 0 })
    );
    let year =
        json!({ "account": PUB, "dimensions": ["COUNTRY_NAME"], "compareTo": "previousYear" });
    let (_, url) = compared(&year, &report_answer(), "{}");
    assert!(url.contains("startDate.year=2025&startDate.month=11&startDate.day=19&endDate.year=2025&endDate.month=12&endDate.day=18&"), "{url}");
    let month = report(&[], (11, 1), (11, 30));
    let (_, url) = compared(&body, &month, "{}");
    assert!(
        url.contains(
            "startDate.month=10&startDate.day=1&endDate.year=2026&endDate.month=10&endDate.day=31&"
        ),
        "{url}"
    );
}

#[test]
fn changes_are_left_out_where_they_cannot_be_worked_out() {
    let body = json!({ "account": PUB, "compareTo": "previousPeriod" });
    let now = json!({ "headers": [{ "name": "A", "type": "METRIC_DECIMAL" }, { "name": "B", "type": "METRIC_DECIMAL" }, { "name": "C", "type": "METRIC_DECIMAL" }],
        "rows": [{ "cells": [{ "value": "1.7976931348623157e308" }, { "value": "x" }, { "value": "2.5" }] }],
        "startDate": { "year": 2026, "month": 12, "day": 1 }, "endDate": { "year": 2026, "month": 12, "day": 7 } });
    let before = json!({ "headers": [{ "name": "A", "type": "METRIC_DECIMAL" }, { "name": "B", "type": "METRIC_DECIMAL" }, { "name": "C", "type": "METRIC_DECIMAL" }],
        "rows": [{ "cells": [{ "value": "-1.7976931348623157e308" }, { "value": "1" }, { "value": "y" }] }] });
    let (out, url) = compared(&body, &now.to_string(), &before.to_string());
    assert!(
        url.contains("startDate.month=11&startDate.day=24&"),
        "{url}"
    );
    assert_eq!(out["rows"][0]["change"], json!({}));
    assert_eq!(out["rows"][0]["previous"]["B"], 1);
    let mut transport = FakeTransport::answering([(200, "{}")]);
    let failed = call("runReport", &body, &mut transport);
    assert!(
        matches!(&failed, Err(mesher_sdk::ConnectorError::Upstream(m)) if m.contains("without its dates")),
        "{failed:?}"
    );
}

fn saved_list() -> String {
    json!({ "savedReports": [
        { "name": format!("{ACCOUNT}/reports/r1"), "title": "Earnings by country" },
        { "name": format!("{ACCOUNT}/reports/r2"), "title": "Earnings by ad unit" },
        { "name": "bad name", "title": "Broken" }
    ] })
    .to_string()
}

#[test]
fn saved_reports_are_listed_or_run() {
    let (out, transport) = answer_of(
        "runSavedReport",
        &json!({ "account": PUB }),
        &[saved_list()],
    );
    assert_eq!(
        transport.sent[0].url,
        format!("{API}/{ACCOUNT}/reports/saved")
    );
    assert_eq!(
        out["savedReports"][0],
        json!({ "report": format!("{ACCOUNT}/reports/r1"), "title": "Earnings by country" })
    );
    assert_eq!(out["account"], ACCOUNT);
    let (out, transport) = answer_of(
        "runSavedReport",
        &json!({ "account": PUB, "report": "BY COUNTRY", "dateRange": "MONTH_TO_DATE", "currencyCode": "usd" }),
        &[saved_list(), report_answer()],
    );
    assert_eq!(
        transport.sent[1].url,
        format!(
            "{API}/{ACCOUNT}/reports/r1/saved:generate?dateRange=MONTH_TO_DATE&currencyCode=USD"
        )
    );
    assert_eq!(
        out["savedReport"],
        json!({ "report": format!("{ACCOUNT}/reports/r1"), "title": "Earnings by country" })
    );
    assert_eq!(out["rows"][0]["COUNTRY_NAME"], "Germany");
    let name = format!("{ACCOUNT}/reports/r2");
    let (out, transport) = answer_of(
        "runSavedReport",
        &json!({ "account": PUB, "report": name, "startDate": "2026-12-01", "endDate": "2026-12-02" }),
        &[report_answer()],
    );
    assert_eq!(transport.sent.len(), 1);
    assert!(transport.sent[0].url.starts_with(&format!(
        "{API}/{name}/saved:generate?dateRange=CUSTOM&startDate.year=2026"
    )));
    assert_eq!(out["savedReport"], json!({ "report": name }));
}

#[test]
fn a_saved_report_that_is_missing_ambiguous_or_malformed_is_refused() {
    let ask = |report: &str| {
        let list = saved_list();
        let mut transport = FakeTransport::answering([(200, list.as_str())]);
        invalid_of(call(
            "runSavedReport",
            &json!({ "account": PUB, "report": report }),
            &mut transport,
        ))
    };
    assert!(ask("traffic").starts_with("no saved report matches \"traffic\": you have"));
    assert!(ask("earnings").starts_with("pass report as its resource name: 2 match:"));
    assert_eq!(ask("broken"), "report \"bad name\" is not a resource name");
    let message = refused(
        "runSavedReport",
        &json!({ "account": PUB, "report": format!("{ACCOUNT}/reports/../x") }),
    );
    assert!(message.contains("is not a resource name"), "{message}");
    assert!(refused("runSavedReport", &json!({ "startDate": "today" })).contains("give both"));
}
