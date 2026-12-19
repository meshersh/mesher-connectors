// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

#![expect(
    clippy::unreadable_literal,
    reason = "ids and timestamps written as Copper writes them"
)]

use mesher_connectors_kit::fake::{FakeSettings, FakeTransport, response};
use mesher_sdk::http::{HttpError, Method, Response};
use serde_json::{Value, json};

use super::*;
use crate::copper::{NameOrId, more_after, paging};

mod account;
mod activity;
mod pipeline;
mod records;

pub(crate) const API: &str = "https://api.copper.com/developer_api/v1";

/// The tools, by name, in the manifest's order.
const TOOLS: [&str; 8] = [
    "getAccount",
    "findRecords",
    "getRecord",
    "saveRecord",
    "moveOpportunity",
    "convertLead",
    "logActivity",
    "findActivities",
];

/// A transport answering 200 with each body in turn.
pub(crate) fn answering(bodies: &[String]) -> FakeTransport {
    FakeTransport::answering(bodies.iter().map(|body| (200, body.as_str())))
}

/// A 200 search answer with `X-PW-TOTAL: total`.
pub(crate) fn with_total(body: &Value, total: &str) -> Response {
    let mut answer = response(200, &body.to_string());
    answer.headers.push(("X-PW-TOTAL".into(), total.into()));
    answer
}

/// Copper's refusal of a wrong key or email, as the API really sends it.
pub(crate) const UNAUTHORIZED: &str = r#"{"error":"authentication error"}"#;

/// What the tools say about [`UNAUTHORIZED`].
pub(crate) const UNAUTHORIZED_TEXT: &str = "Copper answered 401: authentication error (the API key or its owner's email is wrong: generate a key in Copper under System settings > API Keys and log in again with the email of the user who made it)";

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

/// The method and path of every request sent.
pub(crate) fn sent(transport: &FakeTransport) -> Vec<String> {
    transport
        .sent
        .iter()
        .map(|sent| {
            let method = format!("{:?}", sent.method).to_uppercase();
            format!("{method} {}", sent.url.trim_start_matches(API))
        })
        .collect()
}

/// Runs `tool` once for each answer in `bodies`, failing at that step: every
/// request's refusal stops the tool with Copper's answer.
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
            "Copper answered 500",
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
fn every_request_carries_the_headers_copper_requires_but_the_key() {
    let mut transport = answering(&[json!({ "id": 1 }).to_string()]);
    call(
        "getAccount",
        &json!({ "include": ["account"] }),
        &mut transport,
    )
    .unwrap();
    assert_eq!(transport.sent[0].url, format!("{API}/account"));
    assert_eq!(transport.sent[0].method, Method::Get);
    assert_eq!(
        transport.header(0, "x-pw-application"),
        Some("developer_api")
    );
    assert_eq!(
        transport.header(0, "content-type"),
        Some("application/json")
    );
    assert_eq!(transport.header(0, "accept"), Some("application/json"));
    for added_by_the_host in ["x-pw-accesstoken", "x-pw-useremail"] {
        assert!(transport.header(0, added_by_the_host).is_none());
    }
}

