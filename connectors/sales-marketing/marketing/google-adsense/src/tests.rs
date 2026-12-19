// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use mesher_connectors_kit::fake::{FakeSettings, FakeTransport, response};
use mesher_sdk::http::{HttpError, Method, Response};
use serde_json::{Value, json};

use super::*;

mod accounts;
mod inventory;
mod reports;

pub(crate) const API: &str = "https://adsense.googleapis.com/v2";

/// The account every scenario works on.
pub(crate) const ACCOUNT: &str = "accounts/pub-1234567890123456";

/// Its `AdSense` for Content ad client.
pub(crate) const CLIENT: &str = "accounts/pub-1234567890123456/adclients/ca-pub-1234567890123456";

/// 2026-12-19T09:00:00Z.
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

/// Runs `tool` on `answers` (each a 200) and gives its structured answer.
pub(crate) fn answer_of(tool: &str, body: &Value, answers: &[String]) -> (Value, FakeTransport) {
    let mut transport = FakeTransport::answering(answers.iter().map(|a| (200, a.as_str())));
    let answer = call(tool, body, &mut transport).unwrap();
    (structured_of(&answer), transport)
}

pub(crate) fn structured_of(answer: &ToolResponse) -> Value {
    assert!(!answer.is_error, "{answer:?}");
    serde_json::from_str(answer.structured.as_deref().expect("structured content")).unwrap()
}

/// The text of a tool error.
pub(crate) fn error_of(answer: &ToolResponse) -> String {
    assert!(answer.is_error, "{answer:?}");
    let blocks: Value = serde_json::from_str(&answer.content).unwrap();
    blocks[0]["text"].as_str().unwrap().to_owned()
}

/// What an invalid input is refused with.
pub(crate) fn invalid_of(result: Result<ToolResponse, ConnectorError>) -> String {
    match result {
        Err(ConnectorError::InvalidInput(message)) => message,
        other => panic!("expected invalid input, got {other:?}"),
    }
}

/// `tool`'s refusal of `body`, sending nothing.
pub(crate) fn refused(tool: &str, body: &Value) -> String {
    invalid_of(call(tool, body, &mut FakeTransport::default()))
}

/// An accounts answer with the one account.
pub(crate) fn one_account() -> String {
    json!({ "accounts": [account_record(ACCOUNT, "Example Media")] }).to_string()
}

/// An account as the API sends it.
pub(crate) fn account_record(name: &str, display: &str) -> Value {
    json!({
        "name": name,
        "displayName": display,
        "state": "READY",
        "timeZone": { "id": "Europe/Berlin" },
        "premium": false,
        "pendingTasks": [],
        "createTime": "2019-04-02T09:15:00Z"
    })
}

/// An ad clients answer: the content client and a search one.
pub(crate) fn clients() -> String {
    json!({ "adClients": [
        { "name": CLIENT, "reportingDimensionId": "ca-pub-1234567890123456", "productCode": "AFC", "state": "READY" },
        { "name": format!("{ACCOUNT}/adclients/partner-pub-1234567890123456"), "reportingDimensionId": "partner-pub-1234567890123456", "productCode": "AFS", "state": "READY" }
    ] })
    .to_string()
}

/// An ad units answer with `units` as `(id, name, state)`.
pub(crate) fn units(units: &[(&str, &str, &str)]) -> String {
    let units: Vec<Value> = units
        .iter()
        .map(|(id, name, state)| {
            json!({
                "name": format!("{CLIENT}/adunits/{id}"),
                "displayName": name,
                "state": state,
                "contentAdsSettings": { "type": "DISPLAY", "size": "300x250" },
                "reportingDimensionId": format!("ca-pub-1234567890123456:{id}")
            })
        })
        .collect();
    json!({ "adUnits": units }).to_string()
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
    let sent = GoogleAdsense::call_tool(request("listAccounts", &json!({})));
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
        "https://www.googleapis.com/auth/adsense.readonly"
    );
    assert_eq!(scheme["scopes"].as_array().unwrap().len(), 1);
    let instructions = manifest["instructions"].as_str().unwrap();
    assert!(instructions.contains("skill://google-adsense/google-adsense/SKILL.md"));
    let skill = GoogleAdsense::skills()
        .read("skill://google-adsense/SKILL.md")
        .expect("the skill");
    for tool in manifest["tools"].as_array().unwrap() {
        let name = tool["name"].as_str().unwrap();
        assert!(name.parse::<Tool>().is_ok(), "{name}");
        assert!(tool["inputSchema"]["examples"].is_array(), "{name}");
        assert!(tool["outputSchema"]["examples"].is_array(), "{name}");
        assert_eq!(tool["annotations"]["readOnlyHint"], true, "{name}");
        assert!(skill.contains(&format!("## {name}")), "{name}");
    }
}

/// Every tool.
const TOOLS: [&str; 8] = [
    "listAccounts",
    "getAccountStatus",
    "listSites",
    "listAdUnits",
    "listChannels",
    "getAdCode",
    "runReport",
    "runSavedReport",
];

#[test]
fn a_body_that_does_not_fit_the_tool_is_refused() {
    for tool in TOOLS {
        let message = refused(tool, &json!({ "bogus": 1 }));
        assert!(message.contains("bogus"), "{tool}: {message}");
    }
}

