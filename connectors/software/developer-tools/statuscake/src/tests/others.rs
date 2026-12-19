// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use mesher_connectors_kit::fake::FakeTransport;
use serde_json::{Value, json};

use super::{NOW, answering, form_of, line_of, ok, page, refused};

#[test]
fn history_refuses_bad_kinds_periods_and_sections() {
    for (body, part) in [
        (
            json!({ "kind": "ssl", "checkId": 1 }),
            "ssl checks keep no history here",
        ),
        (json!({ "checkId": "x" }), "checkId must be an id"),
        (
            json!({ "checkId": 1, "to": "soon" }),
            "to \"soon\" is not a time",
        ),
        (
            json!({ "checkId": 1, "from": "soon" }),
            "from \"soon\" is not a time",
        ),
        (
            json!({ "checkId": 1, "from": "now", "to": "1hoursAgo" }),
            "from (2026-12-19T08:00:00Z) must be before to (2026-12-19T07:00:00Z)",
        ),
        (
            json!({ "kind": "pagespeed", "checkId": 1, "include": ["periods"] }),
            "include \"periods\" is not one of results for a pagespeed check",
        ),
        (
            json!({ "checkId": 1, "limit": 0 }),
            "limit must be from 1 to 1000, not 0",
        ),
    ] {
        refused("getCheckHistory", &body, part);
    }
}

/// `n` down periods, newest first, ending before `before`.
fn periods(n: i64, before: i64) -> Vec<Value> {
    (1..=n)
        .map(|at| {
            let start = before - at * 60;
            json!({ "created_at": start.to_string(), "ended_at": (start + 30).to_string(), "status": "down" })
        })
        .collect()
}

#[test]
fn history_follows_next_links_and_says_what_is_left() {
    let next =
        |before: i64| json!({ "next": format!("https://api.statuscake.com/v1/x?before={before}") });
    let mut answers = Vec::new();
    let mut before = NOW;
    for _ in 0..10 {
        let data = periods(100, before);
        before -= 100 * 60;
        answers.push(json!({ "data": data, "links": next(before) }));
    }
    answers.push(json!({ "data": [{ "id": "1" }, { "id": "2" }], "links": next(NOW - 60) }));
    answers.push(json!({ "data": [{ "id": "3" }], "links": {} }));
    let mut transport = answering(&answers);
    let answer = ok(
        "getCheckHistory",
        &json!({ "checkId": 7, "from": "30daysAgo", "include": ["periods", "alerts"], "limit": 3 }),
        &mut transport,
    );
    assert_eq!(transport.sent.len(), 12, "no earlier period when truncated");
    assert!(line_of(&transport, 1).ends_with(&format!("before={}", NOW - 6000)));
    assert!(line_of(&transport, 11).starts_with("GET uptime/7/alerts?limit=1&"));
    assert_eq!(
        answer["alerts"][2],
        json!({ "id": "3" }),
        "a next link no earlier is the end"
    );
    assert_eq!(answer["periods"].as_array().unwrap().len(), 1000);
    assert_eq!(answer["outages"], 1000);
    assert_eq!(answer["downSeconds"], 30_000);
    assert_eq!(answer["alerts"].as_array().unwrap().len(), 3);
    assert_eq!(answer["more"], json!(["periods"]));

    let mut transport = answering(&[
        json!({ "data": [{ "id": "1" }], "links": next(NOW - 5) }),
        json!({ "data": [], "links": next(NOW - 9) }),
    ]);
    let answer = ok(
        "getCheckHistory",
        &json!({ "checkId": 7, "include": ["alerts", "results"], "limit": 1 }),
        &mut transport,
    );
    assert_eq!(
        answer["more"],
        json!(["alerts"]),
        "an empty page is the end"
    );
    assert!(answer.get("averageResponseMs").is_none());
    assert!(answer.get("aggregates").is_none());
}

