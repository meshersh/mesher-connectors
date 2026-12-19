// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use mesher_connectors_kit::fake::{FakeTransport, response};
use serde_json::{Value, json};

use super::{answering, call, error_of, line_of, ok, refused, upstream_of};
use crate::checks::{masked, setting, transaction_check, uptime_check};

/// Two uptime checks and a transaction check, as the list answers give
/// them.
fn lists() -> [Value; 2] {
    [
        json!({ "checks": [
            { "id": 1, "name": "API", "hostname": "api.example.com", "status": "up", "type": "http" },
            { "id": 2, "name": "Shop", "hostname": "shop.example.com", "status": "down", "type": "http",
              "tags": [{ "name": "web", "type": "u", "count": 1 }] }
        ] }),
        json!({ "checks": [
            { "id": 3, "name": "Login", "active": true, "status": "failing", "type": "script" }
        ] }),
    ]
}

/// A refusal with Pingdom's error body.
fn refusal(status: u16, message: &str) -> String {
    json!({ "error": { "statuscode": status, "statusdesc": "Refused", "errormessage": message } })
        .to_string()
}

#[test]
fn list_checks_filters_by_kind_text_and_limit() {
    let [uptime, transaction] = lists();
    let mut transport = answering(std::slice::from_ref(&uptime));
    let answer = ok(
        "listChecks",
        &json!({ "kind": "uptime", "search": "SHOP" }),
        &mut transport,
    );
    assert_eq!(answer["count"], 1);
    assert_eq!(answer["checks"][0]["id"], 2);
    assert_eq!(transport.sent.len(), 1);

    let mut transport = answering(std::slice::from_ref(&transaction));
    let answer = ok(
        "listChecks",
        &json!({ "kind": "transaction" }),
        &mut transport,
    );
    assert_eq!(answer["checks"][0]["status"], "down");
    assert_eq!(line_of(&transport, 0), "GET tms/check?limit=1000");

    let mut transport = answering(&[uptime, transaction]);
    let answer = ok(
        "listChecks",
        &json!({ "limit": 1, "search": "a" }),
        &mut transport,
    );
    assert_eq!(answer["count"], 2, "{answer}");
    assert_eq!(answer["truncated"], true);
    assert_eq!(answer["byStatus"], json!({ "up": 1, "down": 1 }));
}

#[test]
fn list_checks_refuses_what_pingdom_has_not() {
    refused("listChecks", &json!({ "kind": "web" }), "kind \"web\"");
    refused(
        "listChecks",
        &json!({ "status": ["broken"] }),
        "status \"broken\"",
    );
    refused(
        "listChecks",
        &json!({ "limit": 0 }),
        "limit must be from 1 to 1000",
    );
}

#[test]
fn a_check_that_is_not_an_object_is_unreadable() {
    let mut transport = answering(&[json!({})]);
    let message = upstream_of(call("getCheck", &json!({ "checkId": 1 }), &mut transport));
    assert_eq!(message, "Pingdom sent a check that is not an object");
}

/// Every input `createCheck` refuses before it sends anything.
fn create_refusals() -> Vec<(Value, &'static str)> {
    let go = json!([{ "fn": "go_to" }]);
    vec![
        (
            json!({ "checkId": 1, "type": "http", "name": "x" }),
            "createCheck takes type",
        ),
        (
            json!({ "kind": "uptime", "type": "http", "name": "x" }),
            "createCheck takes type",
        ),
        (json!({ "name": "x" }), "type is missing"),
        (json!({ "type": "http", "name": " " }), "name is empty"),
        (json!({ "type": "http" }), "name is empty"),
        (
            json!({ "type": "http", "name": "x", "host": "a", "addTags": ["b"] }),
            "addTags is for updateCheck",
        ),
        (
            json!({ "type": "transaction", "name": "x", "host": "a" }),
            "a transaction check does not take host",
        ),
        (
            json!({ "type": "transaction", "name": "x" }),
            "steps is missing",
        ),
        (
            json!({ "type": "web", "name": "x" }),
            "type \"web\" is not one of",
        ),
        (
            json!({ "type": "http", "name": "x", "steps": go }),
            "a http check does not take steps",
        ),
        (
            json!({ "type": "tcp", "name": "x", "host": "a", "shouldContain": "b" }),
            "a tcp check does not take shouldContain",
        ),
        (json!({ "type": "http", "name": "x" }), "host is missing"),
        (
            json!({ "type": "tcp", "name": "x", "host": "a" }),
            "port is missing: a tcp check needs it",
        ),
        (
            json!({ "type": "dns", "name": "x", "host": "a", "nameserver": "8.8.8.8" }),
            "expectedIp is missing",
        ),
        (
            json!({ "type": "udp", "name": "x", "host": "a", "port": 53 }),
            "stringToSend is missing",
        ),
        (
            json!({ "type": "httpcustom", "name": "x", "host": "a" }),
            "url is missing",
        ),
    ]
}

