// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use mesher_connectors_kit::fake::FakeTransport;
use serde_json::json;

use super::{answering, call, form_of, line_of, ok, page, refused, upstream_of};

#[test]
fn checks_refuse_what_statuscake_would() {
    for (tool, body, part) in [
        (
            "listChecks",
            json!({ "status": "sideways" }),
            "status \"sideways\"",
        ),
        (
            "listChecks",
            json!({ "kinds": ["ssl"], "status": "up" }),
            "ssl checks have no status or tags",
        ),
        (
            "listChecks",
            json!({ "kinds": ["uptime", "pagespeed"], "tags": ["web"] }),
            "pagespeed checks have no status or tags",
        ),
        (
            "getCheck",
            json!({ "kind": "uptime", "checkId": "abc" }),
            "checkId must be an id",
        ),
        (
            "createCheck",
            json!({ "kind": "uptime", "checkId": 1, "name": "a", "websiteUrl": "x" }),
            "leave checkId out",
        ),
        (
            "createCheck",
            json!({ "kind": "pagespeed", "name": "a", "websiteUrl": " " }),
            "a new pagespeed check needs websiteUrl, region",
        ),
        (
            "createCheck",
            json!({ "kind": "ssl" }),
            "a new ssl check needs websiteUrl",
        ),
        (
            "createCheck",
            json!({ "kind": "heartbeat" }),
            "a new heartbeat check needs name",
        ),
        (
            "createCheck",
            json!({ "kind": "uptime" }),
            "a new uptime check needs name, websiteUrl",
        ),
        (
            "createCheck",
            json!({ "kind": "heartbeat", "name": "a", "checkRate": 60, "period": 10, "websiteUrl": "x" }),
            "websiteUrl is not a setting of heartbeat checks; checkRate is not a setting of \
             heartbeat checks; period must be from 30 to 172800, not 10",
        ),
        (
            "createCheck",
            json!({ "kind": "uptime", "name": "a", "websiteUrl": "https://x", "checkRate": 45,
                    "testType": "ftp", "contactGroups": ["x1", 7] }),
            "testType \"FTP\" is not one of DNS, HEAD, HTTP, PING, SMTP, SSH, TCP; checkRate of a \
             uptime check must be one of 0, 30, 60, 300, 900, 1800, 3600, 86400, not 45; \
             contactGroups holds Text(\"x1\"), not an id",
        ),
        (
            "createCheck",
            json!({ "kind": "ssl", "websiteUrl": "http://x", "alertAt": [1, 2] }),
            "websiteUrl of an SSL check must begin with https://; alertAt must hold exactly 3 \
             days, not 2",
        ),
    ] {
        refused(tool, &body, part);
    }
}

#[test]
fn changes_refuse_what_statuscake_would() {
    for (tool, body, part) in [
        (
            "updateCheck",
            json!({ "kind": "uptime", "checkRate": 30 }),
            "updateCheck needs checkId",
        ),
        (
            "updateCheck",
            json!({ "kind": "uptime", "checkId": "x", "checkRate": 30 }),
            "checkId must be an id",
        ),
        (
            "updateCheck",
            json!({ "kind": "uptime", "checkId": 1, "testType": "TCP" }),
            "testType cannot change",
        ),
        (
            "updateCheck",
            json!({ "kind": "pagespeed", "checkId": 1, "alertAt": [1, 2, 3], "tags": [] }),
            "tags is not a setting of pagespeed checks; alertAt is not a setting",
        ),
        (
            "updateCheck",
            json!({ "kind": "uptime", "checkId": 1 }),
            "nothing to change",
        ),
        ("pauseChecks", json!({ "tags": [" "] }), "give checks"),
        (
            "pauseChecks",
            json!({ "checks": [{ "kind": "uptime", "id": "x" }] }),
            "checks[].id must be an id",
        ),
        ("deleteChecks", json!({ "checks": [] }), "checks is empty"),
        (
            "deleteChecks",
            json!({ "checks": [{ "kind": "ssl", "id": 0 }] }),
            "checks[].id must be an id",
        ),
    ] {
        refused(tool, &body, part);
    }
}

