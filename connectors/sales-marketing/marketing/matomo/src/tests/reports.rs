// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use mesher_connectors_kit::fake::FakeTransport;
use serde_json::{Value, json};

use crate::tests::{
    answering, bulk_of, call, error_of, fails_at_every_step, field, form_of, get, method, ok,
    refused, site_body, upstream_of,
};

/// One period's answers to the overview's four calls.
fn figures(visits: u64, revenue: f64) -> Vec<Value> {
    vec![
        json!({ "nb_uniq_visitors": 10448, "nb_users": 2, "nb_visits": visits, "nb_actions": 32278,
                "nb_visits_converted": 1049, "bounce_rate": 0.66, "nb_actions_per_visit": 2.4,
                "avg_time_on_site": 198 }),
        json!({ "nb_pageviews": 26729, "nb_uniq_pageviews": 22067, "nb_downloads": 31,
                "nb_outlinks": 1799, "nb_searches": 239 }),
        json!({ "nb_conversions": 1084, "conversion_rate": 0.0789, "revenue": revenue }),
        json!({ "nb_conversions": 401, "revenue": 73901.8, "avg_order_revenue": 184.29,
                "items": 544, "conversion_rate": 0.0293 }),
    ]
}

fn overview_answer(shop: bool, compare: bool) -> String {
    let mut all = vec![site_body(shop)];
    all.extend(figures(13303, 74575.8));
    if compare {
        all.extend(figures(10000, 0.0));
    }
    Value::Array(all).to_string()
}

#[test]
fn an_overview_compares_explicit_dates_in_one_bulk_call() {
    let mut transport = answering(&[overview_answer(true, true)]);
    let answer = ok(
        "getOverview",
        &json!({ "siteId": 1, "period": "range", "date": "2026-11-01,2026-11-30", "segment": " deviceType==smartphone " }),
        &mut transport,
    );
    assert_eq!(transport.sent.len(), 1);
    let calls = bulk_of(&transport, 0);
    assert_eq!(calls.len(), 9);
    assert_eq!(get(&calls[0], "method"), Some("SitesManager.getSiteFromId"));
    assert_eq!(get(&calls[1], "method"), Some("VisitsSummary.get"));
    assert_eq!(get(&calls[1], "date"), Some("2026-11-01,2026-11-30"));
    assert_eq!(get(&calls[1], "period"), Some("range"));
    assert_eq!(get(&calls[1], "segment"), Some("deviceType==smartphone"));
    assert_eq!(get(&calls[1], "format_metrics"), Some("0"));
    assert_eq!(get(&calls[2], "method"), Some("Actions.get"));
    assert_eq!(get(&calls[4], "idGoal"), Some("ecommerceOrder"));
    assert_eq!(get(&calls[5], "date"), Some("2026-10-02,2026-10-31"));
    assert_eq!(answer["siteName"], "Example Shop");
    assert_eq!(answer["currency"], "EUR");
    assert_eq!(answer["previousDate"], "2026-10-02,2026-10-31");
    assert_eq!(answer["segment"], "deviceType==smartphone");
    assert_eq!(answer["current"]["visits"], 13303);
    assert_eq!(answer["current"]["bounceRate"], 0.66);
    assert_eq!(answer["current"]["pageviews"], 26729);
    assert_eq!(answer["current"]["ecommerceOrders"], 401);
    assert_eq!(answer["previous"]["visits"], 10000);
    assert_eq!(answer["change"]["visits"], 0.3303);
    assert_eq!(answer["change"]["revenue"], Value::Null);
    assert_eq!(answer["change"]["bounceRate"], 0.0);
}

