// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use mesher_connectors_kit::fake::{FakeSettings, FakeTransport};
use mesher_sdk::http::{HttpError, Method};
use serde_json::{Value, json};

use super::*;

mod account;
mod activity;
mod deals;
mod records;

pub(crate) const API: &str = "https://api.getbase.com/v2";

/// Sell's answer of one resource.
pub(crate) fn one_of(data: &Value) -> String {
    json!({ "data": data, "meta": { "type": "x" } }).to_string()
}

/// Sell's answer of a list page, with a next page when `more`.
pub(crate) fn list_of(items: &[Value], more: bool) -> String {
    let mut links = json!({ "self": "https://api.getbase.com/v2/x?page=1" });
    if more {
        links["next_page"] = json!("https://api.getbase.com/v2/x?page=2");
    }
    json!({
        "items": items.iter().map(|data| json!({ "data": data, "meta": { "type": "x" } })).collect::<Vec<_>>(),
        "meta": { "type": "collection", "count": items.len(), "links": links },
    })
    .to_string()
}

/// A transport answering 200 with each body in turn.
pub(crate) fn answering(bodies: &[String]) -> FakeTransport {
    FakeTransport::answering(bodies.iter().map(|body| (200, body.as_str())))
}

/// Sell's refusal of a missing or wrong token, as the API really sends it.
pub(crate) const UNAUTHORIZED: &str = r#"{"errors":[{"error":{"code":"unauthorized", "details":"Required access token is missing, malformed, expired, or invalid.", "message":"request is unauthorized"}, "meta": {"type": "error","links": {"more_info": "https://developers.getbase.com/docs/rest/articles/errors"}}}], "meta": {"type": "collection","logref": "a6c2ddbf2a7d0dfd-IAD", "links": {"more_info": "https://developers.getbase.com/docs/rest/articles/errors"}, "http_status": "401 Unauthorized"}}"#;

/// What the tools say about [`UNAUTHORIZED`].
pub(crate) const UNAUTHORIZED_TEXT: &str = "Zendesk Sell answered 401: request is unauthorized — Required access token is missing, malformed, expired, or invalid. (unauthorized) (the access token is missing, wrong or revoked: create a personal access token in Sell under Settings > Integrations > OAuth > Access Tokens and log in again)";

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
    finish(run(
        &request(tool, body),
        transport,
        &FakeSettings::default(),
    ))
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

/// The URLs of every request sent.
pub(crate) fn urls(transport: &FakeTransport) -> Vec<String> {
    transport.sent.iter().map(|sent| sent.url.clone()).collect()
}

#[test]
fn every_request_carries_the_user_agent_sell_requires() {
    let me = json!({ "id": 501, "name": "Jo", "email": "jo@acme.example", "role": "admin", "status": "active" });
    let mut transport = answering(&[one_of(&me)]);
    call("getAccount", &json!({ "include": [] }), &mut transport).unwrap();
    assert_eq!(transport.sent[0].url, format!("{API}/users/self"));
    assert_eq!(transport.sent[0].method, Method::Get);
    assert_eq!(
        transport.header(0, "user-agent"),
        Some(concat!(
            "mesher-zendesk-sell/",
            env!("CARGO_PKG_VERSION"),
            " (+https://github.com/meshersh/mesher-connectors)"
        ))
    );
    assert_eq!(transport.header(0, "accept"), Some("application/json"));
    assert!(
        transport.header(0, "authorization").is_none(),
        "the host adds the token"
    );
}