#[test]
fn uptime_counts_only_what_lies_in_the_period() {
    let from = NOW - 3600;
    let mut transport = answering(&[
        json!({ "data": [
            { "status": "up" },
            { "created_at": (NOW - 600).to_string(), "status": "up" },
            { "created_at": (NOW - 1200).to_string(), "ended_at": (NOW - 600).to_string(), "status": "down" }
        ] }),
        json!({ "data": [{ "created_at": (from - 100).to_string(), "ended_at": (from - 50).to_string(), "status": "down" }] }),
    ]);
    let answer = ok(
        "getCheckHistory",
        &json!({ "checkId": 7, "from": from.to_string(), "include": ["periods"] }),
        &mut transport,
    );
    assert_eq!(
        line_of(&transport, 1),
        format!("GET uptime/7/periods?limit=1&after=0&before={from}")
    );
    assert_eq!(
        answer["periods"].as_array().unwrap().len(),
        2,
        "the earlier one ended before"
    );
    assert_eq!(answer["downSeconds"], 600);
    assert_eq!(answer["uptimePercent"], 50.0, "known from the first period");

    let mut transport = answering(&[json!({ "data": [] }), json!({ "data": [] })]);
    let answer = ok(
        "getCheckHistory",
        &json!({ "checkId": 7, "include": ["periods"] }),
        &mut transport,
    );
    assert!(answer.get("uptimePercent").is_none(), "nothing known");
    assert_eq!(answer["outages"], 0);
}

#[test]
fn maintenance_refuses_bad_windows() {
    let full = |extra: Value| {
        let mut body = json!({ "name": "w", "startAt": "2026-12-20T01:00", "endAt": "2026-12-20T02:00",
                               "timezone": "UTC", "tags": ["web"] });
        body.as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        body
    };
    for (tool, body, part) in [
        (
            "listMaintenanceWindows",
            json!({ "state": "done" }),
            "state \"done\"",
        ),
        (
            "saveMaintenanceWindow",
            json!({ "windowId": "x" }),
            "windowId must be an id",
        ),
        (
            "saveMaintenanceWindow",
            json!({ "windowId": 3 }),
            "nothing to change",
        ),
        (
            "saveMaintenanceWindow",
            json!({}),
            "a new maintenance window needs name, startAt, endAt, timezone, checkIds or tags",
        ),
        (
            "saveMaintenanceWindow",
            full(json!({ "tags": [" "], "checkIds": [] })),
            "needs checkIds or tags",
        ),
        (
            "saveMaintenanceWindow",
            full(json!({ "startAt": "tomorrow" })),
            "startAt \"tomorrow\" is not a local date-time",
        ),
        (
            "saveMaintenanceWindow",
            full(json!({ "endAt": "2026-12-20T02:00:00+01:00" })),
            "endAt \"2026-12-20T02:00:00+01:00\" is not a local date-time",
        ),
        (
            "saveMaintenanceWindow",
            full(json!({ "endAt": "2026-12-20T00:00:00" })),
            "startAt (2026-12-20T01:00:00Z) must be before endAt (2026-12-20T00:00:00Z)",
        ),
        (
            "saveMaintenanceWindow",
            full(json!({ "checkIds": ["x"] })),
            "checkIds must be an id",
        ),
        (
            "saveMaintenanceWindow",
            full(json!({ "name": " " })),
            "name is empty",
        ),
        (
            "saveMaintenanceWindow",
            full(json!({ "timezone": "" })),
            "timezone is empty",
        ),
        (
            "saveMaintenanceWindow",
            full(json!({ "repeatInterval": "weekly" })),
            "repeatInterval \"weekly\" is not one of never, 1d, 1w, 2w, 1m",
        ),
        (
            "deleteMaintenanceWindows",
            json!({ "windowIds": [] }),
            "windowIds is empty",
        ),
    ] {
        refused(tool, &body, part);
    }
}