#[test]
fn an_overview_of_a_relative_date_asks_the_site_for_its_today() {
    let mut transport = answering(&[
        json!({ "2026-12-19": 2957 }).to_string(),
        overview_answer(false, false),
    ]);
    let answer = ok(
        "getOverview",
        &json!({ "siteId": 1, "compare": false, "segment": "visitorType==new" }),
        &mut transport,
    );
    assert_eq!(method(&transport, 0), "VisitsSummary.get");
    assert_eq!(field(&transport, 0, "date").as_deref(), Some("last1"));
    assert_eq!(
        field(&transport, 0, "segment").as_deref(),
        Some("visitorType==new")
    );
    let calls = bulk_of(&transport, 1);
    assert_eq!(calls.len(), 5);
    assert_eq!(get(&calls[1], "date"), Some("2026-12-18"));
    assert_eq!(answer["date"], "2026-12-18");
    assert_eq!(answer["previous"], Value::Null);
    assert_eq!(answer["change"], Value::Null);
    assert!(answer.get("previousDate").is_none());
    assert!(
        answer["current"].get("ecommerceOrders").is_none(),
        "no shop"
    );
    let mut transport = answering(&[json!([]).to_string()]);
    assert!(
        upstream_of(call("getOverview", &json!({ "siteId": 1 }), &mut transport))
            .contains("no date for today")
    );
    let mut transport = answering(&[
        json!({ "2026-12-19": 1 }).to_string(),
        overview_answer(true, true),
    ]);
    ok("getOverview", &json!({ "siteId": 1 }), &mut transport);
    assert_eq!(field(&transport, 0, "segment"), None);
    fails_at_every_step(
        "getOverview",
        &json!({ "siteId": 1 }),
        &[
            json!({ "2026-12-19": 1 }).to_string(),
            overview_answer(true, true),
        ],
    );
}

#[test]
fn an_overview_refuses_a_series() {
    refused(
        "getOverview",
        &json!({ "siteId": 1, "date": "last7" }),
        "getReport gives a series",
    );
    refused(
        "getOverview",
        &json!({ "siteId": 1, "date": "x y" }),
        "is not a Matomo date",
    );
    refused(
        "getOverview",
        &json!({ "siteId": 1, "period": "range", "date": "2026-11-01" }),
        "is not a range",
    );
}

/// A processed report as `API.getProcessedReport` answers it.
fn processed(data: &Value, metadata: &Value, total: &Value) -> String {
    json!({
        "website": "Example Shop",
        "prettyDate": "Friday, December 18, 2026",
        "metadata": { "name": "Channel Type", "dimension": "Channel Type", "metricTypes": { "nb_visits": "number" } },
        "columns": { "label": "Channel Type", "nb_visits": "Visits" },
        "reportData": data,
        "reportMetadata": metadata,
        "reportTotal": total,
    })
    .to_string()
}

#[test]
fn a_report_by_shortcut_with_paging_sorting_and_parameters() {
    let data = json!([{ "label": "Search Engines", "nb_visits": 7081 }, { "label": "Direct Entry", "nb_visits": 3102 }]);
    let metadata =
        json!([{ "segment": "referrerType==search", "idsubdatatable": 2 }, { "url": "https://x" }]);
    let mut transport = answering(&[processed(&data, &metadata, &json!({ "nb_visits": 13303 }))]);
    let answer = ok(
        "getReport",
        &json!({ "siteId": 1, "report": "abandonedCartProducts", "limit": 2, "offset": 4,
                 "sortBy": "nb_visits", "sortOrder": "asc", "search": "^S", "flat": true,
                 "segment": "countryCode==fr",
                 "parameters": { "idGoal": 4, "expanded": false, "flat": true, "secondaryDimension": "eventName" } }),
        &mut transport,
    );
    assert_eq!(method(&transport, 0), "API.getProcessedReport");
    for (key, value) in [
        ("idSite", "1"),
        ("apiModule", "Goals"),
        ("apiAction", "getItemsName"),
        ("period", "day"),
        ("date", "yesterday"),
        ("segment", "countryCode==fr"),
        ("format_metrics", "0"),
        ("filter_limit", "2"),
        ("filter_offset", "4"),
        ("filter_sort_column", "nb_visits"),
        ("filter_sort_order", "asc"),
        ("filter_pattern", "^S"),
        ("flat", "1"),
        ("abandonedCarts", "1"),
        ("idGoal", "4"),
        ("expanded", "0"),
        ("secondaryDimension", "eventName"),
    ] {
        assert_eq!(field(&transport, 0, key).as_deref(), Some(value), "{key}");
    }
    assert_eq!(answer["report"], "Goals.getItemsName");
    assert_eq!(answer["name"], "Channel Type");
    assert_eq!(answer["dimension"], "Channel Type");
    assert_eq!(answer["segment"], "countryCode==fr");
    assert_eq!(answer["prettyDate"], "Friday, December 18, 2026");
    assert_eq!(answer["columns"]["nb_visits"], "Visits");
    assert_eq!(answer["metricTypes"]["nb_visits"], "number");
    assert_eq!(answer["rowCount"], 2);
    assert_eq!(answer["nextOffset"], 6);
    assert_eq!(answer["rows"][0]["segment"], "referrerType==search");
    assert_eq!(answer["rows"][0]["idSubtable"], 2);
    assert_eq!(answer["rows"][1]["url"], "https://x");
    assert_eq!(answer["totals"]["nb_visits"], 13303);
}

