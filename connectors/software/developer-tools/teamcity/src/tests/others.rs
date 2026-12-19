// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! Input checks, refusals, the server's address and the helpers.

use mesher_connectors_kit::fake::{FakeSettings, FakeTransport};
use serde_json::{Value, json};

use super::{
    NOW, answering, call, error_of, invalid_of, line_of, ok, refused, request, upstream_of,
};
use crate::*;

#[test]
fn inputs_are_checked_before_anything_is_sent() {
    for (tool, body, part) in [
        (
            "listBuilds",
            json!({ "limit": 0 }),
            "limit must be from 1 to 100, not 0",
        ),
        (
            "listBuilds",
            json!({ "since": "soon" }),
            "since \"soon\" is not a time",
        ),
        ("getBuild", json!({}), "give buildId"),
        ("getBuild", json!({ "number": "12" }), "give buildId"),
        (
            "getBuild",
            json!({ "buildId": "#12" }),
            "buildId must be a number",
        ),
        (
            "getBuild",
            json!({ "buildId": 1, "limit": 101 }),
            "limit must be",
        ),
        (
            "getBuild",
            json!({ "buildId": 1, "logLines": 501 }),
            "logLines must be",
        ),
        (
            "triggerBuild",
            json!({ "configuration": " " }),
            "configuration is empty",
        ),
        (
            "triggerBuild",
            json!({ "configuration": "A", "agentId": 0 }),
            "agentId must be a number",
        ),
        (
            "triggerBuild",
            json!({ "configuration": "A", "parameters": { "x": [1] } }),
            "parameters.x must be text",
        ),
        (
            "triggerBuild",
            json!({ "configuration": "A", "parameters": { " ": "1" } }),
            "a parameter's name is empty",
        ),
        (
            "cancelBuild",
            json!({ "buildId": -4 }),
            "buildId must be a number",
        ),
        (
            "listFailures",
            json!({ "limit": 201 }),
            "limit must be from 1 to 200",
        ),
        (
            "listAgents",
            json!({ "limit": 1001 }),
            "limit must be from 1 to 1000",
        ),
        (
            "updateAgent",
            json!({ "enabled": true }),
            "give agentId or name",
        ),
        (
            "updateAgent",
            json!({ "agentId": "x", "enabled": true }),
            "agentId must be",
        ),
        ("updateAgent", json!({ "name": "a" }), "nothing to change"),
    ] {
        refused(tool, &body, part);
    }
}

#[test]
fn cancel_refuses_a_finished_build_and_requeuing_a_queued_one() {
    let mut transport = answering(&[json!({ "id": 9, "state": "finished", "status": "FAILURE" })]);
    let text = error_of(call(
        "cancelBuild",
        &json!({ "buildId": 9 }),
        &mut transport,
    ));
    assert_eq!(
        text,
        "build 9 is finished with status FAILURE: only a queued or running build can be canceled"
    );
    let mut transport = answering(&[json!({ "id": 9 })]);
    let text = error_of(call(
        "cancelBuild",
        &json!({ "buildId": 9 }),
        &mut transport,
    ));
    assert!(text.contains("is  with status UNKNOWN"), "{text}");
    let mut transport = answering(&[json!({ "id": 9, "state": "queued" })]);
    let text = error_of(call(
        "cancelBuild",
        &json!({ "buildId": 9, "requeue": true }),
        &mut transport,
    ));
    assert_eq!(
        text,
        "build 9 is still queued: requeue works only for a running build"
    );
    assert_eq!(transport.sent.len(), 1);
}

#[test]
fn a_refusal_quotes_teamcity_or_says_what_to_check() {
    for (status, body, expected) in [
        (
            404,
            r#"{"errors":[{"message":" No build found by id '9'. "}]}"#,
            "TeamCity answered 404: No build found by id '9'.",
        ),
        (
            403,
            "You do not have \"Run build\" permission in project 'Shop'\n",
            "TeamCity answered 403: You do not have \"Run build\" permission in project 'Shop'",
        ),
        (
            404,
            "<!DOCTYPE html><html><title>Teamcity Cloud maintenance</title></html>",
            "TeamCity answered 404 with a web page, not its REST API: is the server input the \
             address of your TeamCity?",
        ),
        (502, "  ", "TeamCity answered 502"),
        (
            400,
            r#"{"errors":[{"message":""}],"message":"bad"}"#,
            "TeamCity answered 400: bad",
        ),
        (
            401,
            "",
            "TeamCity answered 401. The access token was refused (wrong, expired or revoked): \
             make one in TeamCity under your profile > Access Tokens \
             (https://www.jetbrains.com/help/teamcity/configuring-your-user-profile.html#Managing+Access+Tokens) \
             and sign in again with it",
        ),
    ] {
        let mut transport = FakeTransport::answering([(status, body)]);
        let message = error_of(call("listAgents", &json!({}), &mut transport));
        assert_eq!(message, expected);
    }
}