#[test]
fn the_base_url_input_moves_every_request() {
    let settings = FakeSettings::new([("base_url", "https://proxy.test/")]);
    let mut transport = FakeTransport::answering([(200, r#"{"id":1}"#)]);
    let body = json!({ "include": ["account"] });
    finish(run(
        &request("getAccount", &body),
        &mut transport,
        &settings,
    ))
    .unwrap();
    assert_eq!(
        transport.sent[0].url,
        "https://proxy.test/developer_api/v1/account"
    );
}

#[test]
fn unknown_tools_and_bad_bodies_are_refused() {
    let mut transport = FakeTransport::default();
    assert_eq!(
        call("nope", &json!({}), &mut transport),
        Err(ConnectorError::NotFound("no tool nope".into()))
    );
    let message = invalid_of(call("getRecord", &json!({}), &mut transport));
    assert!(
        message.starts_with("body: missing field `type`"),
        "{message}"
    );
    let body = json!({ "type": "lead", "id": 1, "extra": 1 });
    let message = invalid_of(call("getRecord", &body, &mut transport));
    assert!(message.contains("unknown field `extra`"), "{message}");
    assert_eq!(transport.sent.len(), 0);
}

#[test]
fn every_tool_is_named() {
    for name in TOOLS {
        assert!(name.parse::<Tool>().is_ok(), "{name}");
    }
}

#[test]
fn refusals_quote_copper_in_each_of_its_shapes() {
    for (status, body, text) in [
        (401, UNAUTHORIZED, UNAUTHORIZED_TEXT),
        (
            404,
            r#"{"errors":[{"status":404,"title":"Resource not found","detail":"No such api endpoint"}]}"#,
            "Copper answered 404: Resource not found — No such api endpoint",
        ),
        (
            422,
            r#"{"success":false,"status":422,"message":"Validation Error: Name is required"}"#,
            "Copper answered 422: Validation Error: Name is required",
        ),
        (
            422,
            r#"{"errors":[{"title":"Invalid"},{"detail":"name is blank"},{}]}"#,
            "Copper answered 422: Invalid; name is blank; ",
        ),
        (
            429,
            r#"{"message":"Rate limit exceeded"}"#,
            "Copper answered 429: Rate limit exceeded (rate limited: Copper allows 180 requests a minute)",
        ),
        (
            500,
            "<html><body>500 Internal Server Error</body></html>",
            "Copper answered 500",
        ),
        (502, " Bad gateway \n", "Copper answered 502: Bad gateway"),
        (
            403,
            r#"{"status":403}"#,
            r#"Copper answered 403: {"status":403}"#,
        ),
        (503, "", "Copper answered 503"),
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
    for body in ["not json", "[1]"] {
        let mut transport = FakeTransport::answering([(200, body)]);
        let body = json!({ "type": "lead", "id": 1, "activities": 0 });
        let answer = call("getRecord", &body, &mut transport);
        let Err(ConnectorError::Upstream(message)) = answer else {
            panic!("{answer:?}");
        };
        assert!(
            message.starts_with("Copper sent an answer that could not be read"),
            "{message}"
        );
    }
    let mut transport = FakeTransport::answering([(200, "{}")]);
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
    assert_eq!(paging(None, None).ok(), Some((1, 20)));
    assert_eq!(paging(Some(500), Some(200)).ok(), Some((500, 200)));
    for (page, size, message) in [
        (Some(0), None, "page counts from 1"),
        (None, Some(0), "pageSize must be 1 to 200"),
        (None, Some(201), "pageSize must be 1 to 200"),
        (
            Some(501),
            Some(200),
            "Copper searches reach only the first 100000 records: narrow the filters",
        ),
    ] {
        let Err(Failure::Connector(ConnectorError::InvalidInput(text))) = paging(page, size) else {
            panic!("{page:?} {size:?} was taken");
        };
        assert_eq!(text, message);
    }
}

#[test]
fn more_follows_a_full_page_short_of_the_total_and_the_window() {
    assert!(more_after(1, 20, 20, None));
    assert!(more_after(1, 20, 20, Some(21)));
    assert!(!more_after(1, 20, 20, Some(20)));
    assert!(!more_after(1, 20, 19, None));
    assert!(!more_after(500, 200, 200, None));
}

#[test]
fn names_and_ids_match_items() {
    let stage = json!({ "id": 7, "name": "Qualified" });
    assert!(NameOrId::Id(7).matches(&stage));
    assert!(NameOrId::Name(" qualified ".into()).matches(&stage));
    assert!(NameOrId::Name("7".into()).matches(&stage));
    assert!(!NameOrId::Name("8".into()).matches(&stage));
    assert_eq!(NameOrId::Name(" 7 ".into()).id(), Some(7));
    assert_eq!(NameOrId::Name("Won".into()).id(), None);
    assert_eq!(NameOrId::Id(7).shown(), "7");
}

#[test]
fn every_tool_refuses_a_body_it_does_not_take() {
    for name in TOOLS {
        let mut transport = FakeTransport::default();
        let message = invalid_of(call(name, &json!({ "bogus": 1 }), &mut transport));
        assert!(message.starts_with("body: "), "{name}: {message}");
    }
}

#[test]
fn off_wasm_nothing_is_sent() {
    let sent = Copper::call_tool(request("getAccount", &json!({})));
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
        manifest["auth"]["schemes"],
        json!([{ "type": "header", "name": "X-PW-AccessToken", "second": { "name": "X-PW-UserEmail" } }])
    );
    let instructions = manifest["instructions"].as_str().unwrap();
    assert!(instructions.contains("skill://copper/copper-crm/SKILL.md"));
    let skill = Copper::skills()
        .read("skill://copper-crm/SKILL.md")
        .expect("the skill");
    let tools = manifest["tools"].as_array().unwrap();
    let names: Vec<&str> = tools.iter().map(|t| t["name"].as_str().unwrap()).collect();
    assert_eq!(names, TOOLS);
    for tool in tools {
        let name = tool["name"].as_str().unwrap();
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
}