/// The rest of what `createCheck` refuses: urls and settings.
fn create_refusals_of_settings() -> Vec<(Value, &'static str)> {
    let go = json!([{ "fn": "go_to" }]);
    vec![
        (
            json!({ "type": "http", "name": "x", "url": "https://a:http/" }),
            "has a port that is not a number",
        ),
        (
            json!({ "type": "http", "name": "x", "url": "https:///x" }),
            "names no host",
        ),
        (
            json!({ "type": "http", "name": "x", "host": "b", "url": "https://a/" }),
            "host \"b\" is not the host of url",
        ),
        (
            json!({ "type": "http", "name": "x", "host": "a", "intervalMinutes": 2 }),
            "intervalMinutes 2 is not one of 1, 5, 15, 30, 60 for uptime checks",
        ),
        (
            json!({ "type": "transaction", "name": "x", "steps": go, "intervalMinutes": 1 }),
            "for transaction checks",
        ),
        (
            json!({ "type": "http", "name": "x", "host": "a", "tags": [""] }),
            "tags \"\": a tag has 1 to 64",
        ),
        (
            json!({ "type": "http", "name": "x", "host": "a", "regions": ["MARS"] }),
            "regions \"MARS\"",
        ),
        (
            json!({ "type": "http", "name": "x", "host": "a", "shouldContain": "a", "shouldNotContain": "b" }),
            "not both",
        ),
        (
            json!({ "type": "http", "name": "x", "host": "a", "username": "u" }),
            "username and password together",
        ),
        (
            json!({ "type": "http", "name": "x", "host": "a", "requestHeaders": { "A:B": "c" } }),
            "requestHeaders \"A:B\"",
        ),
        (
            json!({ "type": "http", "name": "x", "host": "a", "requestHeaders": { "A": 1 } }),
            "requestHeaders \"A\"",
        ),
        (
            json!({ "type": "http", "name": "x", "host": "a", "requestHeaders": { " ": "c" } }),
            "requestHeaders \" \"",
        ),
        (
            json!({ "type": "transaction", "name": "x", "steps": go, "region": "mars" }),
            "region \"mars\"",
        ),
        (
            json!({ "type": "transaction", "name": "x", "steps": go, "severity": "urgent" }),
            "severity \"urgent\"",
        ),
        (
            json!({ "type": "transaction", "name": "x", "steps": [] }),
            "steps is empty",
        ),
        (
            json!({ "type": "transaction", "name": "x", "steps": [{ "fn": " " }] }),
            "steps[0] is not",
        ),
        (
            json!({ "type": "transaction", "name": "x", "steps": [{ "fn": "go_to", "args": [] }] }),
            "steps[0] is not",
        ),
    ]
}

#[test]
fn create_check_refuses_before_sending() {
    for (body, part) in create_refusals()
        .into_iter()
        .chain(create_refusals_of_settings())
    {
        refused("createCheck", &body, part);
    }
}

#[test]
fn create_check_sends_auth_and_hides_the_password() {
    let detail = json!({ "check": { "id": 9, "type": { "smtp": { "port": 25, "username": "u", "password": "p" } } } });
    let mut transport = answering(&[json!({ "check": { "id": 9 } }), detail]);
    let answer = ok(
        "createCheck",
        &json!({ "type": "smtp", "name": "Mail", "host": "mx.example.com", "username": "u", "password": "p" }),
        &mut transport,
    );
    assert_eq!(transport.body(0)["auth"], "u:p");
    assert!(transport.body(0).get("password").is_none());
    assert_eq!(answer["check"]["username"], "u");
    assert!(answer["check"].get("password").is_none(), "{answer}");

    let mut transport = answering(&[json!({ "check": {} })]);
    let message = upstream_of(call(
        "createCheck",
        &json!({ "type": "ping", "name": "P", "host": "a" }),
        &mut transport,
    ));
    assert_eq!(message, "Pingdom sent no id for the new check");

    let mut transport = answering(&[json!({ "name": "x" })]);
    let message = upstream_of(call(
        "createCheck",
        &json!({ "type": "transaction", "name": "x", "steps": [{ "fn": "go_to", "args": { "url": "a.example.com" } }] }),
        &mut transport,
    ));
    assert_eq!(message, "Pingdom sent no id for the new check");
}