#[test]
fn answers_that_are_empty_or_not_json() {
    let mut transport = FakeTransport::answering([(200, " \n"), (200, "")]);
    let answer = ok("listAgents", &json!({}), &mut transport);
    assert_eq!(answer["summary"]["total"], 0);
    assert_eq!(answer["queuedBuilds"], 0);
    let mut transport = FakeTransport::answering([(200, "<html>login</html>")]);
    let message = upstream_of(call("listAgents", &json!({}), &mut transport));
    assert_eq!(
        message,
        "TeamCity sent an answer that is not JSON (<html>login</html>): is the server input the \
         address of your TeamCity?"
    );
}

#[test]
fn every_request_asks_for_json_with_the_user_agent_but_no_token() {
    let mut transport = answering(&[json!({ "count": 0 }), json!({ "count": 0 })]);
    ok("listAgents", &json!({}), &mut transport);
    assert_eq!(transport.header(0, "accept"), Some("application/json"));
    assert_eq!(transport.header(0, "user-agent"), Some(USER_AGENT));
    assert!(USER_AGENT.starts_with("mesher-teamcity/"));
    assert!(transport.header(0, "content-type").is_none());
    assert!(
        transport.header(0, "authorization").is_none(),
        "the host adds it"
    );
    let mut transport = answering(&[json!({ "id": 1, "state": "queued" })]);
    ok(
        "triggerBuild",
        &json!({ "configuration": "A", "tags": [" ", "x"] }),
        &mut transport,
    );
    assert_eq!(
        transport.header(0, "content-type"),
        Some("application/json")
    );
    assert_eq!(
        transport.body(0),
        json!({ "buildType": { "id": "A" }, "tags": { "tag": [{ "name": "x" }] } })
    );
}

#[test]
fn the_server_is_a_cloud_name_a_host_or_an_https_address() {
    for (given, expected) in [
        ("acme", "https://acme.teamcity.com"),
        ("ACME", "https://acme.teamcity.com"),
        ("https://acme.teamcity.com/", "https://acme.teamcity.com"),
        (
            "https://acme.teamcity.com/buildConfiguration/Shop_Test/4102?buildTab=log",
            "https://acme.teamcity.com",
        ),
        ("ci.example.com", "https://ci.example.com"),
        (
            "HTTPS://CI.example.com:8443/",
            "https://ci.example.com:8443",
        ),
        (
            "https://example.com/teamcity/app/rest/server",
            "https://example.com/teamcity",
        ),
        (
            "https://example.com/teamcity//project/Shop#x",
            "https://example.com/teamcity",
        ),
    ] {
        assert_eq!(
            server_base(given, DEFAULT_BASE_URL).unwrap(),
            expected,
            "{given}"
        );
    }
    for (given, part) in [
        ("http://ci.example.com", "uses plain http"),
        ("https://", "is not a TeamCity address"),
        ("ci example", "is not a TeamCity address"),
        (
            "https://ci.example.com/team city",
            "is not a TeamCity address",
        ),
    ] {
        let message = format!(
            "{:?}",
            server_base(given, DEFAULT_BASE_URL).expect_err(given)
        );
        assert!(message.contains(part), "{given}: {message}");
    }
}

#[test]
fn the_server_comes_from_the_inputs() {
    let run_with = |settings: &FakeSettings| {
        let mut transport = answering(&[json!({ "count": 0 }), json!({ "count": 0 })]);
        let answer = finish(run(
            &request("listAgents", &json!({})),
            &mut transport,
            settings,
            NOW,
        ));
        (answer, transport)
    };
    let (answer, transport) =
        run_with(&FakeSettings::new([("server", " https://ci.example.com ")]));
    answer.unwrap();
    assert!(
        transport.sent[0]
            .url
            .starts_with("https://ci.example.com/app/rest/agents?")
    );
    let (answer, transport) = run_with(&FakeSettings::new([(
        "base_url",
        "https://tc.example.org/ci/",
    )]));
    answer.unwrap();
    assert!(
        transport.sent[0]
            .url
            .starts_with("https://tc.example.org/ci/app/rest/agents?")
    );
    let (answer, transport) = run_with(&FakeSettings::default());
    assert!(invalid_of(answer).contains("the server input is not set"));
    assert_eq!(transport.sent.len(), 0);
}

