// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use mesher_connectors_kit::fake::{FakeSettings, FakeTransport};
use mesher_sdk::http::{HttpError, Method};
use serde_json::{Value, json};

use super::*;

mod definitions;
mod fields;
mod key_events;
mod properties;
mod reports;
mod setup;

pub(crate) const ADMIN: &str = "https://analyticsadmin.googleapis.com/v1beta";
pub(crate) const DATA: &str = "https://analyticsdata.googleapis.com/v1beta";

pub(crate) fn request(tool: &str, body: &Value) -> ToolRequest {
    ToolRequest {
        tool: tool.into(),
        body: body.to_string(),
        ..ToolRequest::default()
    }
}

/// Runs `tool` with no input set.
pub(crate) fn call(
    tool: &str,
    body: &Value,
    transport: &mut FakeTransport,
) -> Result<ToolResponse, ConnectorError> {
    call_with(tool, body, transport, &FakeSettings::default())
}

pub(crate) fn call_with(
    tool: &str,
    body: &Value,
    transport: &mut FakeTransport,
    settings: &FakeSettings,
) -> Result<ToolResponse, ConnectorError> {
    finish(run(&request(tool, body), transport, settings))
}

pub(crate) fn structured_of(answer: &ToolResponse) -> Value {
    assert!(!answer.is_error, "{answer:?}");
    serde_json::from_str(answer.structured.as_deref().expect("structured content")).unwrap()
}

/// The text of a tool error.
pub(crate) fn error_of(answer: &ToolResponse) -> String {
    assert!(answer.is_error, "{answer:?}");
    wire::text_of(answer)
}

/// What an invalid input is refused with.
pub(crate) fn invalid_of(result: Result<ToolResponse, ConnectorError>) -> String {
    match result {
        Err(ConnectorError::InvalidInput(message)) => message,
        other => panic!("expected invalid input, got {other:?}"),
    }
}

/// An account summaries answer: Acme (1000) with Acme Shop (123456789)
/// and Acme Shop (staging) (987654321), and Beta (2000) with Beta Blog
/// (555).
pub(crate) fn summaries() -> String {
    json!({ "accountSummaries": [
        { "name": "accountSummaries/1000", "account": "accounts/1000", "displayName": "Acme", "propertySummaries": [
            { "property": "properties/123456789", "displayName": "Acme Shop", "propertyType": "PROPERTY_TYPE_ORDINARY", "parent": "accounts/1000", "canEdit": true },
            { "property": "properties/987654321", "displayName": "Acme Shop (staging)", "propertyType": "PROPERTY_TYPE_ORDINARY", "parent": "accounts/1000", "canEdit": false }
        ] },
        { "name": "accountSummaries/2000", "account": "accounts/2000", "displayName": "Beta", "propertySummaries": [
            { "property": "properties/555", "displayName": "Beta Blog", "propertyType": "PROPERTY_TYPE_ORDINARY", "parent": "accounts/2000", "canEdit": true }
        ] }
    ] })
    .to_string()
}

/// A Google refusal with `message`.
pub(crate) fn refusal(code: u16, message: &str) -> String {
    json!({ "error": { "code": code, "message": message, "status": "X" } }).to_string()
}

#[test]
fn unknown_tools_are_not_found() {
    let answer = call("nope", &json!({}), &mut FakeTransport::default());
    assert_eq!(answer, Err(ConnectorError::NotFound("no tool nope".into())));
}

#[test]
fn off_wasm_nothing_is_sent() {
    let sent = GoogleAnalytics::call_tool(request("listProperties", &json!({})));
    assert!(
        matches!(&sent, Err(ConnectorError::Upstream(m)) if m.contains("wasm32-wasip2")),
        "{sent:?}"
    );
}