#[test]
fn create_check_reads_ports_paths_and_schemes_from_a_url() {
    let created = json!({ "check": { "id": 9 } });
    let detail = json!({ "check": { "id": 9 } });
    let mut transport = answering(&[created.clone(), detail.clone()]);
    ok(
        "createCheck",
        &json!({ "type": "http", "name": "Old", "url": "http://legacy.example.com:8080/status?x=1" }),
        &mut transport,
    );
    let body = transport.body(0);
    assert_eq!(body["host"], "legacy.example.com");
    assert_eq!(body["url"], "/status?x=1");
    assert_eq!(body["port"], 8080);
    assert_eq!(body["encryption"], false);

    let mut transport = answering(&[created.clone(), detail.clone()]);
    ok(
        "createCheck",
        &json!({ "type": "http", "name": "Root", "host": "a.example.com", "url": "https://a.example.com", "port": 8443, "encryption": false }),
        &mut transport,
    );
    let body = transport.body(0);
    assert_eq!(body["url"], "/");
    assert_eq!(body["port"], 8443, "a port given wins");
    assert_eq!(body["encryption"], false, "encryption given wins");

    let mut transport = answering(&[created, detail]);
    ok(
        "createCheck",
        &json!({ "type": "httpcustom", "name": "XML", "host": "a.example.com", "url": "/status.xml" }),
        &mut transport,
    );
    assert_eq!(transport.body(0)["url"], "/status.xml");
}

#[test]
fn update_check_refuses_before_sending() {
    for (body, part) in [
        (json!({ "name": "x" }), "checkId is missing"),
        (
            json!({ "checkId": 1, "type": "tcp" }),
            "a check's type cannot change",
        ),
        (json!({ "checkId": 1 }), "nothing to change"),
        (json!({ "checkId": 1, "name": " " }), "name is empty"),
        (
            json!({ "checkId": 1, "kind": "transaction", "port": 80 }),
            "a transaction check does not take port",
        ),
        (
            json!({ "checkId": 1, "steps": [{ "fn": "go_to" }] }),
            "an uptime check does not take steps",
        ),
        (
            json!({ "checkId": 1, "url": "https://:80/" }),
            "names no host",
        ),
    ] {
        refused("updateCheck", &body, part);
    }
}

#[test]
fn update_check_pauses_a_transaction_check_and_adds_its_tags() {
    let current = json!({ "id": 3, "name": "Login", "active": true, "tags": ["web"], "steps": [], "metadata": null });
    let mut transport = answering(&[current.clone(), current]);
    ok(
        "updateCheck",
        &json!({ "checkId": 3, "kind": "transaction", "paused": true, "addTags": ["web", "eu"] }),
        &mut transport,
    );
    let body = transport.body(1);
    assert_eq!(body["active"], false);
    assert_eq!(body["tags"], json!(["web", "eu"]));
    assert!(body.get("metadata").is_none(), "nulls are not written back");

    let mut transport = answering(&[json!({ "id": 4 }), json!({ "id": 4 })]);
    ok(
        "updateCheck",
        &json!({ "checkId": 4, "kind": "transaction", "addTags": ["eu"], "name": "Renamed" }),
        &mut transport,
    );
    assert_eq!(transport.body(1)["tags"], json!(["eu"]));
    assert_eq!(transport.body(1)["name"], "Renamed");
}

#[test]
fn update_check_splits_a_url_and_converts_ids() {
    let mut transport = answering(&[json!({ "message": "ok" }), json!({ "check": { "id": 1 } })]);
    ok(
        "updateCheck",
        &json!({ "checkId": 1, "url": "https://b.example.com/x", "contactIds": [1, 2], "regions": ["eu"], "paused": false }),
        &mut transport,
    );
    let body = transport.body(0);
    assert_eq!(body["host"], "b.example.com");
    assert_eq!(body["userids"], "1,2");
    assert_eq!(body["probe_filters"], json!(["region: EU"]));
    assert_eq!(body["paused"], false);

    let mut transport = answering(&[json!({ "message": "ok" }), json!({ "check": { "id": 1 } })]);
    ok(
        "updateCheck",
        &json!({ "checkId": 1, "url": "/x" }),
        &mut transport,
    );
    assert_eq!(transport.body(0), json!({ "url": "/x" }));
}