#[test]
fn builds_show_what_they_have() {
    let shown = builds::build(&json!({
        "id": 1,
        "buildType": { "name": "Test" },
        "triggered": { "type": "schedule", "details": "" },
        "startDate": "20261219T081230+0000",
        "finishDate": "soon",
        "canceledInfo": {}
    }));
    assert_eq!(
        Value::Object(shown),
        json!({ "id": 1, "finishedAt": "soon", "startedAt": "2026-12-19T08:12:30+00:00",
                "triggeredBy": "schedule", "canceled": {} })
    );
    let shown = builds::build(&json!({ "triggered": { "user": { "name": "Jane Doe" } } }));
    assert_eq!(
        Value::Object(shown),
        json!({ "triggeredBy": "user Jane Doe" })
    );
    let shown = builds::build(&json!({ "triggered": { "type": "vcs" } }));
    assert_eq!(Value::Object(shown), json!({ "triggeredBy": "vcs" }));
}

#[test]
fn get_build_skips_what_has_nothing_and_reads_log_lines_as_they_come() {
    let mut transport = answering(&[
        json!({ "id": 7, "testOccurrences": { "failed": 1 } }),
        json!({ "messages": [
            { "text": "plain" },
            { "text": "deep", "level": 4, "timestamp": "short", "status": 2 },
            { "level": 1 }
        ] }),
    ]);
    let answer = ok(
        "getBuild",
        &json!({ "buildId": 7, "include": ["changes", "log"] }),
        &mut transport,
    );
    assert_eq!(
        answer,
        json!({ "build": { "id": 7, "tests": { "failed": 1 } }, "log": ["plain", "      WARNING: deep"] })
    );
    assert_eq!(
        line_of(&transport, 1),
        "GET app/messages?buildId=7&messagesCount=0%2C-50&target=tail&expandAll=true"
    );
}

#[test]
fn list_projects_keeps_what_matches_and_drops_configurations_of_unlisted_projects() {
    let mut transport = answering(&[
        json!({ "project": [
            { "id": "Web", "name": "Web" },
            { "id": "Api", "name": "API" },
            { "id": "Ops", "name": "Ops" }
        ] }),
        json!({ "nextHref": "/next", "buildType": [
            { "id": "Web_Build", "name": "Build", "projectId": "Web" },
            { "id": "Api_Deploy", "name": "Deploy", "projectId": "Api" },
            { "id": "Api_Test", "name": "Test", "projectId": "Api" },
            { "id": "Old_Deploy", "name": "Deploy", "projectId": "Old" },
            { "id": "Lost" }
        ] }),
    ]);
    let answer = ok(
        "listProjects",
        &json!({ "search": "DEPLOY", "project": "Missing" }),
        &mut transport,
    );
    assert_eq!(
        answer,
        json!({
            "projectCount": 1,
            "configurationCount": 1,
            "failing": [],
            "more": true,
            "projects": [{ "id": "Api", "name": "API",
                           "configurations": [{ "id": "Api_Deploy", "name": "Deploy" }] }]
        })
    );
}

#[test]
fn list_failures_and_agents_filter_what_they_read() {
    let mut transport = answering(&[json!({ "problemOccurrence": [
        { "type": "TC_EXIT_CODE", "build": { "buildTypeId": "A" } },
        { "type": "TC_TIMEOUT", "build": { "buildTypeId": "B" } }
    ] })]);
    let answer = ok(
        "listFailures",
        &json!({ "configuration": "B", "include": ["problems"], "project": "(x)" }),
        &mut transport,
    );
    assert_eq!(
        answer["problems"],
        json!([{ "type": "TC_TIMEOUT", "build": { "configurationId": "B" } }])
    );
    assert_eq!(answer["problemsCount"], 1);
    assert!(line_of(&transport, 0).contains(&encode("affectedProject:(id:($base64:KHgp))")));

    let mut transport = answering(&[
        json!({ "agent": [
            { "id": 1, "enabledInfo": { "comment": { "text": "x" } } },
            { "id": 2, "name": "Linux-1", "connected": true, "enabled": true, "authorized": true }
        ] }),
        json!({}),
    ]);
    let answer = ok("listAgents", &json!({ "search": "linux" }), &mut transport);
    assert_eq!(answer["agents"].as_array().unwrap().len(), 1);
    assert_eq!(answer["summary"]["idle"], 1);
    let mut transport = answering(&[
        json!({ "agent": [{ "id": 1, "enabledInfo": { "comment": { "text": "x" } } }] }),
        json!({}),
    ]);
    let answer = ok("listAgents", &json!({}), &mut transport);
    assert_eq!(
        answer["agents"][0],
        json!({ "id": 1, "connected": false, "enabled": false, "authorized": false,
                "enabledComment": { "text": "x" } })
    );
}

