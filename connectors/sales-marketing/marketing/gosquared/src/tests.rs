// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use mesher_connectors_kit::fake::{FakeSettings, FakeTransport, response};
use mesher_sdk::http::{HttpError, Method, Response};
use serde_json::{Value, json};

use super::*;

#[expect(
    clippy::unreadable_literal,
    reason = "figures as GoSquared writes them"
)]
mod analytics;
mod chat;
mod people;

/// Every tool, by name.
const TOOLS: [&str; 14] = [
    "listSites",
    "getRealtime",
    "getTrends",
    "getEcommerce",
    "searchPeople",
    "getPerson",
    "listPeopleFields",
    "updatePerson",
    "deletePerson",
    "trackEvent",
    "trackTransaction",
    "listChats",
    "getChat",
    "replyToChat",
];

/// The project the tests work on.
pub(crate) const SITE: &str = "GSN-106863-S";

/// 2026-12-19T08:00:00Z.
pub(crate) const NOW: i64 = 1_797_667_200;

/// Settings naming [`SITE`] as the default project.
pub(crate) fn settings() -> FakeSettings {
    FakeSettings::new([("site_token", SITE)])
}

/// A transport answering 200 with each body in turn.
pub(crate) fn answering(bodies: &[Value]) -> FakeTransport {
    FakeTransport::new(
        bodies
            .iter()
            .map(|body| Ok(response(200, &body.to_string()))),
    )
}

pub(crate) fn request(tool: &str, body: &Value) -> ToolRequest {
    ToolRequest {
        tool: tool.into(),
        body: body.to_string(),
        ..ToolRequest::default()
    }
}

pub(crate) fn call(
    tool: &str,
    body: &Value,
    transport: &mut FakeTransport,
) -> Result<ToolResponse, ConnectorError> {
    call_with(tool, body, transport, &settings())
}

pub(crate) fn call_with(
    tool: &str,
    body: &Value,
    transport: &mut FakeTransport,
    settings: &FakeSettings,
) -> Result<ToolResponse, ConnectorError> {
    finish(run(&request(tool, body), transport, settings, NOW))
}

pub(crate) fn structured_of(answer: &ToolResponse) -> Value {
    serde_json::from_str(answer.structured.as_deref().expect("structured content")).unwrap()
}

/// The structured answer of a call that succeeds.
pub(crate) fn ok(tool: &str, body: &Value, transport: &mut FakeTransport) -> Value {
    structured_of(&call(tool, body, transport).expect("an answer"))
}

/// The text of a tool error.
pub(crate) fn error_of(answer: Result<ToolResponse, ConnectorError>) -> String {
    let answer = answer.expect("a tool answer");
    assert!(answer.is_error, "{answer:?}");
    let blocks: Value = serde_json::from_str(&answer.content).unwrap();
    blocks[0]["text"].as_str().unwrap().to_owned()
}

/// The message of an `InvalidInput`.
pub(crate) fn invalid_of(answer: Result<ToolResponse, ConnectorError>) -> String {
    match answer {
        Err(ConnectorError::InvalidInput(message)) => message,
        other => panic!("not refused as invalid: {other:?}"),
    }
}

/// The message of an `Upstream` error.
pub(crate) fn upstream_of(answer: Result<ToolResponse, ConnectorError>) -> String {
    match answer {
        Err(ConnectorError::Upstream(message)) => message,
        other => panic!("not an upstream error: {other:?}"),
    }
}

/// `tool` refuses `body` before anything is sent, saying `part`.
pub(crate) fn refused(tool: &str, body: &Value, part: &str) {
    let mut transport = FakeTransport::default();
    let message = invalid_of(call(tool, body, &mut transport));
    assert!(message.contains(part), "{tool} {body}: {message}");
    assert_eq!(transport.sent.len(), 0, "{tool} sent nothing");
}

/// The path of the `n`th request, after the base URL and before the query.
pub(crate) fn path_of(transport: &FakeTransport, n: usize) -> String {
    let url = transport.sent[n]
        .url
        .strip_prefix("https://api.gosquared.com/")
        .expect("the API's base");
    url.split('?').next().unwrap().to_owned()
}

/// The query of the `n`th request, decoded, in order.
pub(crate) fn query_of(transport: &FakeTransport, n: usize) -> Vec<(String, String)> {
    let url = &transport.sent[n].url;
    let (_, query) = url.split_once('?').unwrap_or_default();
    query
        .split('&')
        .filter(|pair| !pair.is_empty())
        .map(|pair| {
            let (key, value) = pair.split_once('=').unwrap();
            (key.to_owned(), decode(value))
        })
        .collect()
}

