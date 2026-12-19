// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use mesher_connectors_kit::fake::FakeTransport;
use serde_json::{Value, json};

use super::{answering, fails_at_every_step, ok, path_of, query_text, refused};

fn by_product_and_date() -> Value {
    json!({
        "12345": {
            "2026-12-16": {
                "date": "2026-12-16", "country": null, "iso": null, "product_id": 12345,
                "product": { "id": 12345, "name": "Awesome app" },
                "downloads": 11, "revenue": "0.64", "gross_revenue": "0.99"
            },
            "2026-12-17": {
                "date": "2026-12-17", "product_id": 12345, "downloads": 9, "revenue": "1.28"
            }
        },
        "67890": {
            "2026-12-16": { "date": "2026-12-16", "product_id": 67890, "downloads": 28, "revenue": "19.02" }
        }
    })
}

#[test]
fn a_report_nested_by_its_breakdowns_becomes_rows() {
    let mut transport = answering(&[by_product_and_date()]);
    let body = json!({
        "report": "sales", "start": "2026-12-16", "end": "-2", "groupBy": ["product", "date"],
        "granularity": "daily", "products": [12345, 67890], "countries": ["us", "gb"],
        "includeInapps": true
    });
    let answer = ok("getReport", &body, &mut transport);
    assert_eq!(path_of(&transport, 0), "reports/sales");
    assert_eq!(
        query_text(&transport, 0),
        "group_by=product,date&start_date=2026-12-16&end_date=2026-12-17&granularity=daily\
         &products=12345,67890&countries=US;GB&include_inapps=true"
    );
    assert_eq!(answer["report"], "sales");
    assert_eq!(answer["groupBy"], json!(["product", "date"]));
    assert_eq!(answer["start"], "2026-12-16");
    assert_eq!(answer["end"], "2026-12-17");
    assert_eq!(answer["granularity"], "daily");
    assert_eq!(answer["rowCount"], 3);
    assert_eq!(answer["truncated"], false);
    assert_eq!(
        answer["rows"][0],
        json!({
            "group": { "product": "12345", "date": "2026-12-16", "productName": "Awesome app" },
            "metrics": { "downloads": 11, "revenue": 0.64, "gross_revenue": 0.99 }
        })
    );
    assert_eq!(
        answer["rows"][1]["group"],
        json!({ "product": "12345", "date": "2026-12-17" })
    );
    assert_eq!(answer["rows"][2]["metrics"]["revenue"], 19.02);
}

#[test]
fn totals_are_one_row_and_rows_stop_at_max_rows() {
    let totals = json!({ "downloads": 155299, "revenue": "26188.63", "uninstalls": 1811 });
    let mut transport = answering(&[totals]);
    let answer = ok("getReport", &json!({ "report": "sales" }), &mut transport);
    assert_eq!(query_text(&transport, 0), "");
    assert_eq!(answer["groupBy"], json!([]));
    assert_eq!(
        answer["rows"],
        json!([{ "group": {}, "metrics": { "downloads": 155299, "revenue": 26188.63, "uninstalls": 1811 } }])
    );
    assert!(answer.get("start").is_none());

    let mut transport = answering(&[by_product_and_date()]);
    let body = json!({ "report": "sales", "groupBy": ["product", "date"], "maxRows": 2 });
    let answer = ok("getReport", &body, &mut transport);
    assert_eq!(answer["rowCount"], 3);
    assert_eq!(answer["truncated"], true);
    assert_eq!(answer["rows"].as_array().unwrap().len(), 2);

    let mut transport = answering(&[json!({ "US": 12, "GB": { "a": 1 } })]);
    let answer = ok(
        "getReport",
        &json!({ "report": "revenue", "groupBy": ["country"] }),
        &mut transport,
    );
    assert_eq!(answer["rowCount"], 1, "a level with a non-object is a leaf");
    assert_eq!(
        answer["rows"][0]["metrics"],
        json!({ "US": 12, "GB": { "a": 1 } })
    );

    let mut transport = answering(&[json!({ "US": { "UA": 5 } })]);
    let answer = ok(
        "getReport",
        &json!({ "report": "revenue", "groupBy": ["country"] }),
        &mut transport,
    );
    assert_eq!(answer["rows"][0]["group"], json!({ "country": "US" }));

    let mut transport = FakeTransport::answering([(200, "")]);
    let answer = ok("getReport", &json!({ "report": "revenue" }), &mut transport);
    assert_eq!(answer["rowCount"], 0, "an empty answer has no rows");
    let mut transport = answering(&[json!({ "2026-12-01": 7, "2026-12-02": null })]);
    let answer = ok(
        "getReport",
        &json!({ "report": "revenue", "groupBy": ["date"] }),
        &mut transport,
    );
    assert_eq!(
        answer["rows"],
        json!([{ "group": {}, "metrics": { "2026-12-01": 7, "2026-12-02": null } }])
    );
    refused(
        "getReport",
        &json!({ "report": "sales", "maxRows": 0 }),
        "maxRows must be",
    );
}

