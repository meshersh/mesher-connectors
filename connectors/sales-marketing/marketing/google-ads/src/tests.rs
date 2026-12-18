// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use mesher_connectors_kit::fake::{FakeSettings, FakeTransport};
use mesher_sdk::http::{HttpError, Method};
use serde_json::{Value, json};

use super::*;

mod accounts;
mod campaigns;
mod create;
mod ideas;
mod keywords;
mod mutate;
mod query;
mod report;

pub(crate) const BASE: &str = "https://googleads.googleapis.com/v26";

pub(crate) fn request(tool: &str, body: &Value) -> ToolRequest {
    ToolRequest {
        tool: tool.into(),
        body: body.to_string(),
        ..ToolRequest::default()
    }
}

/// Runs `tool` with the default account set to 123-456-7890.
pub(crate) fn call(
    tool: &str,
    body: &Value,
    transport: &mut FakeTransport,
) -> Result<ToolResponse, ConnectorError> {
    let settings = FakeSettings::new([("customer_id", "123-456-7890")]);
    call_with(tool, body, transport, &settings)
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

/// An answer of the search endpoint with `rows`.
pub(crate) fn page(rows: &Value) -> String {
    json!({ "results": rows }).to_string()
}

#[test]
fn unknown_tools_are_not_found() {
    let answer = call("nope", &json!({}), &mut FakeTransport::default());
    assert_eq!(answer, Err(ConnectorError::NotFound("no tool nope".into())));
}

#[test]
fn off_wasm_nothing_is_sent() {
    let sent = GoogleAds::call_tool(request("listAccounts", &json!({})));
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
    let scheme = &manifest["auth"]["schemes"][0];
    assert_eq!(scheme["type"], "oauth2");
    assert_eq!(
        scheme["scopes"][0]["name"],
        "https://www.googleapis.com/auth/adwords"
    );
    let instructions = manifest["instructions"].as_str().unwrap();
    assert!(instructions.contains("skill://google-ads/google-ads/SKILL.md"));
    let skill = GoogleAds::skills()
        .read("skill://google-ads/SKILL.md")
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
            skill.contains(&format!("`{name}`")),
            "the skill shows {name}"
        );
    }
}

#[test]
fn every_tool_needs_an_account_when_none_is_set() {
    for (tool, body) in [
        (
            "query",
            json!({ "query": "SELECT customer.id FROM customer" }),
        ),
        ("performanceReport", json!({})),
        (
            "updateCampaign",
            json!({ "campaignId": "1", "status": "PAUSED" }),
        ),
        (
            "manageKeywords",
            json!({ "remove": [{ "criterionId": "2", "adGroupId": "1" }] }),
        ),
        ("keywordIdeas", json!({ "keywords": ["shoes"] })),
        (
            "mutate",
            json!({ "operations": [{ "campaignOperation": { "remove": "x" } }] }),
        ),
        ("createSearchCampaign", create::campaign()),
    ] {
        let message = invalid_of(call_with(
            tool,
            &body,
            &mut FakeTransport::default(),
            &FakeSettings::default(),
        ));
        assert!(message.starts_with("no customerId"), "{tool}: {message}");
    }
}

#[test]
fn a_call_signs_in_through_the_manager_it_names_or_the_input() {
    let settings = FakeSettings::new([
        ("customer_id", "customers/1112223333"),
        ("login_customer_id", "999-888-7777"),
        ("base_url", "https://proxy.test/"),
    ]);
    let body = json!({ "query": "SELECT customer.id FROM customer" });
    let mut transport = FakeTransport::answering([(200, "{}"), (200, "{}")]);
    call_with("query", &body, &mut transport, &settings).unwrap();
    assert_eq!(
        transport.sent[0].url,
        "https://proxy.test/v26/customers/1112223333/googleAds:search"
    );
    assert_eq!(transport.header(0, "login-customer-id"), Some("9998887777"));
    assert_eq!(transport.header(0, "accept"), Some("application/json"));
    assert_eq!(transport.header(0, "developer-token"), None);

    let body = json!({ "query": "SELECT customer.id FROM customer", "customerId": "4445556666", "loginCustomerId": "1-2-3" });
    call_with("query", &body, &mut transport, &settings).unwrap();
    assert!(transport.sent[1].url.contains("/customers/4445556666/"));
    assert_eq!(transport.header(1, "login-customer-id"), Some("123"));
}

