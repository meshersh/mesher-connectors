// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use serde_json::{Value, json};

use crate::tests::{
    answering, bulk_of, call, error_of, fails_at_every_step, field, get, method, ok, refused,
};

/// A visit as `Live.getLastVisitsDetails` answers it.
fn visit() -> Value {
    json!({
        "idVisit": 24938813, "visitorId": "0e57d0683cda3c6a", "userId": false,
        "firstActionTimestamp": 1797665489, "lastActionDateTime": "2026-12-19 07:31:30",
        "visitDuration": 95, "actions": 3, "visitorType": "returningCustomer", "visitCount": 4,
        "visitConverted": 1, "visitEcommerceStatus": "ordered", "totalEcommerceRevenue": "79.50",
        "referrerTypeName": "Search Engines", "referrerName": "Google", "referrerKeyword": "",
        "country": "France", "city": "Lyon", "deviceType": "Smartphone", "languageCode": "fr-fr",
        "actionDetails": [
            { "type": "action", "url": "https://shop.example.com/fins/", "pageTitle": "Fins",
              "timestamp": 1797665489, "timeSpent": 40, "dimension2": null },
            { "type": "event", "eventCategory": "Video", "eventAction": "Play", "eventValue": 3 },
            { "type": "ecommerceOrder", "orderId": "A-10293", "revenue": 79.5,
              "itemDetails": [{ "itemSKU": "FIN-42", "price": 79.5, "quantity": 1 }] }
        ]
    })
}

#[test]
fn the_log_gives_visits_with_actions_and_the_realtime_counters() {
    let answers = json!([[visit()], [{ "visits": 272, "actions": 522, "visitors": 240, "visitsConverted": 31 }]]);
    let mut transport = answering(&[answers.to_string()]);
    let answer = ok(
        "getVisitorLog",
        &json!({ "siteId": 1, "segment": "visitEcommerceStatus==ordered", "period": "day",
                 "date": "today", "minTimestamp": 1797660000, "limit": 5 }),
        &mut transport,
    );
    let calls = bulk_of(&transport, 0);
    assert_eq!(get(&calls[0], "method"), Some("Live.getLastVisitsDetails"));
    assert_eq!(get(&calls[0], "filter_limit"), Some("5"));
    assert_eq!(
        get(&calls[0], "segment"),
        Some("visitEcommerceStatus==ordered")
    );
    assert_eq!(get(&calls[0], "date"), Some("today"));
    assert_eq!(get(&calls[0], "minTimestamp"), Some("1797660000"));
    assert_eq!(get(&calls[0], "doNotFetchActions"), None);
    assert_eq!(get(&calls[1], "method"), Some("Live.getCounters"));
    assert_eq!(get(&calls[1], "lastMinutes"), Some("30"));
    assert_eq!(
        answer["realtime"],
        json!({ "visits": 272, "actions": 522, "visitors": 240, "visitsConverted": 31, "minutes": 30 })
    );
    assert_eq!(answer["count"], 1);
    let first = &answer["visits"][0];
    assert_eq!(first["visitId"], 24938813);
    assert!(first.get("userId").is_none(), "false is no user id");
    assert!(first.get("referrerKeyword").is_none(), "blank is left out");
    assert_eq!(first["converted"], true);
    assert_eq!(first["ecommerceRevenue"], 79.5);
    assert_eq!(first["language"], "fr-fr");
    assert_eq!(first["actionDetails"][0]["title"], "Fins");
    assert_eq!(first["actionDetails"][0]["timeSpentSeconds"], 40);
    assert_eq!(first["actionDetails"][1]["eventValue"], 3.0);
    assert_eq!(first["actionDetails"][2]["items"][0]["itemSKU"], "FIN-42");
}

#[test]
fn the_log_can_leave_out_actions_and_counters() {
    let mut transport = answering(&[json!([[visit()]]).to_string()]);
    let answer = ok(
        "getVisitorLog",
        &json!({ "siteId": 1, "includeActions": false, "realtimeMinutes": 0, "date": "2026-12-18" }),
        &mut transport,
    );
    let calls = bulk_of(&transport, 0);
    assert_eq!(calls.len(), 1);
    assert_eq!(get(&calls[0], "doNotFetchActions"), Some("1"));
    assert_eq!(get(&calls[0], "period"), Some("day"));
    assert_eq!(get(&calls[0], "filter_limit"), Some("20"));
    assert!(answer.get("realtime").is_none());
    assert!(answer["visits"][0].get("actionDetails").is_none());
    let mut transport = answering(&[json!([[], []]).to_string()]);
    let answer = ok("getVisitorLog", &json!({ "siteId": 1 }), &mut transport);
    assert_eq!(answer["realtime"], json!({ "minutes": 30 }));
    assert_eq!(get(&bulk_of(&transport, 0)[0], "date"), None);
    fails_at_every_step(
        "getVisitorLog",
        &json!({ "siteId": 1 }),
        &[json!([[], []]).to_string()],
    );
}

#[test]
fn a_visitor_id_gives_the_profile() {
    let profile = json!({
        "visitorId": "0e57d0683cda3c6a", "userId": "jane@example.com", "totalVisits": 45,
        "totalVisitDuration": 3600, "totalActions": 120, "totalPageViews": 100,
        "totalEcommerceRevenue": 79.5, "firstVisit": { "date": 1765611495, "daysAgo": 371 },
        "hasMoreVisits": false, "lastVisits": [visit()]
    });
    let mut transport = answering(&[profile.to_string()]);
    let answer = ok(
        "getVisitorLog",
        &json!({ "siteId": 1, "visitorId": " 0E57D0683CDA3C6A ", "limit": 3, "segment": "x==1" }),
        &mut transport,
    );
    assert_eq!(method(&transport, 0), "Live.getVisitorProfile");
    assert_eq!(
        field(&transport, 0, "visitorId").as_deref(),
        Some("0E57D0683CDA3C6A")
    );
    assert_eq!(field(&transport, 0, "limitVisits").as_deref(), Some("3"));
    assert_eq!(field(&transport, 0, "segment").as_deref(), Some("x==1"));
    let profile = &answer["profile"];
    assert_eq!(profile["userId"], "jane@example.com");
    assert_eq!(profile["totalVisitDurationSeconds"], 3600);
    assert_eq!(profile["totalPageviews"], 100);
    assert_eq!(profile["firstVisit"]["daysAgo"], 371);
    assert_eq!(profile["hasMoreVisits"], false);
    assert_eq!(profile["visits"][0]["visitId"], 24938813);
    let mut transport = answering(&[json!([]).to_string()]);
    assert_eq!(
        error_of(call(
            "getVisitorLog",
            &json!({ "siteId": 1, "visitorId": "0e57d0683cda3c6a" }),
            &mut transport
        )),
        "Matomo has no visitor 0e57d0683cda3c6a on site 1"
    );
}

#[test]
fn the_log_refuses_bad_limits_minutes_dates_and_visitor_ids() {
    for (body, part) in [
        (json!({ "limit": 0 }), "limit must be 1 to 100"),
        (json!({ "limit": 101 }), "limit must be 1 to 100"),
        (
            json!({ "realtimeMinutes": 2881 }),
            "realtimeMinutes must be 0 to 2880",
        ),
        (
            json!({ "period": "week", "date": "x y" }),
            "is not a Matomo date",
        ),
        (json!({ "visitorId": "jane" }), "is not a Matomo visitor id"),
        (
            json!({ "visitorId": "0e57d0683cda3c6z" }),
            "is not a Matomo visitor id",
        ),
    ] {
        refused("getVisitorLog", &body, part);
    }
}