/// The value of query parameter `key` in the `n`th request.
pub(crate) fn param(transport: &FakeTransport, n: usize, key: &str) -> Option<String> {
    query_of(transport, n)
        .into_iter()
        .find(|(name, _)| name == key)
        .map(|(_, value)| value)
}

/// `text` percent-decoded.
fn decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut at = 0;
    while at < bytes.len() {
        if bytes[at] == b'%' {
            out.push(u8::from_str_radix(&text[at + 1..at + 3], 16).unwrap());
            at += 3;
        } else {
            out.push(bytes[at]);
            at += 1;
        }
    }
    String::from_utf8(out).unwrap()
}

/// Runs `tool` once for each answer in `bodies`, failing at that step with
/// a refusal and with a lost connection: either stops the tool there.
pub(crate) fn fails_at_every_step(
    tool: &str,
    body: &Value,
    bodies: &[Value],
    settings: &FakeSettings,
) {
    for step in 0..bodies.len() {
        let before = || -> Vec<Result<Response, HttpError>> {
            bodies[..step]
                .iter()
                .map(|body| Ok(response(200, &body.to_string())))
                .collect()
        };
        let mut answers = before();
        answers.push(Ok(response(500, r#"{"code":5000,"message":"internal"}"#)));
        let mut transport = FakeTransport::new(answers);
        assert_eq!(
            error_of(call_with(tool, body, &mut transport, settings)),
            "GoSquared answered 500: internal",
            "{tool} failing at step {step}"
        );
        assert_eq!(transport.sent.len(), step + 1, "{tool} stops at {step}");
        let mut answers = before();
        answers.push(Err(HttpError::Transport("connection reset".into())));
        let mut transport = FakeTransport::new(answers);
        assert!(
            call_with(tool, body, &mut transport, settings).is_err(),
            "{tool} lost at {step}"
        );
    }
}

#[test]
fn every_tool_is_named_and_refuses_a_body_it_does_not_take() {
    for name in TOOLS {
        assert!(name.parse::<Tool>().is_ok(), "{name}");
        let mut transport = FakeTransport::default();
        let message = invalid_of(call(name, &json!({ "bogus": 1 }), &mut transport));
        assert!(message.contains("bogus"), "{name}: {message}");
    }
    let mut transport = FakeTransport::default();
    let answer = call("nope", &json!({}), &mut transport);
    assert!(
        matches!(answer, Err(ConnectorError::NotFound(_))),
        "{answer:?}"
    );
}

#[test]
fn every_input_example_is_accepted_and_reaches_the_api() {
    let manifest: Value = serde_json::from_str(MANIFEST).unwrap();
    for tool in manifest["tools"].as_array().unwrap() {
        let name = tool["name"].as_str().unwrap();
        for example in tool["inputSchema"]["examples"].as_array().unwrap() {
            let mut transport =
                FakeTransport::answering([(401, r#"{"code":4001,"message":"no"}"#)]);
            let answer = call(name, example, &mut transport);
            assert_eq!(
                error_of(answer),
                "GoSquared answered 401: no",
                "{name} {example}"
            );
        }
    }
}

#[test]
fn every_request_carries_the_site_and_user_agent_but_no_key() {
    let mut transport = answering(&[json!({ "active": 1 })]);
    ok(
        "getRealtime",
        &json!({ "sections": ["overview"] }),
        &mut transport,
    );
    let sent = &transport.sent[0];
    assert_eq!(
        sent.url,
        "https://api.gosquared.com/now/v3/overview?site_token=GSN-106863-S"
    );
    assert_eq!(sent.method, Method::Get);
    assert_eq!(transport.header(0, "user-agent"), Some(USER_AGENT));
    assert!(USER_AGENT.starts_with("mesher-gosquared/"));
    assert_eq!(transport.header(0, "accept"), Some("application/json"));
    assert!(transport.header(0, "content-type").is_none());
    assert!(!sent.url.contains("api_key"), "the host adds the key");
    assert_eq!(sent.body.len(), 0);
}

#[test]
fn a_changed_base_url_is_used_without_its_slash() {
    let mut transport = answering(&[json!([])]);
    let settings = FakeSettings::new([("base_url", "https://gs.example.com/")]);
    call_with("listSites", &json!({}), &mut transport, &settings).unwrap();
    assert_eq!(
        transport.sent[0].url,
        "https://gs.example.com/account/v1/sites?presenter=flat"
    );
}

#[test]
fn the_site_is_the_one_named_else_the_input_else_the_only_one() {
    let mut transport = answering(&[json!({})]);
    let body = json!({ "sections": ["overview"], "siteToken": " GSN-2-B " });
    let answer = structured_of(&call("getRealtime", &body, &mut transport).unwrap());
    assert_eq!(answer["siteToken"], "GSN-2-B");
    assert_eq!(param(&transport, 0, "site_token").unwrap(), "GSN-2-B");

    let one = json!([{ "site_token": "GSN-3-C", "name": "Shop" }]);
    let mut transport = answering(&[one, json!({})]);
    let body = json!({ "sections": ["overview"] });
    let answer = call_with(
        "getRealtime",
        &body,
        &mut transport,
        &FakeSettings::default(),
    );
    assert_eq!(structured_of(&answer.unwrap())["siteToken"], "GSN-3-C");
    assert_eq!(path_of(&transport, 0), "account/v1/sites");
    assert_eq!(param(&transport, 0, "presenter").unwrap(), "flat");
    assert_eq!(param(&transport, 1, "site_token").unwrap(), "GSN-3-C");
}

#[test]
fn no_site_several_or_one_without_a_token_is_an_error() {
    let body = json!({ "sections": ["overview"] });
    let none = FakeSettings::default();
    let mut transport = answering(&[json!([])]);
    let message = error_of(call_with("getRealtime", &body, &mut transport, &none));
    assert!(
        message.contains("reaches no GoSquared project"),
        "{message}"
    );

    let two = json!([
        { "site_token": "GSN-1-A", "name": "Wiki" },
        { "site_token": "GSN-2-B", "name": "Shop" }
    ]);
    let mut transport = answering(&[two]);
    let message = error_of(call_with("getRealtime", &body, &mut transport, &none));
    assert!(
        message.contains("GSN-1-A (Wiki), GSN-2-B (Shop) (listSites"),
        "{message}"
    );
    assert_eq!(transport.sent.len(), 1);

    let many: Vec<Value> = (0..25)
        .map(|n| json!({ "site_token": format!("GSN-{n}-A"), "name": n }))
        .collect();
    let mut transport = answering(&[Value::Array(many)]);
    let message = error_of(call_with("getRealtime", &body, &mut transport, &none));
    assert!(message.contains("GSN-19-A (19), …"), "{message}");
    assert!(!message.contains("GSN-20-A"), "{message}");

    let mut transport = answering(&[json!([{ "name": "Shop" }])]);
    let message = upstream_of(call_with("getRealtime", &body, &mut transport, &none));
    assert!(message.contains("without a site_token"), "{message}");
}

#[test]
fn a_site_token_that_cannot_be_one_is_refused() {
    refused(
        "getRealtime",
        &json!({ "siteToken": "GSN 1" }),
        "siteToken \"GSN 1\" is not a GoSquared site token",
    );
    refused(
        "getRealtime",
        &json!({ "siteToken": " " }),
        "siteToken \"\"",
    );
    let mut transport = FakeTransport::default();
    let settings = FakeSettings::new([("site_token", "GSN/1")]);
    let message = invalid_of(call_with(
        "listChats",
        &json!({}),
        &mut transport,
        &settings,
    ));
    assert!(
        message.contains("the site_token input \"GSN/1\""),
        "{message}"
    );
}

#[test]
fn answers_that_are_empty_or_not_json() {
    let mut transport = FakeTransport::answering([(200, " \n")]);
    let answer = ok("deletePerson", &json!({ "personId": "u1" }), &mut transport);
    assert_eq!(answer["deleted"], true);
    let mut transport = FakeTransport::answering([(200, "<html>oops</html>")]);
    let message = upstream_of(call("listSites", &json!({}), &mut transport));
    assert_eq!(
        message,
        "GoSquared sent an answer that is not JSON (<html>oops</html>)"
    );
}

#[test]
fn a_refusal_quotes_gosquared() {
    let mut transport = FakeTransport::answering([(
        401,
        r#"{"code":4001,"message":"This API key is not authorised"}"#,
    )]);
    let message = error_of(call("listSites", &json!({}), &mut transport));
    assert_eq!(
        message,
        "GoSquared answered 401: This API key is not authorised"
    );
}

#[test]
fn helpers_read_lists_totals_and_pages() {
    assert_eq!(items(&json!([1, 2])), vec![json!(1), json!(2)]);
    assert_eq!(items(&json!({ "list": [1] })), vec![json!(1)]);
    assert_eq!(items(&json!({ "people": [2] })), vec![json!(2)]);
    assert_eq!(items(&json!({ "other": 1 })), Vec::<Value>::new());
    assert_eq!(listish(&json!({ "list": [] })), json!([]));
    assert_eq!(listish(&json!([])), json!([]));
    assert_eq!(listish(&json!({ "a": null, "b": 1 })), json!({ "b": 1 }));
    assert_eq!(listish(&json!({ "list": [{ "a": null }] })), json!([{}]));
    assert_eq!(total(&json!({ "cardinality": 3 })), Some(3));
    assert_eq!(total(&json!({ "total": 4 })), Some(4));
    assert_eq!(total(&json!({})), None);
    assert_eq!(next_offset(0, 2, 2, Some(3)), Some(2));
    assert_eq!(next_offset(2, 2, 1, Some(3)), None);
    assert_eq!(next_offset(0, 2, 2, None), Some(2));
    assert_eq!(next_offset(0, 2, 1, None), None);
    assert_eq!(text(&json!("a")), "a");
    assert_eq!(text(&json!(7)), "7");
}

#[test]
fn combined_answers_are_split_by_function() {
    let one = sections(json!({ "a": 1 }), &["overview"]);
    assert_eq!(one["overview"], json!({ "a": 1 }));
    let two = sections(json!({ "pages": 1 }), &["pages", "sources"]);
    assert_eq!(two["pages"], 1);
    assert_eq!(two["sources"], Value::Null);
}

#[test]
fn compact_drops_nulls_and_a_page_url_parts() {
    let page = json!({
        "protocol": "https:", "slashes": true, "auth": null, "host": "a.example",
        "port": null, "hostname": "a.example", "hash": null, "search": null, "query": null,
        "pathname": "/x", "path": "/x", "href": "https://a.example/x", "title": "X",
        "engagedTime": null, "visitors": 2
    });
    assert_eq!(
        compact(json!({ "list": [page], "none": null })),
        json!({ "list": [{ "path": "/x", "href": "https://a.example/x", "title": "X", "visitors": 2 }] })
    );
    let not_a_page = json!({ "host": "a", "query": "q" });
    assert_eq!(compact(not_a_page.clone()), not_a_page);
}

#[test]
fn dates_are_days_or_date_times() {
    let today = NOW.div_euclid(DAY);
    assert_eq!(day("from", "2026-12-01", today).unwrap(), "2026-12-01");
    assert_eq!(day("from", " today ", today).unwrap(), "2026-12-19");
    assert_eq!(day("from", "yesterday", today).unwrap(), "2026-12-18");
    assert_eq!(day("from", "7daysAgo", today).unwrap(), "2026-12-12");
    assert_eq!(
        day("to", "2026-12-01T09:00:00Z", today).unwrap(),
        "2026-12-01T09:00:00Z"
    );
    for bad in ["-7d", "2026-13-01", "1797667200", "2026-12-01Tnope"] {
        let message = format!("{:?}", day("from", bad, today).expect_err(bad));
        assert!(message.contains("is not a date"), "{message}");
        assert!(message.contains(bad), "{message}");
    }
    assert_eq!(range(None, None, today).unwrap(), Query::new());
}

#[test]
fn off_wasm_nothing_is_sent() {
    let sent = GoSquared::call_tool(request("listSites", &json!({})));
    assert!(sent.is_err(), "{sent:?}");
    assert!(now() > NOW);
}

#[test]
fn ships_its_skill_and_a_complete_manifest() {
    let manifest: Value = serde_json::from_str(MANIFEST).unwrap();
    assert_eq!(manifest["version"], env!("CARGO_PKG_VERSION"));
    assert_eq!(
        manifest["permissions"]["http"]["allow"],
        json!([DEFAULT_BASE_URL])
    );
    assert_eq!(manifest["inputs"][0]["name"], "site_token");
    assert_eq!(manifest["inputs"][1]["name"], "base_url");
    assert_eq!(manifest["inputs"][1]["default"], json!(DEFAULT_BASE_URL));
    assert_eq!(
        manifest["auth"]["schemes"],
        json!([{ "type": "query", "param": "api_key" }])
    );
    let instructions = manifest["instructions"].as_str().unwrap();
    assert!(instructions.contains("skill://gosquared/gosquared/SKILL.md"));
    let skill: Value = serde_json::from_str(
        &GoSquared::skills()
            .read("skill://gosquared/SKILL.md")
            .expect("the skill"),
    )
    .unwrap();
    let skill = skill[0]["text"].as_str().unwrap();
    let tools = manifest["tools"].as_array().unwrap();
    assert_eq!(tools.len(), TOOLS.len());
    for tool in tools {
        let name = tool["name"].as_str().unwrap();
        assert!(TOOLS.contains(&name), "{name}");
        assert!(
            skill.contains(&format!("## {name}\n")),
            "the skill shows {name}"
        );
        assert!(tool["inputSchema"]["examples"].is_array(), "{name}");
        assert!(tool["outputSchema"]["examples"].is_array(), "{name}");
        for hint in [
            "readOnlyHint",
            "destructiveHint",
            "idempotentHint",
            "openWorldHint",
        ] {
            assert!(tool["annotations"][hint].is_boolean(), "{name} {hint}");
        }
    }
}