#[test]
fn a_refusal_quotes_google_and_a_bad_answer_fails_the_call() {
    let message = "User does not have sufficient permissions.";
    let mut transport = FakeTransport::answering([(403, refusal(403, message).as_str())]);
    let answer = call("listAccounts", &json!({}), &mut transport).unwrap();
    assert_eq!(
        error_of(&answer),
        format!("Google AdSense answered 403: {message}")
    );
    let mut transport = FakeTransport::answering([(200, "not json")]);
    let failed = call("listAccounts", &json!({}), &mut transport);
    assert!(
        matches!(&failed, Err(ConnectorError::Upstream(m)) if m.starts_with("Google AdSense sent an answer that could not be read")),
        "{failed:?}"
    );
}

#[test]
fn requests_go_to_the_base_url_for_the_account_input() {
    let settings = FakeSettings::new([("base_url", "https://proxy.test/"), ("account", "pub-42")]);
    let mut transport = FakeTransport::answering([(200, "{}")]);
    call_with("listSites", &json!({}), &mut transport, &settings).unwrap();
    assert_eq!(
        transport.sent[0].url,
        "https://proxy.test/v2/accounts/pub-42/sites"
    );
    assert_eq!(transport.sent[0].method, Method::Get);
    assert_eq!(transport.header(0, "accept"), Some("application/json"));
}

#[test]
fn lists_are_read_page_after_page() {
    let first =
        json!({ "accounts": [account_record("accounts/pub-1", "A")], "nextPageToken": "t/2" });
    let second =
        json!({ "accounts": [account_record("accounts/pub-2", "B")], "nextPageToken": "" });
    let (out, transport) = answer_of(
        "listAccounts",
        &json!({}),
        &[first.to_string(), second.to_string()],
    );
    assert_eq!(out["accounts"].as_array().unwrap().len(), 2);
    assert_eq!(
        transport.sent[1].url,
        format!("{API}/accounts?pageToken=t%2F2")
    );
}

/// Working scenarios: each tool, its input and the answers it gets, in
/// order.
fn scenarios() -> Vec<(&'static str, Value, Vec<String>)> {
    let accounts = one_account();
    let one = json!({ "accounts": [] }).to_string();
    let empty = String::from("{}");
    let unit = units(&[("1", "Sidebar", "ACTIVE")]);
    let channels = json!({ "customChannels": [{ "name": format!("{CLIENT}/customchannels/9"), "displayName": "Home" }] })
        .to_string();
    let report = reports::report_answer();
    let saved = json!({ "savedReports": [{ "name": format!("{ACCOUNT}/reports/r1"), "title": "By country" }] })
        .to_string();
    vec![
        (
            "listAccounts",
            json!({ "includeChildren": true }),
            vec![accounts.clone(), one],
        ),
        (
            "getAccountStatus",
            json!({ "account": "Example Media" }),
            vec![
                accounts.clone(),
                empty.clone(),
                empty.clone(),
                empty.clone(),
                empty.clone(),
                empty.clone(),
            ],
        ),
        (
            "listSites",
            json!({}),
            vec![accounts.clone(), empty.clone()],
        ),
        (
            "listAdUnits",
            json!({}),
            vec![accounts.clone(), clients(), unit.clone()],
        ),
        (
            "listChannels",
            json!({ "adClient": "ca-pub-1234567890123456", "withAdUnits": true }),
            vec![
                accounts.clone(),
                clients(),
                channels,
                unit.clone(),
                empty.clone(),
            ],
        ),
        (
            "getAdCode",
            json!({ "adUnit": "Sidebar", "adBlockingRecovery": true }),
            vec![
                accounts.clone(),
                clients(),
                unit,
                empty.clone(),
                empty.clone(),
            ],
        ),
        (
            "runReport",
            json!({ "dimensions": ["COUNTRY_NAME"], "compareTo": "previousYear" }),
            vec![accounts.clone(), report.clone(), report.clone()],
        ),
        (
            "getAdCode",
            json!({}),
            vec![accounts.clone(), clients(), empty.clone()],
        ),
        (
            "runSavedReport",
            json!({}),
            vec![accounts.clone(), saved.clone()],
        ),
        (
            "runSavedReport",
            json!({ "report": "by country" }),
            vec![accounts, saved, report],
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

/// The answers of a scenario with `failure` at `step`.
fn failing_at(
    answers: &[String],
    step: usize,
    failure: Result<Response, HttpError>,
) -> FakeTransport {
    let ok = |a: &String| Ok(response(200, a));
    let mut replies: Vec<_> = answers[..step].iter().map(ok).collect();
    replies.push(failure);
    FakeTransport::new(replies)
}

#[test]
fn a_refusal_or_a_lost_connection_at_any_step_stops_the_tool() {
    let refused = refusal(500, "Internal error.");
    for (tool, body, answers) in scenarios() {
        for step in 0..answers.len() {
            let failure = Ok(response(500, &refused));
            let answer = call(tool, &body, &mut failing_at(&answers, step, failure)).unwrap();
            assert!(
                error_of(&answer).contains("Internal error."),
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