#[test]
fn every_report_reads_its_own_route_and_countries() {
    let cases = [
        ("sales", "reports/sales", "US;GB"),
        ("revenue", "reports/revenue", "US;GB"),
        ("subscriptions", "reports/subscriptions", "US;GB"),
        ("adRevenue", "reports/ads", "US;GB"),
        ("adSpend", "reports/adspend", "US;GB"),
        ("payments", "reports/payments", "US;GB"),
        ("estimates", "reports/estimates", "US;GB"),
        ("usage", "reports/usage", "US,GB"),
        ("ratings", "reports/ratings", "US,GB"),
    ];
    for (report, path, codes) in cases {
        let mut transport = answering(&[json!({})]);
        let body = json!({ "report": report, "countries": ["US", "GB"], "products": [], "groupBy": ["country"] });
        let answer = ok("getReport", &body, &mut transport);
        assert_eq!(path_of(&transport, 0), path, "{report}");
        assert!(
            query_text(&transport, 0).contains(&format!("countries={codes}")),
            "{report}"
        );
        assert_eq!(answer["report"], report);
    }
}

#[test]
fn breakdowns_and_options_follow_the_report() {
    let mut transport = answering(&[json!({ "apple:analytics": { "sessions": 3 } })]);
    let body = json!({ "report": "usage", "groupBy": ["country"], "networks": ["google_analytics"], "countries": [] });
    let answer = ok("getReport", &body, &mut transport);
    assert_eq!(
        query_text(&transport, 0),
        "group_by=network,country&networks=google_analytics"
    );
    assert_eq!(answer["groupBy"], json!(["network", "country"]));
    assert_eq!(
        answer["rows"],
        json!([{ "group": { "network": "apple:analytics" }, "metrics": { "sessions": 3 } }])
    );

    let mut transport = answering(&[
        json!({ "admob": { "AE": { "country": "UAE", "iso": "AE", "revenue": "2", "store": "apple" } } }),
    ]);
    let body =
        json!({ "report": "adRevenue", "groupBy": ["network", "country"], "networks": ["admob"] });
    let answer = ok("getReport", &body, &mut transport);
    assert_eq!(
        answer["rows"][0],
        json!({ "group": { "network": "admob", "country": "AE", "countryName": "UAE" }, "metrics": { "revenue": 2.0 } })
    );

    let mut transport =
        answering(&[json!({ "ZZ": { "country": 0, "product": 5, "revenue": "1" } })]);
    let body = json!({ "report": "revenue", "groupBy": ["country"] });
    let answer = ok("getReport", &body, &mut transport);
    assert_eq!(answer["rows"][0]["group"], json!({ "country": "ZZ" }));
    let mut transport = answering(&[json!({ "5": { "product": 5, "revenue": "1" } })]);
    let body = json!({ "report": "estimates", "groupBy": ["product"] });
    let answer = ok("getReport", &body, &mut transport);
    assert_eq!(answer["rows"][0]["group"], json!({ "product": "5" }));

    let mut transport = answering(&[json!({ "admob": {} })]);
    let answer = ok(
        "getReport",
        &json!({ "report": "usage", "groupBy": ["network"] }),
        &mut transport,
    );
    assert_eq!(answer["groupBy"], json!(["network"]));
    assert_eq!(
        answer["rows"],
        json!([{ "group": { "network": "admob" }, "metrics": {} }])
    );

    let mut transport = answering(&[json!({})]);
    let body = json!({ "report": "sales", "financial": true, "groupBy": ["state", "device"], "start": "-1y" });
    let answer = ok("getReport", &body, &mut transport);
    assert_eq!(
        query_text(&transport, 0),
        "group_by=state,device&start_date=-1y&granularity=monthly&dataset=financial"
    );
    assert_eq!(answer["granularity"], "monthly");

    let mut transport = answering(&[json!({})]);
    let body = json!({ "report": "sales", "financial": true, "granularity": "monthly", "includeInapps": false });
    ok("getReport", &body, &mut transport);
    assert_eq!(
        query_text(&transport, 0),
        "granularity=monthly&dataset=financial"
    );

    let mut transport = answering(&[json!({})]);
    let body =
        json!({ "report": "payments", "granularity": "yearly", "groupBy": ["type", "storefront"] });
    ok("getReport", &body, &mut transport);
    assert_eq!(
        query_text(&transport, 0),
        "group_by=type,storefront&granularity=yearly"
    );

    let mut transport = answering(&[json!({})]);
    let body = json!({ "report": "subscriptions", "granularity": "weekly", "groupBy": ["store"], "includeInapps": true });
    ok("getReport", &body, &mut transport);
    assert_eq!(
        query_text(&transport, 0),
        "group_by=store&granularity=weekly&include_inapps=true"
    );

    let mut transport = answering(&[json!({})]);
    let body = json!({ "report": "adSpend", "groupBy": ["network"], "networks": ["apple_search_ads", "facebook"] });
    ok("getReport", &body, &mut transport);
    assert_eq!(
        query_text(&transport, 0),
        "group_by=network&networks=apple_search_ads,facebook"
    );
}