#[test]
fn uptime_checks_read_as_answers_show_them() {
    let check = uptime_check(&json!({ "id": 1, "type": {}, "status": "paused" }));
    assert_eq!(check["paused"], true);
    assert!(check.get("type").is_none());
    let check = uptime_check(&json!({ "id": 1, "type": { "http": "odd" }, "tags": ["plain"] }));
    assert_eq!(check["type"], "http");
    assert_eq!(check["tags"], json!(["plain"]));
    let check =
        uptime_check(&json!({ "type": { "dns": { "nameserver": "8.8.8.8", "newfield": 1 } } }));
    assert_eq!(check["nameserver"], "8.8.8.8");
    assert_eq!(check["newfield"], 1, "fields not known yet keep their name");
    let made = setting("a", "b", "c", &[]);
    assert_eq!((made.name, made.uptime, made.transaction), ("a", "b", "c"));
}

#[test]
fn transaction_checks_read_as_answers_show_them() {
    let check = transaction_check(
        &json!({ "active": false, "status": "successful", "tags": [{ "name": "a" }] }),
    );
    assert_eq!(check["status"], "paused");
    assert_eq!(check["tags"], json!(["a"]));
    assert_eq!(
        transaction_check(&json!({ "status": "failing" }))["status"],
        "down"
    );
    assert_eq!(
        transaction_check(&json!({ "active": "true" }))["status"],
        "unknown"
    );
    let check = transaction_check(
        &json!({ "steps": [{ "fn": "wpm_fill", "args": { "input": "Password", "value": "x" } }] }),
    );
    assert_eq!(check["steps"][0]["args"]["value"], "********");
    let check = transaction_check(&json!({ "steps": [{ "fn": "fill", "args": [] }] }));
    assert_eq!(check["steps"][0]["args"], json!([]));
    assert_eq!(
        masked(&json!({ "a": [{ "password": "x" }, { "password": null }] })),
        json!({ "a": [{ "password": "********" }, { "password": null }] })
    );
}

#[test]
fn pause_checks_by_id_reports_each_transaction_check() {
    let mut transport = FakeTransport::new([
        Ok(response(200, r#"{"id":3,"active":true}"#)),
        Ok(response(403, &refusal(403, "Read access only"))),
        Ok(response(404, &refusal(404, "Check not found"))),
    ]);
    let answer = ok(
        "pauseChecks",
        &json!({ "paused": false, "transactionCheckIds": [3, 4] }),
        &mut transport,
    );
    assert_eq!(
        answer["results"],
        json!([
            { "id": 3, "kind": "transaction", "error": "Pingdom answered 403: Read access only" },
            { "id": 4, "kind": "transaction", "error": "Pingdom answered 404: Check not found" }
        ])
    );
    assert_eq!(transport.body(1)["active"], true);
}

#[test]
fn pause_checks_needs_checks_and_tags_that_match() {
    refused("pauseChecks", &json!({ "paused": true }), "name the checks");
    refused(
        "pauseChecks",
        &json!({ "paused": true, "checkIds": [], "tags": [] }),
        "name the checks",
    );
    let mut transport = answering(&[json!({ "checks": [] }), json!({ "checks": [] })]);
    let message = error_of(call(
        "pauseChecks",
        &json!({ "paused": true, "tags": ["a", "b"] }),
        &mut transport,
    ));
    assert_eq!(
        message,
        "no check is tagged a or b (listChecks shows the tags)"
    );

    let [uptime, transaction] = lists();
    let mut transport = answering(&[
        uptime,
        transaction,
        json!({ "message": "ok" }),
        json!({ "id": 3 }),
        json!({}),
    ]);
    let answer = ok(
        "pauseChecks",
        &json!({ "paused": true, "checkIds": [1], "tags": ["web"] }),
        &mut transport,
    );
    assert_eq!(
        transport.body(2)["checkids"],
        "1,2",
        "a tagged id is not repeated"
    );
    assert_eq!(answer["results"].as_array().unwrap().len(), 3);
}

#[test]
fn delete_checks_needs_checks_and_deletes_transaction_ones_alone() {
    refused("deleteChecks", &json!({}), "name the checks");
    let mut transport = answering(&[json!({ "message": "gone" })]);
    let answer = ok(
        "deleteChecks",
        &json!({ "transactionCheckIds": [3] }),
        &mut transport,
    );
    assert_eq!(answer["deleted"], 1);
    assert_eq!(line_of(&transport, 0), "DELETE tms/check/3");
}