#[test]
fn a_new_uptime_check_takes_every_setting_and_reads_json_text_back() {
    let mut transport = FakeTransport::answering([
        (201, r#"{"data":{"new_id":"9"}}"#),
        (
            200,
            r#"{"data":{"id":"9","custom_header":"not json","post_body":"{\"a\":1}"}}"#,
        ),
    ]);
    let answer = ok(
        "createCheck",
        &json!({
            "kind": "uptime", "name": " All ", "websiteUrl": "https://x.example.com",
            "testType": "tcp", "timeout": 20, "confirmation": 3, "triggerRate": 1,
            "doNotFind": true, "includeHeader": true, "followRedirects": true,
            "finalEndpoint": "https://x.example.com/done", "customHeader": { "X-A": "1" },
            "postBody": { "a": 1 }, "postRaw": "raw", "basicUsername": "u",
            "basicPassword": "p", "userAgent": "ua", "useJar": true, "enableSslAlert": true,
            "port": 443, "dnsServer": "8.8.8.8", "dnsIps": ["1.1.1.1", " "], "host": "AWS",
            "paused": true
        }),
        &mut transport,
    );
    assert_eq!(line_of(&transport, 0), "POST uptime");
    assert_eq!(
        form_of(&transport, 0),
        "name=All&test_type=TCP&website_url=https%3A%2F%2Fx.example.com&check_rate=300&\
         paused=true&host=AWS&timeout=20&confirmation=3&trigger_rate=1&do_not_find=true&\
         include_header=true&follow_redirects=true&\
         final_endpoint=https%3A%2F%2Fx.example.com%2Fdone&\
         custom_header=%7B%22X-A%22%3A%221%22%7D&post_body=%7B%22a%22%3A1%7D&post_raw=raw&\
         basic_username=u&basic_password=p&user_agent=ua&use_jar=true&enable_ssl_alert=true&\
         port=443&dns_server=8.8.8.8&dns_ips[]=1.1.1.1"
    );
    assert_eq!(
        answer["check"],
        json!({ "kind": "uptime", "id": "9", "customHeader": "not json", "postBody": { "a": 1 } })
    );
}

#[test]
fn a_check_written_but_not_read_back_says_so() {
    let mut transport = FakeTransport::answering([(204, ""), (404, r#"{"message":"Gone"}"#)]);
    let answer = ok(
        "updateCheck",
        &json!({ "kind": "ssl", "checkId": 5, "paused": true, "hostname": "x" }),
        &mut transport,
    );
    assert_eq!(form_of(&transport, 0), "paused=true&hostname=x");
    assert_eq!(answer["check"], json!({ "id": "5" }));
    assert_eq!(answer["readError"], "StatusCake answered 404: Gone");

    let mut transport = FakeTransport::answering([(201, "{}")]);
    let message = upstream_of(call(
        "createCheck",
        &json!({ "kind": "heartbeat", "name": "job" }),
        &mut transport,
    ));
    assert!(
        message.contains("no new_id in its answer ({})"),
        "{message}"
    );
}

#[test]
fn a_long_list_is_read_page_by_page_up_to_ten() {
    let many = |n: u64| json!({ "data": [{ "id": n.to_string(), "name": "c" }], "metadata": { "page_count": 12 } });
    let mut transport = answering(&(1..=10).map(many).collect::<Vec<_>>());
    let answer = ok("listChecks", &json!({ "kinds": ["ssl"] }), &mut transport);
    assert_eq!(transport.sent.len(), 10);
    assert_eq!(line_of(&transport, 9), "GET ssl?page=10&limit=100");
    assert_eq!(answer["total"], 10);
    assert_eq!(answer["truncated"], true);

    let mut transport = answering(&[page(&[json!({ "id": "1", "name": "Shop" })])]);
    let answer = ok(
        "listChecks",
        &json!({ "kinds": ["pagespeed"], "search": "blog" }),
        &mut transport,
    );
    assert_eq!(answer["total"], 0);
    assert_eq!(answer["byKind"], json!({ "pagespeed": 0 }));
}

#[test]
fn pausing_by_tag_reads_every_tagged_check() {
    let first = page(&[json!({ "id": 11, "name": "a" })]).to_string();
    let second = page(&[json!({ "id": "12", "name": "b", "paused": true })]).to_string();
    let mut transport = FakeTransport::answering([
        (200, first.as_str()),
        (200, second.as_str()),
        (204, ""),
        (404, r#"{"message":"Not found"}"#),
    ]);
    let answer = ok(
        "pauseChecks",
        &json!({ "tags": ["web", "shop"], "matchAny": true }),
        &mut transport,
    );
    assert_eq!(
        line_of(&transport, 0),
        "GET uptime?tags=web%2Cshop&matchany=true&page=1&limit=100"
    );
    assert_eq!(line_of(&transport, 2), "PUT uptime/11");
    assert_eq!(line_of(&transport, 3), "PUT heartbeat/12");
    assert_eq!(answer["changed"], 1);
    assert_eq!(
        answer["results"][1],
        json!({ "kind": "heartbeat", "id": "12", "name": "b", "error": "StatusCake answered 404: Not found" })
    );
}

#[test]
fn statuses_count_paused_checks_apart() {
    let mut transport = answering(&[
        page(&[
            json!({ "id": "1", "status": "up", "paused": true }),
            json!({ "id": "2", "status": "up" }),
        ]),
        page(&[json!({ "id": "3", "status": "down" })]),
    ]);
    let answer = ok("listChecks", &json!({ "status": "up" }), &mut transport);
    assert_eq!(
        answer["byStatus"],
        json!({ "paused": 1, "up": 1, "down": 1 })
    );
    assert_eq!(answer["checks"].as_array().unwrap().len(), 3);
}
