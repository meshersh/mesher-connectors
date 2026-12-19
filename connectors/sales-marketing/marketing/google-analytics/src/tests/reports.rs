// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use super::*;

/// A report answer by channel with three metrics and totals.
fn report() -> String {
    json!({
        "dimensionHeaders": [{ "name": "sessionDefaultChannelGroup" }],
        "metricHeaders": [{ "name": "sessions", "type": "TYPE_INTEGER" }, { "name": "keyEvents", "type": "TYPE_FLOAT" },
                          { "name": "totalRevenue", "type": "TYPE_CURRENCY" }],
        "rows": [
            { "dimensionValues": [{ "value": "Organic Search" }], "metricValues": [{ "value": "18234" }, { "value": "512" }, { "value": "23110.4" }] },
            { "dimensionValues": [{ "value": "Direct" }], "metricValues": [{ "value": "1.5" }, { "value": "n/a" }, { "value": "0" }] }
        ],
        "totals": [{ "dimensionValues": [{ "value": "RESERVED_TOTAL" }], "metricValues": [{ "value": "36650" }, { "value": "1102" }, { "value": "54020.15" }] }],
        "rowCount": 7,
        "metadata": { "currencyCode": "EUR", "timeZone": "Europe/Paris", "subjectToThresholding": true },
        "propertyQuota": { "tokensPerDay": { "consumed": 3, "remaining": 199_997 } },
        "kind": "analyticsData#runReport"
    })
    .to_string()
}

#[test]
fn run_report_sends_the_report_and_gives_plain_rows() {
    let answer = report();
    let mut transport = FakeTransport::answering([(200, answer.as_str())]);
    let body = json!({
        "property": "123456789", "dimensions": ["sessionDefaultChannelGroup"],
        "metrics": ["sessions", "keyEvents", { "name": "totalRevenue" }, { "name": "perUser", "expression": "sessions/activeUsers", "invisible": true }],
        "startDate": "2026-11-01", "endDate": "today", "orderBy": ["-sessions", "sessionDefaultChannelGroup", { "dimension": { "dimensionName": "x", "orderType": "NUMERIC" } }],
        "limit": 2, "offset": 3, "totals": true, "keepEmptyRows": true, "currencyCode": "USD",
        "comparisons": [{ "name": "mobile", "dimensionFilter": {} }], "quota": true
    });
    let answer = structured_of(&call("runReport", &body, &mut transport).unwrap());
    assert_eq!(
        transport.sent[0].url,
        format!("{DATA}/properties/123456789:runReport")
    );
    assert_eq!(
        transport.body(0),
        json!({
            "dimensions": [{ "name": "sessionDefaultChannelGroup" }],
            "metrics": [{ "name": "sessions" }, { "name": "keyEvents" }, { "name": "totalRevenue" },
                        { "name": "perUser", "expression": "sessions/activeUsers", "invisible": true }],
            "orderBys": [{ "metric": { "metricName": "sessions" }, "desc": true },
                         { "dimension": { "dimensionName": "sessionDefaultChannelGroup" }, "desc": false },
                         { "dimension": { "dimensionName": "x", "orderType": "NUMERIC" } }],
            "limit": "2", "metricAggregations": ["TOTAL"], "returnPropertyQuota": true,
            "dateRanges": [{ "startDate": "2026-11-01", "endDate": "today" }],
            "offset": "3", "keepEmptyRows": true, "currencyCode": "USD",
            "comparisons": [{ "name": "mobile", "dimensionFilter": {} }]
        })
    );
    assert_eq!(
        answer,
        json!({
            "propertyId": "123456789", "rowCount": 7, "nextOffset": 5,
            "metricTypes": { "sessions": "TYPE_INTEGER", "keyEvents": "TYPE_FLOAT", "totalRevenue": "TYPE_CURRENCY" },
            "rows": [
                { "sessionDefaultChannelGroup": "Organic Search", "sessions": 18234, "keyEvents": 512.0, "totalRevenue": 23110.4 },
                { "sessionDefaultChannelGroup": "Direct", "sessions": 1.5, "keyEvents": "n/a", "totalRevenue": 0.0 }
            ],
            "totals": [{ "sessionDefaultChannelGroup": "RESERVED_TOTAL", "sessions": 36650, "keyEvents": 1102.0, "totalRevenue": 54020.15 }],
            "currencyCode": "EUR", "timeZone": "Europe/Paris", "subjectToThresholding": true,
            "quota": { "tokensPerDay": { "consumed": 3, "remaining": 199_997 } }
        })
    );
}

