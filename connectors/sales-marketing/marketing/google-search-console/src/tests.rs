// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use mesher_connectors_kit::fake::{FakeSettings, FakeTransport, response};
use mesher_sdk::http::{HttpError, Method, Response};
use serde_json::{Value, json};

use super::*;

mod analytics;
mod inspect;
mod sitemaps;
mod sites;

pub(crate) const API: &str = "https://searchconsole.googleapis.com";

/// 2026-12-19T09:00:00Z, which is 19 December in Pacific Time.
pub(crate) const NOW: i64 = 1_797_670_800;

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
    finish(run(&request(tool, body), transport, settings, NOW))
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

/// A sites answer: the Domain property example.com (owner), the
/// URL-prefix property `https://shop.example.com/` (full user) and the
/// unverified `https://www.example.org/`.
pub(crate) fn sites_answer() -> String {
    json!({ "siteEntry": [
        { "siteUrl": "sc-domain:example.com", "permissionLevel": "SITE_OWNER" },
        { "siteUrl": "https://shop.example.com/", "permissionLevel": "SITE_FULL_USER" },
        { "siteUrl": "https://www.example.org/", "permissionLevel": "SITE_UNVERIFIED_USER" }
    ] })
    .to_string()
}

/// A sites answer with one property.
pub(crate) fn one_site() -> String {
    json!({ "siteEntry": [{ "siteUrl": "sc-domain:example.com", "permissionLevel": "SITE_OWNER" }] })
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
    let sent = GoogleSearchConsole::call_tool(request("listSites", &json!({})));
    assert!(
        matches!(&sent, Err(ConnectorError::Upstream(m)) if m.contains("wasm32-wasip2")),
        "{sent:?}"
    );
    assert!(now() > 1_790_000_000, "the clock reads the real time");
}

#[test]
fn ships_its_skill_and_a_complete_manifest() {
    let manifest: Value = serde_json::from_str(MANIFEST).unwrap();
    assert_eq!(
        manifest["permissions"]["http"]["allow"][0],
        DEFAULT_BASE_URL
    );
    let scheme = &manifest["auth"]["schemes"][0];
    assert_eq!(scheme["type"], "oauth2");
    assert_eq!(
        scheme["scopes"][0]["name"],
        "https://www.googleapis.com/auth/webmasters.readonly"
    );
    assert_eq!(
        scheme["scopes"][1]["name"],
        "https://www.googleapis.com/auth/webmasters"
    );
    let instructions = manifest["instructions"].as_str().unwrap();
    assert!(instructions.contains("skill://google-search-console/google-search-console/SKILL.md"));
    let skill = GoogleSearchConsole::skills()
        .read("skill://google-search-console/SKILL.md")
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

/// Every tool.
const TOOLS: [&str; 6] = [
    "listSites",
    "manageSites",
    "querySearchAnalytics",
    "listSitemaps",
    "manageSitemaps",
    "inspectUrls",
];

#[test]
fn a_body_that_does_not_fit_the_tool_is_refused() {
    for tool in TOOLS {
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
    let message = "User does not have sufficient permission for site 'https://www.example.com/'.";
    let mut transport = FakeTransport::answering([(403, refusal(403, message).as_str())]);
    let answer = call("listSites", &json!({}), &mut transport).unwrap();
    assert_eq!(
        error_of(&answer),
        format!("Google Search Console answered 403: {message}")
    );
    let mut transport = FakeTransport::answering([(200, "not json")]);
    let failed = call("listSites", &json!({}), &mut transport);
    assert!(
        matches!(&failed, Err(ConnectorError::Upstream(m)) if m.starts_with("Google Search Console sent an answer that could not be read")),
        "{failed:?}"
    );
    let mut transport = FakeTransport::new([Err(HttpError::Transport("connection reset".into()))]);
    assert!(call("listSites", &json!({}), &mut transport).is_err());
}

#[test]
fn requests_go_to_the_base_url_and_accept_json() {
    let settings = FakeSettings::new([
        ("base_url", "https://proxy.test/"),
        ("site", "https://www.example.com/"),
    ]);
    let mut transport = FakeTransport::answering([(200, "{}"), (200, "{}")]);
    call_with("listSitemaps", &json!({}), &mut transport, &settings).unwrap();
    assert_eq!(
        transport.sent[0].url,
        "https://proxy.test/webmasters/v3/sites/https%3A%2F%2Fwww.example.com%2F/sitemaps"
    );
    assert_eq!(transport.sent[0].method, Method::Get);
    assert_eq!(transport.header(0, "accept"), Some("application/json"));
    call_with(
        "inspectUrls",
        &json!({ "urls": ["https://www.example.com/a"] }),
        &mut transport,
        &settings,
    )
    .unwrap();
    assert_eq!(
        transport.sent[1].url,
        "https://proxy.test/v1/urlInspection/index:inspect"
    );
    assert_eq!(
        transport.header(1, "content-type"),
        Some("application/json")
    );
}

/// Working scenarios that look their property up: each tool, its input
/// and the answers it gets, in order.
fn scenarios() -> Vec<(&'static str, Value, Vec<String>)> {
    let sites = sites_answer();
    let rows = json!({ "rows": [{ "keys": ["a"], "clicks": 1, "impressions": 2, "ctr": 0.5, "position": 1 }] })
        .to_string();
    let totals = json!({ "rows": [{ "clicks": 1, "impressions": 2, "ctr": 0.5, "position": 1 }] })
        .to_string();
    let maps = json!({ "sitemap": [{ "path": "https://example.com/s.xml" }] }).to_string();
    let inspected =
        json!({ "inspectionResult": { "indexStatusResult": { "verdict": "PASS" } } }).to_string();
    vec![
        ("listSites", json!({}), vec![sites.clone()]),
        (
            "manageSites",
            json!({ "add": ["example.net"], "remove": ["https://old.example.com"] }),
            vec![String::new(), String::new(), sites.clone()],
        ),
        (
            "querySearchAnalytics",
            json!({ "site": "example.com", "dimensions": ["query"], "compareTo": "previousYear" }),
            vec![sites.clone(), rows.clone(), totals.clone(), rows, totals],
        ),
        (
            "listSitemaps",
            json!({ "site": "shop.example.com" }),
            vec![sites.clone(), maps.clone()],
        ),
        (
            "manageSitemaps",
            json!({ "site": "example.com", "submit": ["https://example.com/s.xml"], "delete": ["https://example.com/old.xml"] }),
            vec![sites.clone(), String::new(), String::new(), maps],
        ),
        (
            "inspectUrls",
            json!({ "urls": ["https://example.com/a", "https://shop.example.com/b"] }),
            vec![sites, inspected.clone(), inspected],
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
    failure: Result<Response, HttpError>,
) -> FakeTransport {
    let ok = |a: &String| Ok(response(200, a));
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
            let failure = Ok(response(500, &refused));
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