#[test]
fn a_report_by_method_over_several_periods_or_without_a_dimension() {
    let series = json!({
        "Friday, December 18, 2026": [{ "label": "Search Engines", "nb_visits": 7081 }],
        "Saturday, December 19, 2026": { "nb_visits": 2957 },
        "Sunday, December 20, 2026": [],
    });
    let metadata = json!({ "Friday, December 18, 2026": [{ "segment": "referrerType==search" }] });
    let mut transport = answering(&[processed(&series, &metadata, &json!([]))]);
    let answer = ok(
        "getReport",
        &json!({ "siteId": 1, "report": "Referrers.getReferrerType", "period": "day", "date": "last3", "sortBy": " revenue " }),
        &mut transport,
    );
    assert_eq!(
        field(&transport, 0, "filter_sort_order").as_deref(),
        Some("desc")
    );
    assert_eq!(
        field(&transport, 0, "filter_sort_column").as_deref(),
        Some("revenue")
    );
    assert_eq!(field(&transport, 0, "filter_offset"), None);
    assert_eq!(field(&transport, 0, "flat"), None);
    assert_eq!(answer["rowCount"], 2);
    assert_eq!(
        answer["rows"][0],
        json!({ "period": "Friday, December 18, 2026", "label": "Search Engines", "nb_visits": 7081, "segment": "referrerType==search" })
    );
    assert_eq!(
        answer["rows"][1],
        json!({ "period": "Saturday, December 19, 2026", "nb_visits": 2957 })
    );
    assert_eq!(answer["totals"], Value::Null);
    assert!(answer.get("nextOffset").is_none());
    let single = json!({
        "metadata": { "name": "Visits Overview" },
        "columns": [],
        "reportData": { "nb_visits": 13303 },
        "reportMetadata": [],
        "reportTotal": {},
    });
    let mut transport = answering(&[single.to_string()]);
    let answer = ok(
        "getReport",
        &json!({ "siteId": 1, "report": "visitsSummary" }),
        &mut transport,
    );
    assert_eq!(answer["rows"], json!([{ "nb_visits": 13303 }]));
    assert_eq!(answer["columns"], json!({}));
    assert_eq!(answer["metricTypes"], json!({}));
    assert!(answer.get("dimension").is_none());
    let mut transport = answering(&[json!({ "reportData": {} }).to_string()]);
    let answer = ok(
        "getReport",
        &json!({ "siteId": 1, "report": "pages" }),
        &mut transport,
    );
    assert_eq!(answer["rows"], json!([]));
    fails_at_every_step(
        "getReport",
        &json!({ "siteId": 1, "report": "pages" }),
        &[single.to_string()],
    );
}

