// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use mesher_connectors_kit::fake::{FakeTransport, response};
use serde_json::json;

use super::{answering, line_of, ok, refused};

#[test]
fn reports_refuse_bad_periods_and_sizes() {
    for (tool, body, part) in [
        (
            "getCheckReport",
            json!({ "checkId": 1, "resolution": "minute" }),
            "resolution \"minute\"",
        ),
        (
            "getCheckReport",
            json!({ "checkId": 1, "from": "soon" }),
            "from \"soon\" is not a time",
        ),
        (
            "getCheckReport",
            json!({ "checkId": 1, "to": "soon" }),
            "to \"soon\" is not a time",
        ),
        (
            "getCheckResults",
            json!({ "checkId": 1, "from": "now" }),
            "must be before to",
        ),
        (
            "getCheckResults",
            json!({ "checkId": 1, "limit": 1001 }),
            "limit must be from 1 to 1000",
        ),
        (
            "getCheckResults",
            json!({ "checkId": 1, "offset": 50000 }),
            "offset must be from 0 to 43200",
        ),
        (
            "getCheckResults",
            json!({ "checkId": 1, "status": ["sideways"] }),
            "status \"sideways\"",
        ),
        ("listAlerts", json!({ "to": "never" }), "to \"never\""),
        (
            "listAlerts",
            json!({ "limit": 0 }),
            "limit must be from 1 to 1000",
        ),
        (
            "listAlerts",
            json!({ "status": ["lost"] }),
            "status \"lost\"",
        ),
        ("listAlerts", json!({ "via": ["pigeon"] }), "via \"pigeon\""),
    ] {
        refused(tool, &body, part);
    }
}

#[test]
fn a_long_report_is_by_week_and_may_leave_out_its_intervals() {
    let mut transport = answering(&[
        json!({}),
        json!({}),
        json!({ "summary": { "weeks": [{ "starttime": 1 }] } }),
    ]);
    let answer = ok(
        "getCheckReport",
        &json!({ "checkId": 1, "from": "90daysAgo", "includeIntervals": false }),
        &mut transport,
    );
    assert_eq!(answer["resolution"], "week");
    assert!(answer.get("intervals").is_none());
    assert!(answer.get("uptimePercent").is_none(), "nothing known");
    assert!(answer.get("averageResponseMs").is_none());

    let mut transport = answering(&[json!({}), json!({}), json!({})]);
    let answer = ok(
        "getCheckReport",
        &json!({ "checkId": 1, "resolution": "week" }),
        &mut transport,
    );
    assert_eq!(answer["intervals"], json!([]));
}

#[test]
fn a_transaction_report_counts_unknown_time_and_open_states() {
    let status = json!({ "report": { "states": [
        { "status": "unknown", "from": "2026-12-19T06:00:00Z", "to": "2026-12-19T07:00:00Z" },
        { "status": "down" }
    ] } });
    let performance =
        json!({ "report": { "intervals": [{ "average_response": 0 }, { "from": "bad" }] } });
    let mut transport = answering(&[status, performance]);
    let answer = ok(
        "getCheckReport",
        &json!({ "checkId": 3, "kind": "transaction", "from": "2hoursAgo" }),
        &mut transport,
    );
    assert_eq!(answer["unknownSeconds"], 3600);
    assert_eq!(
        answer["downSeconds"], 7200,
        "an open state spans the period"
    );
    assert!(answer.get("averageResponseMs").is_none());
    assert_eq!(answer["intervals"], json!([{ "averageResponseMs": 0 }, {}]));
    assert!(answer.get("name").is_none());
}