#[test]
fn the_base_url_input_moves_every_request() {
    let settings = FakeSettings::new([("base_url", "https://proxy.test/")]);
    let mut transport = FakeTransport::answering([(200, r#"{"data":{"id":1}}"#)]);
    let body = json!({ "include": [] });
    finish(run(
        &request("getAccount", &body),
        &mut transport,
        &settings,
    ))
    .unwrap();
    assert_eq!(transport.sent[0].url, "https://proxy.test/v2/users/self");
}

#[test]
fn a_body_is_sent_in_sells_envelope() {
    let mut transport = answering(&[one_of(&json!({ "id": 1 }))]);
    let body = json!({ "type": "lead", "id": 7, "content": "hi" });
    call("addNote", &body, &mut transport).unwrap();
    assert_eq!(transport.sent[0].method, Method::Post);
    assert_eq!(
        transport.header(0, "content-type"),
        Some("application/json")
    );
    assert_eq!(
        transport.body(0),
        json!({ "data": { "resource_type": "lead", "resource_id": 7, "content": "hi" }, "meta": { "type": "note" } })
    );
}

#[test]
fn unknown_tools_and_bad_bodies_are_refused() {
    let mut transport = FakeTransport::default();
    assert_eq!(
        call("nope", &json!({}), &mut transport),
        Err(ConnectorError::NotFound("no tool nope".into()))
    );
    let message = invalid_of(call(
        "getRecord",
        &json!({ "type": "lead" }),
        &mut transport,
    ));
    assert!(message.starts_with("body: missing field `id`"), "{message}");
    let body = json!({ "type": "lead", "id": 1, "extra": 1 });
    let message = invalid_of(call("getRecord", &body, &mut transport));
    assert!(message.contains("unknown field `extra`"), "{message}");
    assert_eq!(transport.sent.len(), 0);
}

#[test]
fn every_tool_is_named() {
    for name in [
        "getAccount",
        "findRecords",
        "getRecord",
        "saveRecord",
        "moveDeal",
        "addNote",
        "saveTask",
        "logCall",
        "findActivity",
    ] {
        assert!(name.parse::<Tool>().is_ok(), "{name}");
    }
}

#[test]
fn refusals_quote_sell_with_the_field_and_code() {
    let invalid = r#"{"errors":[
        {"error":{"resource":"contact","field":"/data/last_name","code":"blank","message":"can't be blank","details":"can't be blank"},"meta":{"type":"error"}},
        {"error":{"field":"/data/address/city","code":"invalid_type","message":"","details":"must be a string"}},
        {"code":"unknown","message":"plain"},
        {"error":{"message":"no code"}}],
        "meta":{"type":"errors","http_status":"422 Unprocessable Entity"}}"#;
    for (status, body, text) in [
        (401, UNAUTHORIZED, UNAUTHORIZED_TEXT),
        (
            422,
            invalid,
            "Zendesk Sell answered 422: last_name: can't be blank (blank); address.city: must be a string (invalid_type); plain (unknown); no code",
        ),
        (
            429,
            r#"{"errors":[{"error":{"code":"rate_limit_exceeded","message":"too many requests"}}]}"#,
            "Zendesk Sell answered 429: too many requests (rate_limit_exceeded) (rate limited: Sell allows 10 requests a second per token)",
        ),
        (
            500,
            "<html><body>500 Internal Server Error</body></html>",
            "Zendesk Sell answered 500",
        ),
        (
            502,
            " Bad gateway \n",
            "Zendesk Sell answered 502: Bad gateway",
        ),
        (
            404,
            r#"{"message":"gone"}"#,
            r#"Zendesk Sell answered 404: {"message":"gone"}"#,
        ),
        (503, "", "Zendesk Sell answered 503"),
    ] {
        let mut transport = FakeTransport::answering([(status, body)]);
        let answer = call(
            "getRecord",
            &json!({ "type": "lead", "id": 1 }),
            &mut transport,
        );
        assert_eq!(error_of(answer), text);
    }
}

#[test]
fn unreadable_answers_and_failed_requests_are_errors_of_the_call() {
    for body in ["not json", r#"{"data":[1]}"#] {
        let mut transport = FakeTransport::answering([(200, body)]);
        let body = json!({ "type": "lead", "id": 1, "related": false });
        let answer = call("getRecord", &body, &mut transport);
        let Err(ConnectorError::Upstream(message)) = answer else {
            panic!("{answer:?}");
        };
        assert!(
            message.starts_with("Zendesk Sell sent an answer that could not be read"),
            "{message}"
        );
    }
    let mut transport = FakeTransport::answering([(200, r#"{"items":{}}"#)]);
    let answer = call("findRecords", &json!({ "type": "lead" }), &mut transport);
    assert!(
        matches!(answer, Err(ConnectorError::Upstream(_))),
        "{answer:?}"
    );
    let mut transport = FakeTransport::new([Err(HttpError::Transport("down".into()))]);
    let answer = call("findRecords", &json!({ "type": "lead" }), &mut transport);
    assert_eq!(
        answer,
        Err(ConnectorError::Upstream("request failed: down".into()))
    );
}

#[test]
fn paging_is_checked_before_anything_is_sent() {
    let mut transport = FakeTransport::default();
    for (body, message) in [
        (json!({ "type": "lead", "page": 0 }), "page counts from 1"),
        (
            json!({ "type": "lead", "perPage": 0 }),
            "perPage must be 1 to 100",
        ),
        (
            json!({ "type": "lead", "perPage": 101 }),
            "perPage must be 1 to 100",
        ),
    ] {
        assert_eq!(
            invalid_of(call("findRecords", &body, &mut transport)),
            message
        );
    }
    assert_eq!(transport.sent.len(), 0);
}

#[test]
fn a_null_or_missing_next_page_link_means_no_more() {
    for body in [
        r#"{"items":[],"meta":{"links":{"next_page":null}}}"#,
        r#"{"items":[]}"#,
    ] {
        let mut transport = FakeTransport::answering([(200, body)]);
        let answer = ok("findRecords", &json!({ "type": "lead" }), &mut transport);
        assert_eq!(answer["more"], json!(false));
    }
}

/// Runs `tool` once for each answer in `bodies`, failing at that step: every
/// request's refusal stops the tool with Sell's answer.
pub(crate) fn fails_at_every_step(tool: &str, body: &Value, bodies: &[String]) {
    for step in 0..bodies.len() {
        let mut answers: Vec<(u16, &str)> = bodies[..step]
            .iter()
            .map(|body| (200, body.as_str()))
            .collect();
        answers.push((500, ""));
        let mut transport = FakeTransport::answering(answers);
        assert_eq!(
            error_of(call(tool, body, &mut transport)),
            "Zendesk Sell answered 500",
            "{tool} failing at step {step}"
        );
        assert_eq!(
            transport.sent.len(),
            step + 1,
            "{tool} stops at step {step}"
        );
    }
}

#[test]
fn every_tool_refuses_a_body_it_does_not_take() {
    for name in [
        "getAccount",
        "findRecords",
        "getRecord",
        "saveRecord",
        "moveDeal",
        "addNote",
        "saveTask",
        "logCall",
        "findActivity",
    ] {
        let mut transport = FakeTransport::default();
        let message = invalid_of(call(name, &json!({ "bogus": 1 }), &mut transport));
        assert!(message.starts_with("body: "), "{name}: {message}");
    }
}

#[test]
fn off_wasm_nothing_is_sent() {
    let sent = ZendeskSell::call_tool(request("getAccount", &json!({})));
    assert!(
        matches!(&sent, Err(ConnectorError::Upstream(m)) if m.contains("wasm32-wasip2")),
        "{sent:?}"
    );
}

#[test]
fn ships_its_skill_and_a_complete_manifest() {
    let manifest: Value = serde_json::from_str(MANIFEST).unwrap();
    assert_eq!(manifest["version"], env!("CARGO_PKG_VERSION"));
    assert_eq!(
        manifest["permissions"]["http"]["allow"],
        json!([DEFAULT_BASE_URL])
    );
    assert_eq!(
        manifest["auth"],
        json!({ "required": true, "schemes": [{ "type": "bearer" }] })
    );
    let instructions = manifest["instructions"].as_str().unwrap();
    assert!(instructions.contains("skill://zendesk-sell/sell-crm/SKILL.md"));
    let skill = ZendeskSell::skills()
        .read("skill://sell-crm/SKILL.md")
        .expect("the skill");
    for tool in manifest["tools"].as_array().unwrap() {
        let name = tool["name"].as_str().unwrap();
        assert!(name.parse::<Tool>().is_ok(), "{name}");
        assert!(
            skill.contains(&format!("### {name}")),
            "the skill shows {name}"
        );
        for hint in [
            "readOnlyHint",
            "destructiveHint",
            "idempotentHint",
            "openWorldHint",
        ] {
            assert!(tool["annotations"][hint].is_boolean(), "{name} {hint}");
        }
    }
    assert_eq!(manifest["tools"].as_array().unwrap().len(), 9);
}