#[test]
fn a_report_refuses_unknown_names_bad_limits_and_parameters_it_sets_itself() {
    for (body, part) in [
        (json!({ "report": "topPages" }), "neither Module.action"),
        (json!({ "report": "Actions." }), "neither Module.action"),
        (json!({ "report": "Act-ions.get" }), "neither Module.action"),
        (
            json!({ "report": "pages", "limit": 0 }),
            "limit must be 1 to 10000",
        ),
        (
            json!({ "report": "pages", "limit": 10_001 }),
            "limit must be 1 to 10000",
        ),
        (
            json!({ "report": "pages", "parameters": { "token_auth": "x" } }),
            "may not set \"token_auth\"",
        ),
        (
            json!({ "report": "pages", "parameters": { "filter_limit": 5 } }),
            "may not set",
        ),
        (
            json!({ "report": "pages", "parameters": { "a b": 5 } }),
            "may not set",
        ),
        (
            json!({ "report": "pages", "parameters": { "": 5 } }),
            "may not set",
        ),
        (
            json!({ "report": "pages", "parameters": { "idGoal": [4] } }),
            "must be text, a number or a flag",
        ),
        (
            json!({ "report": "pages", "date": "soon!" }),
            "is not a Matomo date",
        ),
    ] {
        refused("getReport", &body, part);
    }
}

#[test]
fn reports_are_listed_with_shortcuts_parameters_and_filters() {
    let reports = json!([
        { "category": "Behaviour", "subcategory": "Events", "name": "Event Categories", "module": "Events",
          "action": "getCategory", "dimension": "Event Category",
          "metrics": { "nb_events": "Events" }, "processedMetrics": { "avg_event_value": "Avg" } },
        { "category": "Goals", "name": "Goal Newsletter", "module": "Goals", "action": "get",
          "metrics": { "nb_conversions": "Conversions" }, "parameters": { "idGoal": 4 } },
        { "category": "Goals", "name": "Goals", "module": "Goals", "action": "get", "processedMetrics": false },
        { "category": "Custom Reports", "name": "Pages by visitor type", "module": "CustomReports",
          "action": "getCustomReport", "parameters": { "idCustomReport": 1 } },
    ]);
    let mut transport = answering(&[reports.to_string()]);
    let answer = ok("listReports", &json!({ "siteId": 1 }), &mut transport);
    assert_eq!(method(&transport, 0), "API.getReportMetadata");
    assert_eq!(field(&transport, 0, "hideMetricsDoc").as_deref(), Some("1"));
    assert_eq!(answer["count"], 4);
    assert_eq!(
        answer["reports"][0],
        json!({ "name": "Event Categories", "category": "Behaviour", "subcategory": "Events",
                "dimension": "Event Category", "report": "Events.getCategory",
                "shortcut": "eventCategories", "metrics": ["nb_events", "avg_event_value"] })
    );
    assert_eq!(answer["reports"][1]["parameters"], json!({ "idGoal": 4 }));
    assert!(answer["reports"][1].get("shortcut").is_none());
    assert_eq!(answer["reports"][2]["shortcut"], "goals");
    assert_eq!(
        answer["reports"][3]["report"],
        "CustomReports.getCustomReport"
    );
    let mut transport = answering(&[reports.to_string()]);
    let answer = ok(
        "listReports",
        &json!({ "siteId": 1, "search": "CUSTOM" }),
        &mut transport,
    );
    assert_eq!(answer["count"], 1);
    let mut transport = answering(&[reports.to_string()]);
    let answer = ok(
        "listReports",
        &json!({ "siteId": 1, "category": "goals" }),
        &mut transport,
    );
    assert_eq!(answer["count"], 2);
    let mut transport = FakeTransport::answering([(200, r#"{"result":"error","message":"no"}"#)]);
    assert_eq!(
        error_of(call("listReports", &json!({ "siteId": 1 }), &mut transport)),
        "Matomo answered 200: no"
    );
    assert_eq!(form_of(&transport, 0).len(), 2);
}