#[test]
fn ships_its_skill_and_a_complete_manifest() {
    let manifest: Value = serde_json::from_str(MANIFEST).unwrap();
    assert_eq!(
        manifest["permissions"]["http"]["allow"][0],
        DEFAULT_BASE_URL
    );
    assert_eq!(
        manifest["permissions"]["http"]["allow"][1],
        DEFAULT_ADMIN_URL
    );
    let scheme = &manifest["auth"]["schemes"][0];
    assert_eq!(scheme["type"], "oauth2");
    assert_eq!(
        scheme["scopes"][0]["name"],
        "https://www.googleapis.com/auth/analytics.readonly"
    );
    let instructions = manifest["instructions"].as_str().unwrap();
    assert!(instructions.contains("skill://google-analytics/google-analytics/SKILL.md"));
    let skill = GoogleAnalytics::skills()
        .read("skill://google-analytics/SKILL.md")
        .expect("the skill");
    for tool in manifest["tools"].as_array().unwrap() {
        let name = tool["name"].as_str().unwrap();
        assert!(name.parse::<Tool>().is_ok(), "{name}");
        assert!(
            tool["inputSchema"]["examples"].is_array(),
            "{name} has examples"
        );
        assert!(
            tool["outputSchema"]["examples"].is_array(),
            "{name} has an output example"
        );
        assert!(
            skill.contains(&format!("## {name}")),
            "the skill shows {name}"
        );
    }
}

#[test]
fn a_body_that_does_not_fit_the_tool_is_refused() {
    for tool in [
        "listProperties",
        "getProperty",
        "runReport",
        "runRealtimeReport",
        "listFields",
        "createProperty",
        "updateProperty",
        "manageKeyEvents",
        "manageCustomDefinitions",
    ] {
        let message = invalid_of(call(
            tool,
            &json!({ "nope": 1 }),
            &mut FakeTransport::default(),
        ));
        assert!(message.contains("nope"), "{tool}: {message}");
    }
}

#[test]
fn a_refusal_quotes_google_and_a_lost_connection_fails_the_call() {
    let mut transport = FakeTransport::answering([(
        403,
        refusal(
            403,
            "User does not have sufficient permissions for this property.",
        )
        .as_str(),
    )]);
    let answer = call("getProperty", &json!({ "property": "1" }), &mut transport).unwrap();
    assert_eq!(
        error_of(&answer),
        "Google Analytics answered 403: User does not have sufficient permissions for this property."
    );
    let mut transport = FakeTransport::answering([(200, "not json")]);
    let failed = call("getProperty", &json!({ "property": "1" }), &mut transport);
    assert!(
        matches!(&failed, Err(ConnectorError::Upstream(m)) if m.starts_with("Google Analytics sent an answer that could not be read")),
        "{failed:?}"
    );
    let mut transport = FakeTransport::new([Err(HttpError::Transport("connection reset".into()))]);
    assert!(call("getProperty", &json!({ "property": "1" }), &mut transport).is_err());
}

#[test]
fn requests_go_to_the_inputs_base_urls_and_accept_json() {
    let settings = FakeSettings::new([
        ("base_url", "https://data.proxy.test/"),
        ("admin_base_url", "https://admin.proxy.test"),
        ("property", "properties/42"),
    ]);
    let mut transport = FakeTransport::answering([(200, "{}"), (200, "{}")]);
    call_with(
        "runReport",
        &json!({ "metrics": ["sessions"] }),
        &mut transport,
        &settings,
    )
    .unwrap();
    assert_eq!(
        transport.sent[0].url,
        "https://data.proxy.test/v1beta/properties/42:runReport"
    );
    assert_eq!(transport.sent[0].method, Method::Post);
    assert_eq!(transport.header(0, "accept"), Some("application/json"));
    assert_eq!(
        transport.header(0, "content-type"),
        Some("application/json")
    );
    call_with(
        "getProperty",
        &json!({ "include": [] }),
        &mut transport,
        &settings,
    )
    .unwrap();
    assert_eq!(
        transport.sent[1].url,
        "https://admin.proxy.test/v1beta/properties/42"
    );
}