#[test]
fn customer_ids_must_be_digits() {
    for (body, field) in [
        (json!({ "query": "q", "customerId": "acme" }), "customerId"),
        (json!({ "query": "q", "customerId": " - " }), "customerId"),
        (
            json!({ "query": "q", "loginCustomerId": "mcc" }),
            "loginCustomerId",
        ),
    ] {
        let message = invalid_of(call("query", &body, &mut FakeTransport::default()));
        assert!(message.starts_with(field), "{message}");
    }
}

#[test]
fn a_refusal_quotes_each_google_ads_error_with_its_code_and_field() {
    let refused = r#"{"error":{"code":400,"message":"Request contains an invalid argument.","status":"INVALID_ARGUMENT",
        "details":[{"@type":"type.googleapis.com/google.rpc.ErrorInfo","reason":"x"},
                   {"@type":"type.googleapis.com/google.ads.googleads.v26.errors.GoogleAdsFailure",
                    "errors":[{"errorCode":{"queryError":"UNRECOGNIZED_FIELD"},"message":"Unrecognized field in the query: 'campaign.nme'."},
                              {"errorCode":{"rangeError":"TOO_LOW"},"message":"Too low.",
                               "location":{"fieldPathElements":[{"fieldName":"operations","index":1},{"fieldName":"create"},{"fieldName":"amount_micros"}]}}],
                    "requestId":"r-1"}]}}"#;
    let mut transport = FakeTransport::answering([(400, refused)]);
    let answer = call("query", &json!({ "query": "q" }), &mut transport).unwrap();
    assert_eq!(
        error_of(&answer),
        "Google Ads answered 400: Unrecognized field in the query: 'campaign.nme'. (queryError.UNRECOGNIZED_FIELD); \
         Too low. (rangeError.TOO_LOW at operations[1].create.amount_micros) (request id r-1)"
    );
}

#[test]
fn a_refusal_without_a_failure_quotes_the_message() {
    let unauthenticated = r#"{"error":{"code":401,"message":"Request had invalid authentication credentials.","status":"UNAUTHENTICATED"}}"#;
    let bare_failure = r#"{"code":3,"message":"Request contains an invalid argument.","details":[{"errors":[{"message":"Required field is missing","errorCode":{"requestError":"REQUIRED_FIELD_MISSING"}}]}]}"#;
    let mut transport = FakeTransport::answering([
        (401, unauthenticated),
        (400, bare_failure),
        (503, "upstream down"),
    ]);
    let body = json!({ "query": "q" });
    let first = call("query", &body, &mut transport).unwrap();
    assert_eq!(
        error_of(&first),
        "Google Ads answered 401: Request had invalid authentication credentials."
    );
    let second = call("query", &body, &mut transport).unwrap();
    assert_eq!(
        error_of(&second),
        "Google Ads answered 400: Required field is missing (requestError.REQUIRED_FIELD_MISSING)"
    );
    let third = call("query", &body, &mut transport).unwrap();
    assert_eq!(error_of(&third), "Google Ads answered 503: upstream down");
}