#[test]
fn options_a_report_does_not_take_are_refused() {
    let cases = [
        (
            json!({ "report": "ratings", "groupBy": ["store"] }),
            "the ratings report cannot be grouped by store: use product, country, date",
        ),
        (
            json!({ "report": "sales", "groupBy": ["date", "date"] }),
            "groupBy names date twice",
        ),
        (
            json!({ "report": "revenue", "financial": true }),
            "financial goes with the sales report only",
        ),
        (
            json!({ "report": "sales", "groupBy": ["state"] }),
            "grouping by state needs financial: true",
        ),
        (
            json!({ "report": "sales", "financial": true, "granularity": "daily" }),
            "financial reports are monthly",
        ),
        (
            json!({ "report": "revenue", "networks": ["admob"] }),
            "networks go with the adRevenue",
        ),
        (
            json!({ "report": "revenue", "includeInapps": true }),
            "includeInapps goes with the sales",
        ),
        (
            json!({ "report": "sales", "start": "last week" }),
            "start \"last week\" is not a date",
        ),
        (
            json!({ "report": "sales", "end": "soon" }),
            "end \"soon\" is not a date",
        ),
        (
            json!({ "report": "sales", "countries": ["USA"] }),
            "two-letter ISO code",
        ),
        (json!({ "report": "sales", "groupBy": ["city"] }), "city"),
        (json!({ "report": "downloads" }), "downloads"),
        (
            json!({ "report": "sales", "granularity": "hourly" }),
            "hourly",
        ),
    ];
    for (body, part) in cases {
        refused("getReport", &body, part);
    }
    fails_at_every_step("getReport", &json!({ "report": "sales" }), &[json!({})]);
}