/// Working scenarios that find their property or account by name: each
/// tool, its input and the answers it gets, in order.
fn scenarios() -> Vec<(&'static str, Value, Vec<String>)> {
    let summaries = summaries();
    let detail = properties::property_json("123456789", "Acme Shop");
    let mut setup = vec![summaries.clone()];
    setup.extend(properties::setup_answers());
    let stream = json!({ "name": "properties/123456789/dataStreams/9", "type": "WEB_DATA_STREAM" })
        .to_string();
    let key_events = json!({ "keyEvents": [{ "name": "properties/123456789/keyEvents/1", "eventName": "purchase" }] }).to_string();
    let dimensions = json!({ "customDimensions": [{ "name": "properties/123456789/customDimensions/2", "parameterName": "plan", "scope": "USER" }] }).to_string();
    let metrics = json!({ "customMetrics": [{ "name": "properties/123456789/customMetrics/3", "parameterName": "points", "scope": "EVENT" }] }).to_string();
    let named = "Acme Shop";
    vec![
        (
            "listProperties",
            json!({ "search": named, "details": true }),
            vec![summaries.clone(), detail.clone(), detail.clone()],
        ),
        ("getProperty", json!({ "property": named }), setup),
        (
            "runReport",
            json!({ "property": named, "metrics": ["sessions"] }),
            vec![summaries.clone(), "{}".into()],
        ),
        (
            "runRealtimeReport",
            json!({ "property": named, "metrics": ["activeUsers"] }),
            vec![summaries.clone(), "{}".into()],
        ),
        (
            "listFields",
            json!({ "property": named }),
            vec![summaries.clone(), "{}".into()],
        ),
        (
            "listFields",
            json!({ "property": named, "metrics": ["sessions"] }),
            vec![summaries.clone(), "{}".into()],
        ),
        (
            "createProperty",
            json!({ "account": "Acme", "displayName": "New", "timeZone": "UTC", "websiteUrl": "https://new.example" }),
            vec![summaries.clone(), detail.clone(), stream.clone()],
        ),
        (
            "updateProperty",
            json!({ "property": named, "displayName": "N", "eventDataRetention": "FOURTEEN_MONTHS", "addWebStream": { "url": "https://a.example" } }),
            vec![summaries.clone(), detail.clone(), "{}".into(), stream],
        ),
        (
            "manageKeyEvents",
            json!({ "property": named, "add": [{ "eventName": "a" }], "update": [{ "eventName": "purchase", "countingMethod": "ONCE_PER_EVENT" }], "remove": ["purchase"] }),
            vec![
                summaries.clone(),
                key_events,
                "{}".into(),
                "{}".into(),
                "{}".into(),
            ],
        ),
        (
            "manageCustomDefinitions",
            json!({ "property": named,
                    "dimensions": { "create": [{ "parameterName": "a", "displayName": "A", "scope": "EVENT" }], "update": [{ "name": "plan", "displayName": "P" }], "archive": ["plan"] },
                    "metrics": { "create": [{ "parameterName": "m", "displayName": "M", "measurementUnit": "STANDARD" }], "update": [{ "name": "points", "displayName": "Pts" }], "archive": ["points"] } }),
            vec![
                summaries,
                dimensions,
                metrics,
                "{}".into(),
                "{}".into(),
                "{}".into(),
                "{}".into(),
                "{}".into(),
                "{}".into(),
            ],
        ),
    ]
}

#[test]
fn every_tool_works_through_its_scenario() {
    for (tool, body, answers) in scenarios() {
        let mut transport = FakeTransport::answering(answers.iter().map(|a| (200, a.as_str())));
        let answer = call(tool, &body, &mut transport).unwrap();
        assert!(!answer.is_error, "{tool}: {answer:?}");
        assert_eq!(transport.sent.len(), answers.len(), "{tool}");
    }
}

/// The answers of a scenario with `failure` at `step`, the rest after it
/// for a tool that goes on.
fn failing_at(
    answers: &[String],
    step: usize,
    failure: Result<mesher_sdk::http::Response, HttpError>,
) -> FakeTransport {
    let ok = |a: &String| Ok(mesher_connectors_kit::fake::response(200, a));
    let mut replies: Vec<_> = answers[..step].iter().map(ok).collect();
    replies.push(failure);
    replies.extend(answers[step + 1..].iter().map(ok));
    FakeTransport::new(replies)
}

#[test]
fn a_refusal_or_a_lost_connection_at_any_step_stops_or_is_reported() {
    let refused = refusal(500, "Internal error.");
    for (tool, body, answers) in scenarios() {
        for step in 0..answers.len() {
            let failure = Ok(mesher_connectors_kit::fake::response(500, &refused));
            let answer = call(tool, &body, &mut failing_at(&answers, step, failure)).unwrap();
            assert!(
                answer.content.contains("Internal error."),
                "{tool} step {step}: {answer:?}"
            );
            let lost = Err(HttpError::Transport("reset".into()));
            assert!(
                call(tool, &body, &mut failing_at(&answers, step, lost)).is_err(),
                "{tool} step {step}"
            );
        }
    }
}
