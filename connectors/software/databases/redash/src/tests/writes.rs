// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use super::*;

/// A query as Redash answers a write.
fn saved_query() -> Value {
    json!({ "id": 12, "name": "Revenue", "options": { "parameters": [
        { "name": "region", "type": "enum", "enumOptions": ["EU", "US"] },
        { "name": "since", "type": "date", "enumOptions": "" }
    ] }, "schedule": { "interval": null } })
}

#[test]
fn a_new_query_stays_a_draft_and_schedules_take_every_form() {
    let mut transport = answering(&[saved_query()]);
    let body = json!({ "name": "Revenue", "sql": "select 1", "dataSourceId": "1",
                       "description": " Per region ", "tags": [" sales ", ""],
                       "schedule": { "every": "2w", "at": "07:30", "weekday": "monday", "until": "2027-06-30" } });
    let answer = ok("saveQuery", &body, &mut transport);
    assert_eq!(answer["action"], "created");
    assert_eq!(
        answer["query"]["parameters"],
        json!([{ "name": "region", "type": "enum", "options": ["EU", "US"] },
               { "name": "since", "type": "date" }])
    );
    assert_eq!(answer["query"].get("schedule"), None);
    assert_eq!(
        transport.body(0),
        json!({ "name": "Revenue", "query": "select 1", "data_source_id": 1,
                "description": "Per region", "tags": ["sales"],
                "schedule": { "interval": 1_209_600, "time": "07:30", "day_of_week": "Monday",
                              "until": "2027-06-30" } })
    );
    for (every, seconds) in [
        (json!("90s"), 90),
        (json!("90"), 90),
        (json!("30m"), 1800),
        (json!(" 2 h "), 7200),
        (json!(600), 600),
    ] {
        let mut transport = answering(&[saved_query()]);
        let body = json!({ "queryId": 12, "schedule": { "every": every } });
        ok("saveQuery", &body, &mut transport);
        assert_eq!(
            transport.body(0)["schedule"]["interval"],
            seconds,
            "{every}"
        );
    }
    let mut transport = answering(&[json!({ "id": 12 }), saved_query()]);
    let body = json!({ "queryId": 12, "parameters": [
        { "name": "pick", "type": "query", "queryId": 30 },
        { "name": "n", "type": "number" }
    ] });
    ok("saveQuery", &body, &mut transport);
    assert_eq!(
        transport.body(1)["options"],
        json!({ "parameters": [
            { "name": "pick", "title": "pick", "type": "query", "queryId": 30 },
            { "name": "n", "title": "n", "type": "number" }
        ] })
    );
}

#[test]
fn archived_queries_and_your_own_dashboards_have_their_own_lists() {
    let page = json!({ "count": 0, "page": 1, "page_size": 25, "results": [] });
    let mut transport = answering(std::slice::from_ref(&page));
    let answer = ok(
        "listQueries",
        &json!({ "archived": true, "search": " " }),
        &mut transport,
    );
    assert_eq!(
        answer,
        json!({ "count": 0, "page": 1, "more": false, "queries": [] })
    );
    assert_eq!(
        line_of(&transport, 0),
        "GET api/queries/archive?page=1&page_size=25"
    );
    let more = json!({ "count": 30, "page": 1, "page_size": 25, "results": [{ "id": 5 }] });
    let mut transport = answering(&[more]);
    let answer = ok("listDashboards", &json!({ "mine": false }), &mut transport);
    assert_eq!(answer["more"], true);
    assert_eq!(
        answer["dashboards"][0],
        json!({ "id": 5, "tags": [], "draft": false, "archived": false,
                "url": "https://redash.example.com/dashboards/5-" })
    );
}