#[test]
fn run_report_defaults_to_the_last_28_days_and_1000_rows() {
    let mut transport = FakeTransport::answering([(200, r#"{"rowCount":0}"#)]);
    let body = json!({ "property": "1", "metrics": ["activeUsers"] });
    let answer = structured_of(&call("runReport", &body, &mut transport).unwrap());
    assert_eq!(
        transport.body(0),
        json!({ "metrics": [{ "name": "activeUsers" }], "limit": "1000",
                "dateRanges": [{ "startDate": "28daysAgo", "endDate": "yesterday" }] })
    );
    assert_eq!(
        answer,
        json!({ "propertyId": "1", "rowCount": 0, "metricTypes": {}, "rows": [] })
    );
}

#[test]
fn filters_join_the_shorthand_and_the_filter_expression() {
    let raw = json!({ "filter": { "fieldName": "pagePath", "stringFilter": { "matchType": "BEGINS_WITH", "value": "/blog/" } } });
    let mut transport = FakeTransport::answering([(200, "{}"), (200, "{}"), (200, "{}")]);
    let body = json!({ "property": "1", "metrics": ["sessions"], "filters": { "country": "France", "deviceCategory": ["mobile", "tablet"] },
                       "dimensionFilter": raw, "metricFilter": { "filter": { "fieldName": "sessions" } } });
    call("runReport", &body, &mut transport).unwrap();
    assert_eq!(
        transport.body(0)["dimensionFilter"],
        json!({ "andGroup": { "expressions": [
            { "filter": { "fieldName": "country", "stringFilter": { "matchType": "EXACT", "value": "France" } } },
            { "filter": { "fieldName": "deviceCategory", "inListFilter": { "values": ["mobile", "tablet"] } } },
            raw
        ] } })
    );
    assert_eq!(
        transport.body(0)["metricFilter"],
        json!({ "filter": { "fieldName": "sessions" } })
    );
    call(
        "runReport",
        &json!({ "property": "1", "metrics": ["sessions"], "dimensionFilter": raw }),
        &mut transport,
    )
    .unwrap();
    assert_eq!(transport.body(1)["dimensionFilter"], raw);
    let body =
        json!({ "property": "1", "metrics": ["sessions"], "filters": { "country": "France" } });
    call("runRealtimeReport", &body, &mut transport).unwrap();
    assert_eq!(
        transport.body(2)["dimensionFilter"]["filter"]["fieldName"],
        "country"
    );
}

#[test]
fn run_report_compares_named_date_ranges() {
    let mut transport = FakeTransport::answering([(200, "{}")]);
    let body = json!({ "property": "1", "metrics": ["sessions"], "dateRanges": [
        { "startDate": "7daysAgo", "endDate": "yesterday", "name": "this_week" },
        { "startDate": "14daysAgo", "endDate": "8daysAgo" }
    ] });
    call("runReport", &body, &mut transport).unwrap();
    assert_eq!(
        transport.body(0)["dateRanges"],
        json!([{ "startDate": "7daysAgo", "endDate": "yesterday", "name": "this_week" },
               { "startDate": "14daysAgo", "endDate": "8daysAgo" }])
    );
}

#[test]
fn a_report_the_api_would_refuse_is_refused_first() {
    let eleven: Vec<String> = (0..11).map(|n| format!("m{n}")).collect();
    let ten: Vec<String> = (0..10).map(|n| format!("d{n}")).collect();
    let range = json!({ "startDate": "today", "endDate": "today" });
    for (body, message) in [
        (json!({ "metrics": [] }), "metrics: give 1 to 10"),
        (json!({ "metrics": eleven }), "metrics: give 1 to 10"),
        (
            json!({ "metrics": ["a"], "dimensions": ten }),
            "dimensions: give at most 9",
        ),
        (
            json!({ "metrics": ["a"], "limit": 0 }),
            "limit must be 1 to 250000",
        ),
        (
            json!({ "metrics": ["a"], "limit": 250_001 }),
            "limit must be 1 to 250000",
        ),
        (
            json!({ "metrics": ["a"], "filters": { "country": 3 } }),
            "filters.country must be a value or a list of values",
        ),
        (
            json!({ "metrics": ["a"], "filters": { "country": [] } }),
            "filters.country must be a value or a list of values",
        ),
        (
            json!({ "metrics": ["a"], "orderBy": ["-"] }),
            "orderBy: give a field name, - first for descending",
        ),
        (
            json!({ "metrics": ["a"], "startDate": "2026-1-01" }),
            "startDate \"2026-1-01\" is not a date: use YYYY-MM-DD, today, yesterday or NdaysAgo",
        ),
        (
            json!({ "metrics": ["a"], "endDate": "daysAgo" }),
            "endDate \"daysAgo\" is not a date: use YYYY-MM-DD, today, yesterday or NdaysAgo",
        ),
        (
            json!({ "metrics": ["a"], "endDate": "2026/11/01" }),
            "endDate \"2026/11/01\" is not a date: use YYYY-MM-DD, today, yesterday or NdaysAgo",
        ),
        (
            json!({ "metrics": ["a"], "endDate": "x7daysAgo" }),
            "endDate \"x7daysAgo\" is not a date: use YYYY-MM-DD, today, yesterday or NdaysAgo",
        ),
        (
            json!({ "metrics": ["a"], "dateRanges": [range], "startDate": "today" }),
            "give startDate and endDate, or dateRanges, not both",
        ),
        (
            json!({ "metrics": ["a"], "dateRanges": [range], "endDate": "today" }),
            "give startDate and endDate, or dateRanges, not both",
        ),
        (
            json!({ "metrics": ["a"], "dateRanges": [] }),
            "dateRanges: give 1 to 4",
        ),
        (
            json!({ "metrics": ["a"], "dateRanges": [range, range, range, range, range] }),
            "dateRanges: give 1 to 4",
        ),
        (
            json!({ "metrics": ["a"], "dateRanges": [{ "startDate": "x", "endDate": "today" }] }),
            "startDate \"x\" is not a date: use YYYY-MM-DD, today, yesterday or NdaysAgo",
        ),
        (
            json!({ "metrics": ["a"], "dateRanges": [{ "startDate": "today", "endDate": "x" }] }),
            "endDate \"x\" is not a date: use YYYY-MM-DD, today, yesterday or NdaysAgo",
        ),
    ] {
        let mut transport = FakeTransport::default();
        assert_eq!(
            invalid_of(call("runReport", &body, &mut transport)),
            message,
            "{body}"
        );
        assert_eq!(transport.sent.len(), 0);
    }
}

#[test]
fn run_realtime_report_reads_the_last_minutes() {
    let answer = json!({ "dimensionHeaders": [{ "name": "country" }], "metricHeaders": [{ "name": "activeUsers", "type": "TYPE_INTEGER" }],
                         "rows": [{ "dimensionValues": [{ "value": "France" }], "metricValues": [{ "value": "41" }] }], "rowCount": 12 })
    .to_string();
    let mut transport =
        FakeTransport::answering([(200, answer.as_str()), (200, "{}"), (200, "{}")]);
    let body = json!({ "property": "123456789", "dimensions": ["country"], "metrics": ["activeUsers"], "orderBy": ["-activeUsers"], "limit": 3 });
    let answer = structured_of(&call("runRealtimeReport", &body, &mut transport).unwrap());
    assert_eq!(
        transport.sent[0].url,
        format!("{DATA}/properties/123456789:runRealtimeReport")
    );
    assert_eq!(
        transport.body(0)["minuteRanges"],
        json!([{ "startMinutesAgo": 29, "endMinutesAgo": 0 }])
    );
    assert_eq!(
        answer,
        json!({ "propertyId": "123456789", "rowCount": 12, "metricTypes": { "activeUsers": "TYPE_INTEGER" },
                "rows": [{ "country": "France", "activeUsers": 41 }] })
    );
    call(
        "runRealtimeReport",
        &json!({ "property": "1", "metrics": ["a"], "lastMinutes": 5 }),
        &mut transport,
    )
    .unwrap();
    assert_eq!(
        transport.body(1)["minuteRanges"],
        json!([{ "startMinutesAgo": 4, "endMinutesAgo": 0 }])
    );
    let body = json!({ "property": "1", "metrics": ["a"], "minuteRanges": [
        { "startMinutesAgo": 4, "name": "now" }, { "startMinutesAgo": 59, "endMinutesAgo": 25 }] });
    call("runRealtimeReport", &body, &mut transport).unwrap();
    assert_eq!(
        transport.body(2)["minuteRanges"],
        json!([{ "startMinutesAgo": 4, "endMinutesAgo": 0, "name": "now" }, { "startMinutesAgo": 59, "endMinutesAgo": 25 }])
    );
}

#[test]
fn a_realtime_report_the_api_would_refuse_is_refused_first() {
    let range = json!({ "startMinutesAgo": 4 });
    for (body, message) in [
        (json!({ "metrics": [] }), "metrics: give 1 to 10".to_owned()),
        (
            json!({ "metrics": ["a"], "lastMinutes": 0 }),
            "lastMinutes must be 1 to 60".to_owned(),
        ),
        (
            json!({ "metrics": ["a"], "lastMinutes": 61 }),
            "lastMinutes must be 1 to 60".to_owned(),
        ),
        (
            json!({ "metrics": ["a"], "lastMinutes": 5, "minuteRanges": [range] }),
            "give lastMinutes or minuteRanges, not both".to_owned(),
        ),
        (
            json!({ "metrics": ["a"], "minuteRanges": [] }),
            "minuteRanges: give 1 to 2".to_owned(),
        ),
        (
            json!({ "metrics": ["a"], "minuteRanges": [range, range, range] }),
            "minuteRanges: give 1 to 2".to_owned(),
        ),
        (
            json!({ "metrics": ["a"], "minuteRanges": [{ "startMinutesAgo": 60 }] }),
            "minuteRanges: startMinutesAgo must be at most 59 and at least endMinutesAgo"
                .to_owned(),
        ),
        (
            json!({ "metrics": ["a"], "minuteRanges": [{ "startMinutesAgo": 3, "endMinutesAgo": 4 }] }),
            "minuteRanges: startMinutesAgo must be at most 59 and at least endMinutesAgo"
                .to_owned(),
        ),
    ] {
        let mut transport = FakeTransport::default();
        assert_eq!(
            invalid_of(call("runRealtimeReport", &body, &mut transport)),
            message,
            "{body}"
        );
    }
}