#[test]
fn locator_values_and_times_are_written_as_teamcity_reads_them() {
    assert_eq!(value("Shop_Test"), "Shop_Test");
    assert_eq!(value("a:b,c"), "(a:b,c)");
    assert_eq!(value("a(b)"), "($base64:YShiKQ)");
    assert_eq!(branch("feature/x"), "feature/x");
    assert_eq!(branch("a,b"), "(name:(value:($base64:YSxi)))");
    assert_eq!(base64url("??>"), "Pz8-");
    assert_eq!(base64url("???"), "Pz8_");
    assert_eq!(
        iso_time("20261219T045745+0100"),
        "2026-12-19T04:57:45+01:00"
    );
    assert_eq!(iso_time("2026"), "2026");
    assert_eq!(iso_time("2026121éT0457+0100"), "2026121éT0457+0100");
    assert_eq!(iso_time("20261219X045745+0000"), "20261219X045745+0000");
    assert_eq!(time_of(&json!(1)), Value::Null);
    assert_eq!(tc_time(NOW + 3661), "20261219T090101+0000");
    assert_eq!(moment("since", "1797600000", NOW).unwrap(), 1_797_600_000);
    assert_eq!(moment("since", "6hoursAgo", NOW).unwrap(), NOW - 6 * 3600);
    assert_eq!(
        moment("since", " yesterday ", NOW).unwrap(),
        NOW - 8 * 3600 - DAY
    );
    for bad in [
        "hoursAgo",
        "-1hoursAgo",
        "99999999999999999999hoursAgo",
        "soon",
    ] {
        let message = format!("{:?}", moment("since", bad, NOW).expect_err(bad));
        assert!(message.contains("is not a time"), "{message}");
    }
    assert_eq!(Id::Text(" 12 ".into()).digits("id").unwrap(), "12");
    assert!(format!("{:?}", Id::Text(String::new()).digits("id").unwrap_err()).contains("id must"));
    assert_eq!(optional(Some(&" ".to_owned())), None);
    assert_eq!(list(&json!(null)).len(), 0);
}

#[test]
fn filters_and_parts_not_in_the_examples() {
    for (body, part) in [
        (
            json!({ "state": "finished", "status": "success" }),
            "state:finished,status:SUCCESS",
        ),
        (
            json!({ "status": "unknown", "branch": "<default>" }),
            "branch:default:true,state:any,status:UNKNOWN",
        ),
    ] {
        let mut transport = answering(&[json!({})]);
        let answer = ok("listBuilds", &body, &mut transport);
        assert_eq!(answer, json!({ "count": 0, "more": false, "builds": [] }));
        assert!(line_of(&transport, 0).contains(&encode(part)), "{body}");
    }
    let mut transport = answering(&[
        json!({ "id": 3, "changes": { "count": 1 } }),
        json!({ "change": [{ "version": "abc" }] }),
        json!({ "messages": [] }),
    ]);
    let answer = ok(
        "getBuild",
        &json!({ "buildId": 3, "logLines": 2 }),
        &mut transport,
    );
    assert_eq!(
        answer,
        json!({ "build": { "id": 3, "changeCount": 1 }, "changes": [{ "version": "abc" }], "log": [] })
    );
    assert!(line_of(&transport, 2).contains("messagesCount=0%2C-2"));
    let mut transport = answering(&[
        json!({ "project": [{ "id": "Ops", "name": "Ops" }, { "id": "Web", "name": "Web" }] }),
        json!({ "buildType": [{ "id": "Ops_Run", "projectId": "Ops" }, { "id": "Web_Run", "projectId": "Web" }] }),
    ]);
    let answer = ok("listProjects", &json!({ "search": "ops" }), &mut transport);
    assert_eq!(
        answer["projects"],
        json!([{ "id": "Ops", "name": "Ops", "configurations": [{ "id": "Ops_Run" }] }])
    );
}