#[test]
fn alerts_filter_by_state_query_and_name() {
    let alert = |id: u64, state: &str, query: u64, name: &str| {
        json!({ "id": id, "name": name, "state": state, "query": { "id": query, "name": "q" },
                "options": { "column": "n", "op": "==", "value": "down" } })
    };
    let all = json!([
        alert(1, "ok", 12, "Revenue drop"),
        alert(2, "unknown", 14, "Few orders"),
        alert(3, "ok", 14, "Orders spike"),
        { "id": 4, "state": "ok", "query": null, "options": {} }
    ]);
    for (filter, ids) in [
        (json!({ "state": "ok" }), json!([1, 3, 4])),
        (json!({ "state": "unknown" }), json!([2])),
        (json!({ "queryId": "14" }), json!([2, 3])),
        (json!({ "search": "ORDERS", "state": "ok" }), json!([3])),
    ] {
        let mut transport = answering(std::slice::from_ref(&all));
        let answer = ok("listAlerts", &filter, &mut transport);
        let got: Vec<&Value> = answer["alerts"]
            .as_array()
            .unwrap()
            .iter()
            .map(|alert| &alert["id"])
            .collect();
        assert_eq!(json!(got), ids, "{filter}");
    }
    let mut transport = answering(std::slice::from_ref(&all));
    let answer = ok("listAlerts", &json!({}), &mut transport);
    assert_eq!(
        answer["alerts"][0]["condition"],
        "n == down in the first row"
    );
    assert_eq!(
        answer["alerts"][3],
        json!({ "id": 4, "state": "ok", "condition": "  null in the first row", "selector": "first",
                "muted": false, "url": "https://redash.example.com/alerts/4" })
    );
}

#[test]
fn alerts_take_every_operator_and_selector() {
    for (op, selector) in [
        (">", "max"),
        (">=", "min"),
        ("<", "first"),
        ("<=", "max"),
        ("==", "min"),
        ("!=", "first"),
    ] {
        let mut transport = answering(&[
            json!({ "id": 4, "options": { "muted": true } }),
            json!({ "id": 4 }),
        ]);
        let body = json!({ "alertId": 4, "op": op, "selector": selector, "value": "down",
                           "rearm": 0, "customBody": "{{ALERT_STATUS}}" });
        let answer = ok("saveAlert", &body, &mut transport);
        assert_eq!(answer["action"], "updated");
        assert_eq!(
            transport.body(1),
            json!({ "rearm": null, "options": { "muted": true, "op": op, "value": "down",
                    "selector": selector, "custom_body": "{{ALERT_STATUS}}" } })
        );
    }
    let mut transport = answering(&[json!({ "id": 5, "options": { "column": "n", "op": ">",
        "value": 1, "selector": "max" }, "state": "ok" })]);
    let body =
        json!({ "name": "n", "queryId": 1, "column": "n", "op": ">", "value": 1, "muted": true });
    let answer = ok("saveAlert", &body, &mut transport);
    assert_eq!(answer["alert"]["condition"], "max(n) > 1");
    assert_eq!(transport.body(0)["rearm"], Value::Null);
    assert_eq!(transport.body(0)["options"]["muted"], true);
    assert_eq!(transport.body(0)["options"]["selector"], "first");
}

#[test]
fn a_dashboard_write_says_what_it_cannot_find() {
    let current = json!({ "id": 3, "widgets": [{ "id": 31 }, { "id": 32 }] });
    let mut transport = answering(std::slice::from_ref(&current));
    let text = error_of(call(
        "saveDashboard",
        &json!({ "dashboard": 3, "removeWidgets": [99] }),
        &mut transport,
    ));
    assert_eq!(text, "dashboard 3 has no widget 99: its widgets are 31, 32");
    let mut transport = answering(&[
        json!({ "id": 3, "widgets": [] }),
        json!({ "id": 12, "visualizations": [] }),
    ]);
    let text = error_of(call(
        "saveDashboard",
        &json!({ "dashboard": "3-sales", "addWidgets": [{ "queryId": 12 }] }),
        &mut transport,
    ));
    assert_eq!(text, "query 12 has no visualization to show");
    let mut transport = answering(&[json!({ "id": 3 }), json!({ "id": 3, "widgets": [] })]);
    let answer = ok(
        "saveDashboard",
        &json!({ "dashboard": 3, "publish": false, "tags": [] }),
        &mut transport,
    );
    assert_eq!(answer["action"], "updated");
    assert_eq!(transport.body(0), json!({ "tags": [], "is_draft": true }));
}
