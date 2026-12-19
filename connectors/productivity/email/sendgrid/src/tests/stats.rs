// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use serde_json::{Value, json};

use super::{answering, call, fails_at_every_step, ok, refuses, sent};

fn metrics(delivered: i64) -> Value {
    json!({
        "blocks": 1, "bounce_drops": 0, "bounces": 2, "clicks": 90, "deferred": 4,
        "delivered": delivered, "invalid_emails": 0, "opens": 610, "processed": delivered + 3,
        "requests": delivered + 3, "spam_report_drops": 0, "spam_reports": 0,
        "unique_clicks": 71, "unique_opens": 402, "unsubscribe_drops": 0, "unsubscribes": 1,
    })
}

#[test]
fn account_stats_come_per_period_with_totals_and_rates() {
    let days = json!([
        { "date": "2026-12-01", "stats": [{ "metrics": metrics(1200) }] },
        { "date": "2026-12-02", "stats": [{ "metrics": metrics(1350) }] },
    ]);
    let mut transport = answering(&[days.to_string()]);
    let body = json!({ "startDate": "2026-12-01", "endDate": "2026-12-02" });
    let answer = ok("getEmailStats", &body, &mut transport);
    assert_eq!(
        sent(&transport),
        ["GET /v3/stats?start_date=2026-12-01&end_date=2026-12-02&aggregated_by=day"]
    );
    assert_eq!(answer["totals"]["delivered"], 2550);
    assert_eq!(answer["totals"]["requests"], 2556);
    assert_eq!(answer["totals"]["unique_opens"], 804);
    assert_eq!(
        answer["rates"],
        json!({
            "delivery": 0.9977, "bounce": 0.0016, "uniqueOpen": 0.3153,
            "uniqueClick": 0.0557, "spamReport": 0.0, "unsubscribe": 0.0008,
        })
    );
    assert_eq!(
        answer["periods"],
        json!([
            { "date": "2026-12-01", "metrics": metrics(1200) },
            { "date": "2026-12-02", "metrics": metrics(1350) },
        ])
    );
    assert!(answer.get("byCategory").is_none());
}

#[test]
fn category_stats_come_per_category() {
    let days = json!([
        { "date": "2026-10-01", "stats": [
            { "type": "category", "name": "newsletter", "metrics": metrics(100) },
            { "type": "category", "name": "receipts", "metrics": metrics(50) },
            { "type": "category", "name": "other", "metrics": { "delivered": 1, "odd": "x" } },
        ] },
        { "date": "2026-11-01", "stats": [{ "type": "category", "name": "Newsletter" }] },
        { "date": "2026-12-01" },
    ]);
    let mut transport = answering(&[days.to_string()]);
    let body = json!({
        "startDate": "2026-10-01",
        "aggregatedBy": "month",
        "categories": ["newsletter", " receipts ", ""],
    });
    let answer = ok("getEmailStats", &body, &mut transport);
    assert_eq!(
        sent(&transport),
        [
            "GET /v3/categories/stats?start_date=2026-10-01&aggregated_by=month&categories=newsletter&categories=receipts"
        ]
    );
    assert_eq!(answer["endDate"], Value::Null);
    assert_eq!(answer["totals"]["delivered"], 151);
    assert_eq!(answer["byCategory"][0]["category"], "newsletter");
    assert_eq!(answer["byCategory"][0]["totals"]["delivered"], 100);
    assert_eq!(answer["byCategory"][1]["totals"]["delivered"], 50);
    assert_eq!(
        answer["periods"][3],
        json!({ "date": "2026-11-01", "category": "Newsletter", "metrics": {} })
    );
    let mut transport = answering(&[json!([]).to_string()]);
    let body = json!({ "startDate": "2026-10-01", "aggregatedBy": "week", "categories": ["x"] });
    let answer = ok("getEmailStats", &body, &mut transport);
    assert_eq!(answer["rates"]["delivery"], Value::Null);
    assert_eq!(answer["byCategory"][0]["rates"]["uniqueOpen"], Value::Null);
    assert!(transport.sent[0].url.contains("aggregated_by=week"));
}

#[test]
fn stats_dates_and_categories_are_checked() {
    let cats: Vec<String> = (0..11).map(|n| format!("c{n}")).collect();
    for (body, message) in [
        (
            json!({ "startDate": "12/01/2026" }),
            "startDate must be a date YYYY-MM-DD",
        ),
        (
            json!({ "startDate": "2026-12-01", "endDate": "2026-13-01" }),
            "endDate must be a date YYYY-MM-DD",
        ),
        (
            json!({ "startDate": "2026-12-02", "endDate": "2026-12-01" }),
            "endDate comes before startDate",
        ),
        (
            json!({ "startDate": "2026-12-01", "categories": cats }),
            "at most 10 categories at a time",
        ),
    ] {
        refuses("getEmailStats", &body, message);
    }
    fails_at_every_step(
        "getEmailStats",
        &json!({ "startDate": "2026-12-01" }),
        &["[]".into()],
    );
    let mut transport = answering(&["{}".into()]);
    assert!(
        call(
            "getEmailStats",
            &json!({ "startDate": "2026-12-01" }),
            &mut transport
        )
        .is_err()
    );
}