#[test]
fn results_and_alerts_filter_and_page() {
    let mut transport = answering(&[json!({ "results": [] }), json!({})]);
    let answer = ok(
        "getCheckResults",
        &json!({ "checkId": 1, "probeIds": [33, 64], "status": [] }),
        &mut transport,
    );
    assert_eq!(
        line_of(&transport, 0),
        "GET results/1?from=1797580800&to=1797667200&limit=100&offset=0&probes=33%2C64"
    );
    assert!(answer.get("nextOffset").is_none());

    let mut transport = answering(&[
        json!({ "actions": { "alerts": [{ "checkid": 9, "charged": false }] } }),
        json!({ "checks": [{ "id": "x" }] }),
    ]);
    let answer = ok(
        "listAlerts",
        &json!({ "limit": 1, "offset": 4, "via": ["sms"], "status": [], "checkIds": [] }),
        &mut transport,
    );
    assert_eq!(
        line_of(&transport, 0),
        "GET actions?from=1797062400&to=1797667200&limit=1&offset=4&via=sms"
    );
    assert_eq!(answer["nextOffset"], 5);
    assert_eq!(
        answer["alerts"][0],
        json!({ "checkId": 9, "charged": false })
    );
}

#[test]
fn maintenance_refuses_bad_windows_before_sending() {
    for (tool, body, part) in [
        (
            "listMaintenance",
            json!({ "from": "soon" }),
            "from \"soon\"",
        ),
        ("listMaintenance", json!({ "to": "soon" }), "to \"soon\""),
        (
            "listMaintenance",
            json!({ "to": "yesterday" }),
            "must be before to",
        ),
        (
            "scheduleMaintenance",
            json!({ "windowId": 1, "description": "x" }),
            "updateMaintenance changes one",
        ),
        (
            "scheduleMaintenance",
            json!({ "occurrenceId": 1 }),
            "updateMaintenance changes one",
        ),
        (
            "scheduleMaintenance",
            json!({ "from": "now", "to": "1hoursAgo" }),
            "description is missing",
        ),
        (
            "scheduleMaintenance",
            json!({ "description": "x", "to": "tomorrow" }),
            "from is missing",
        ),
        (
            "scheduleMaintenance",
            json!({ "description": "x", "from": "now" }),
            "to is missing",
        ),
        (
            "scheduleMaintenance",
            json!({ "description": " ", "from": "now", "to": "now" }),
            "description is empty",
        ),
        (
            "scheduleMaintenance",
            json!({ "description": "x", "from": "soon", "to": "now" }),
            "from \"soon\"",
        ),
        (
            "scheduleMaintenance",
            json!({ "description": "x", "from": "yesterday", "to": "now" }),
            "from (2026-12-18T00:00:00Z) is past",
        ),
        (
            "scheduleMaintenance",
            json!({ "description": "x", "from": "2026-12-25", "to": "2026-12-24" }),
            "to must be after from",
        ),
        (
            "scheduleMaintenance",
            json!({ "description": "x", "from": "2026-12-25", "to": "now" }),
            "to must be after from",
        ),
        (
            "scheduleMaintenance",
            json!({ "description": "x", "from": "now", "to": "2026-12-25", "recurrence": "hourly" }),
            "recurrence \"hourly\"",
        ),
        (
            "updateMaintenance",
            json!({ "windowId": 1 }),
            "nothing to change",
        ),
        (
            "updateMaintenance",
            json!({ "windowId": 1, "to": "soon" }),
            "to \"soon\"",
        ),
        (
            "updateMaintenance",
            json!({ "description": "x" }),
            "give windowId",
        ),
        (
            "updateMaintenance",
            json!({ "windowId": 1, "occurrenceId": 2, "description": "x" }),
            "give windowId",
        ),
        (
            "updateMaintenance",
            json!({ "occurrenceId": 2, "description": "x" }),
            "takes only from and to, not description",
        ),
        (
            "deleteMaintenance",
            json!({ "windowIds": [] }),
            "windowIds or occurrenceIds",
        ),
    ] {
        refused(tool, &body, part);
    }
}