#[test]
fn a_repeating_window_by_tag_and_a_long_list() {
    let mut transport = FakeTransport::answering([
        (201, r#"{"data":{"new_id":12}}"#),
        (500, r#"{"message":"Try later"}"#),
    ]);
    let answer = ok(
        "saveMaintenanceWindow",
        &json!({ "name": "Weekly", "startAt": "2026-12-20T01:00Z", "endAt": "2026-12-20T02:30",
                 "timezone": "Europe/Paris", "repeatInterval": " 1w ", "tags": ["web"] }),
        &mut transport,
    );
    assert_eq!(
        form_of(&transport, 0),
        "name=Weekly&start_at=2026-12-20T01%3A00%3A00Z&end_at=2026-12-20T02%3A30%3A00Z&\
         timezone=Europe%2FParis&repeat_interval=1w&tags[]=web"
    );
    assert_eq!(answer["window"], json!({ "id": "12" }));
    assert_eq!(answer["readError"], "StatusCake answered 500: Try later");

    let full = json!({ "data": [{ "id": "1", "tests": ["5"] }], "metadata": { "page_count": 11 } });
    let mut transport = answering(&vec![full; 10]);
    let answer = ok("listMaintenanceWindows", &json!({}), &mut transport);
    assert_eq!(answer["truncated"], true);
    assert_eq!(
        answer["windows"][0],
        json!({ "id": "1", "checkIds": ["5"] })
    );
}

#[test]
fn contact_groups_refuse_bad_contacts() {
    for (tool, body, part) in [
        (
            "saveContactGroup",
            json!({ "groupId": "x" }),
            "groupId must be an id",
        ),
        ("saveContactGroup", json!({ "name": "" }), "name is empty"),
        (
            "saveContactGroup",
            json!({ "name": "a", "emailAddresses": ["nope"] }),
            "emailAddresses holds \"nope\"",
        ),
        (
            "saveContactGroup",
            json!({ "name": "a", "mobileNumbers": ["call me"] }),
            "mobileNumbers holds \"callme\"",
        ),
        (
            "saveContactGroup",
            json!({ "name": "a", "integrations": ["slack"] }),
            "integrations must be an id",
        ),
        (
            "saveContactGroup",
            json!({ "name": "a", "pingUrl": "ftp://x" }),
            "pingUrl \"ftp://x\" must be an http(s) URL",
        ),
        (
            "saveContactGroup",
            json!({ "emailAddresses": ["a@example.com"] }),
            "a new contact group needs a name",
        ),
        (
            "saveContactGroup",
            json!({ "groupId": 3 }),
            "nothing to change",
        ),
        (
            "deleteContactGroups",
            json!({ "groupIds": [] }),
            "groupIds is empty",
        ),
        (
            "deleteContactGroups",
            json!({ "groupIds": ["x"] }),
            "groupIds must be an id",
        ),
        (
            "deleteMaintenanceWindows",
            json!({ "windowIds": [-1] }),
            "windowIds must be an id",
        ),
        (
            "listLocations",
            json!({ "kind": "ssl" }),
            "kind \"ssl\" is not one of uptime, pagespeed",
        ),
    ] {
        refused(tool, &body, part);
    }
}

#[test]
fn a_group_change_clears_lists_and_its_webhook() {
    let mut transport = FakeTransport::answering([(204, ""), (200, r#"{"data":{"id":"4"}}"#)]);
    ok(
        "saveContactGroup",
        &json!({ "groupId": 4, "integrations": [8, "9"], "mobileNumbers": [], "pingUrl": " " }),
        &mut transport,
    );
    assert_eq!(line_of(&transport, 0), "PUT contact-groups/4");
    assert_eq!(
        form_of(&transport, 0),
        "mobile_numbers[]=&integrations[]=8&integrations[]=9&ping_url="
    );

    let full = json!({ "data": [{ "id": "1", "name": "Ops" }, { "id": "2" }], "metadata": { "page_count": 11 } });
    let mut transport = answering(&vec![full; 10]);
    let answer = ok(
        "listContactGroups",
        &json!({ "search": "OPS" }),
        &mut transport,
    );
    assert_eq!(answer["total"], 10);
    assert_eq!(answer["truncated"], true);

    let mut transport = answering(&[
        json!({ "data": [{ "region_code": "b" }, { "region_code": "a" }, { "region_code": "b" }, {}] }),
    ]);
    let answer = ok(
        "listLocations",
        &json!({ "regionCode": " " }),
        &mut transport,
    );
    assert_eq!(line_of(&transport, 0), "GET uptime-locations");
    assert_eq!(answer["regionCodes"], json!(["a", "b"]));
}

#[test]
fn ssl_checks_without_an_expiry_have_no_days_left() {
    let mut transport = answering(&[page(&[
        json!({ "id": "1", "valid_until": "soon", "mixed_content": [] }),
    ])]);
    let answer = ok("listChecks", &json!({ "kinds": ["ssl"] }), &mut transport);
    assert_eq!(
        answer["checks"][0],
        json!({ "kind": "ssl", "id": "1", "validUntil": "soon" })
    );
}