#[test]
fn unreadable_answers_and_lost_connections_fail_the_call() {
    let body = json!({ "query": "q" });
    let mut transport = FakeTransport::answering([(200, "not json"), (200, r#"{"results":7}"#)]);
    for _ in 0..2 {
        let failed = call("query", &body, &mut transport);
        assert!(
            matches!(&failed, Err(ConnectorError::Upstream(m)) if m.starts_with("Google Ads sent an answer that could not be read")),
            "{failed:?}"
        );
    }
    let mut transport = FakeTransport::new([Err(HttpError::Transport("connection reset".into()))]);
    assert!(call("query", &body, &mut transport).is_err());
}

#[test]
fn the_helpers_read_and_check_what_they_are_given() {
    assert_eq!(tools::number(Some(&json!(2.5))), 2.5);
    assert_eq!(tools::number(Some(&json!("x"))), 0.0);
    assert_eq!(tools::count(Some(&json!(7))), 7);
    assert_eq!(tools::count(None), 0);
    assert_eq!(tools::last_id("customers/1/adGroupCriteria/2~3"), "3");
    assert_eq!(tools::last_id("customers/1/campaigns/9"), "9");
    assert!(tools::micros(f64::NAN, "x").is_err());
    assert!(tools::micros(2e9, "x").is_err());
    assert_eq!(tools::micros(0.75, "x").unwrap(), 750_000);
    assert!(tools::date("2026-1-01", "d").is_err());
    assert!(tools::date("2026/01/01", "d").is_err());
    assert!(tools::keyword_text(&"a ".repeat(11)).is_err());
    assert!(tools::keyword_text(&"a".repeat(81)).is_err());
    assert_eq!(tools::keyword_text(" shoes ").unwrap(), "shoes");
    assert_eq!(tools::MatchType::Broad.as_str(), "BROAD");
}

#[test]
fn a_search_method_is_a_post_with_the_query() {
    let mut transport = FakeTransport::answering([(200, "{}")]);
    call(
        "query",
        &json!({ "query": "SELECT customer.id FROM customer" }),
        &mut transport,
    )
    .unwrap();
    assert_eq!(transport.sent[0].method, Method::Post);
    assert_eq!(
        transport.sent[0].url,
        format!("{BASE}/customers/1234567890/googleAds:search")
    );
    assert_eq!(
        transport.body(0),
        json!({ "query": "SELECT customer.id FROM customer" })
    );
}

#[test]
fn a_body_that_does_not_fit_the_tool_is_refused() {
    for tool in [
        "listAccounts",
        "query",
        "performanceReport",
        "updateCampaign",
        "manageKeywords",
        "keywordIdeas",
        "createSearchCampaign",
        "mutate",
    ] {
        let message = invalid_of(call(
            tool,
            &json!({ "nope": 1 }),
            &mut FakeTransport::default(),
        ));
        assert!(
            message.contains("unknown field `nope`"),
            "{tool}: {message}"
        );
    }
}

#[test]
fn every_tool_turns_a_refusal_into_a_tool_error() {
    let refused = r#"{"error":{"code":400,"message":"Request contains an invalid argument.",
        "details":[{"errors":[{"errorCode":{"requestError":"BAD_RESOURCE_ID"},"message":"Bad id."}]}]}}"#;
    let row = page(&json!([{ "campaign": { "id": "1", "name": "N", "status": "PAUSED" } }]));
    for (tool, body, answers) in [
        ("performanceReport", json!({}), vec![(400, refused)]),
        (
            "updateCampaign",
            json!({ "campaignId": "1", "status": "PAUSED" }),
            vec![(400, refused)],
        ),
        (
            "updateCampaign",
            json!({ "campaignId": "1", "status": "PAUSED" }),
            vec![(200, row.as_str()), (400, refused)],
        ),
        (
            "manageKeywords",
            json!({ "adGroupId": "1", "remove": [{ "criterionId": "2" }] }),
            vec![(400, refused)],
        ),
        (
            "keywordIdeas",
            json!({ "keywords": ["a"] }),
            vec![(400, refused)],
        ),
        (
            "keywordIdeas",
            json!({ "keywords": ["a"] }),
            vec![(200, "{}"), (400, refused)],
        ),
        (
            "createSearchCampaign",
            create::campaign(),
            vec![(400, refused)],
        ),
        (
            "mutate",
            json!({ "operations": [{ "campaignOperation": { "remove": "x" } }] }),
            vec![(400, refused)],
        ),
    ] {
        let mut transport = FakeTransport::answering(answers);
        let answer = call(tool, &body, &mut transport).unwrap();
        assert_eq!(
            error_of(&answer),
            "Google Ads answered 400: Bad id. (requestError.BAD_RESOURCE_ID)",
            "{tool}"
        );
    }
}

#[test]
fn details_that_are_not_a_list_leave_the_message() {
    let odd = r#"{"error":{"code":400,"message":"Bad request.","details":"none"}}"#;
    let mut transport = FakeTransport::answering([(400, odd)]);
    let answer = call("query", &json!({ "query": "q" }), &mut transport).unwrap();
    assert_eq!(error_of(&answer), "Google Ads answered 400: Bad request.");
}