#[test]
fn a_window_from_now_says_when_now_was() {
    let mut transport = answering(&[json!({ "maintenance": { "id": 5 } })]);
    let answer = ok(
        "scheduleMaintenance",
        &json!({ "description": "Hotfix", "from": "now", "to": "2026-12-19T09:00:00Z" }),
        &mut transport,
    );
    assert_eq!(transport.body(0)["from"], 1);
    assert_eq!(answer["window"]["from"], "2026-12-19T08:00:00Z");
    assert_eq!(answer["window"]["recurrence"], "none");
    assert_eq!(answer["window"]["checkIds"], json!([]));
}

#[test]
fn deleting_occurrences_reports_a_refusal() {
    let mut transport = FakeTransport::new([Ok(response(
        400,
        r#"{"error":{"statuscode":400,"statusdesc":"Bad Request","errormessage":"Only future occurrences can be deleted"}}"#,
    ))]);
    let answer = ok(
        "deleteMaintenance",
        &json!({ "occurrenceIds": [455, 456] }),
        &mut transport,
    );
    assert_eq!(
        line_of(&transport, 0),
        "DELETE maintenance.occurrences?occurenceids=455%2C456"
    );
    assert_eq!(
        answer["results"],
        json!([{ "occurrenceIds": [455, 456], "error": "Pingdom answered 400: Only future occurrences can be deleted" }])
    );
}

#[test]
fn run_test_refuses_before_sending() {
    for (body, part) in [
        (json!({ "target": " " }), "target is empty"),
        (
            json!({ "target": "a.example.com", "type": "smoke" }),
            "type \"smoke\"",
        ),
        (json!({ "target": "https:///x" }), "names no host"),
        (
            json!({ "target": "a.example.com", "type": "traceroute", "region": "EU" }),
            "give probeId, not region",
        ),
        (
            json!({ "target": "a.example.com", "region": "mars" }),
            "region \"MARS\"",
        ),
    ] {
        refused("runTest", &body, part);
    }
}

#[test]
fn run_test_reads_hosts_ports_and_the_type() {
    let mut transport = answering(&[json!({ "result": { "status": "down" } })]);
    let answer = ok(
        "runTest",
        &json!({ "target": "db.example.com:5432", "type": "tcp", "probeId": 33, "stringToSend": "hi", "stringToExpect": "ok" }),
        &mut transport,
    );
    assert_eq!(
        line_of(&transport, 0),
        "GET single?host=db.example.com&probeid=33&type=tcp&port=5432&stringtosend=hi&stringtoexpect=ok"
    );
    assert_eq!(answer["status"], "down");

    let mut transport = answering(&[json!({})]);
    ok(
        "runTest",
        &json!({ "target": "HTTP://a.example.com", "port": 8080, "region": "na" }),
        &mut transport,
    );
    assert_eq!(
        line_of(&transport, 0),
        "GET single?host=a.example.com&type=http&probe_filters=region%3A%20NA&url=%2F&encryption=false&port=8080"
    );

    let mut transport = answering(&[json!({})]);
    let answer = ok(
        "runTest",
        &json!({ "target": "a.example.com:x" }),
        &mut transport,
    );
    assert_eq!(
        line_of(&transport, 0),
        "GET single?host=a.example.com%3Ax&type=ping"
    );
    assert_eq!(
        answer,
        json!({ "target": "a.example.com:x", "type": "ping" })
    );

    let mut transport = answering(&[json!({})]);
    ok(
        "runTest",
        &json!({ "target": "example.com", "type": "dns", "nameserver": "8.8.8.8", "expectedIp": "1.2.3.4", "shouldContain": "a", "shouldNotContain": "b" }),
        &mut transport,
    );
    assert!(
        line_of(&transport, 0)
            .ends_with("&shouldcontain=a&shouldnotcontain=b&nameserver=8.8.8.8&expectedip=1.2.3.4")
    );
}

#[test]
fn get_account_may_list_inactive_probes() {
    let mut transport = answering(&[json!({}), json!({})]);
    let answer = ok(
        "getAccount",
        &json!({ "includeInactiveProbes": true }),
        &mut transport,
    );
    assert_eq!(line_of(&transport, 1), "GET probes");
    assert_eq!(answer["probeCount"], 0);
}
