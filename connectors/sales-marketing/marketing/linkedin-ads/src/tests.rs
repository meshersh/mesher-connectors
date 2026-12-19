// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use mesher_connectors_kit::fake::{FakeSettings, FakeTransport, response};
use mesher_sdk::http::HttpError;
use serde_json::{Value, json};

use super::*;

mod accounts;
mod analytics;
mod campaigns;
mod create;
mod targeting;
mod update;

pub(crate) const ACCOUNT: &str = "512345678";
pub(crate) const GROUP: &str = "615432109";
pub(crate) const CAMPAIGN: &str = "701234567";
pub(crate) const CREATIVE: &str = "801234567";

/// What `adAccountUsers?q=authenticatedUser` answers for a member with one
/// account.
pub(crate) const ONE_ROLE: &str = r#"{"elements":[{"account":"urn:li:sponsoredAccount:512345678","role":"ACCOUNT_MANAGER","user":"urn:li:person:K1RwyVNukt"}],"paging":{"count":1,"start":0,"total":1}}"#;

/// What `adAccounts/{id}` answers.
pub(crate) const ACCOUNT_INFO: &str = r#"{"id":512345678,"name":"Example Bakery Ads","currency":"USD","reference":"urn:li:organization:2414183","status":"ACTIVE","type":"BUSINESS"}"#;

pub(crate) const EMPTY: &str = r#"{"elements":[]}"#;

const TOOLS: [&str; 11] = [
    "listAdAccounts",
    "listCampaigns",
    "listCreatives",
    "createCampaignGroup",
    "createCampaign",
    "updateCampaign",
    "setStatus",
    "createCreative",
    "getAdAnalytics",
    "findTargeting",
    "estimateAudience",
];

pub(crate) fn request(tool: &str, body: &Value) -> ToolRequest {
    ToolRequest {
        tool: tool.into(),
        body: body.to_string(),
        ..ToolRequest::default()
    }
}

pub(crate) fn call_with(
    tool: &str,
    body: &Value,
    transport: &mut FakeTransport,
    settings: &FakeSettings,
) -> Result<ToolResponse, ConnectorError> {
    finish(run(&request(tool, body), transport, settings))
}

pub(crate) fn call(
    tool: &str,
    body: &Value,
    transport: &mut FakeTransport,
) -> Result<ToolResponse, ConnectorError> {
    call_with(tool, body, transport, &FakeSettings::default())
}

/// A transport answering 200 with each of `bodies`.
pub(crate) fn ok(bodies: &[&str]) -> FakeTransport {
    FakeTransport::new(good(bodies))
}

pub(crate) fn good(bodies: &[&str]) -> Vec<Result<Response, HttpError>> {
    bodies.iter().map(|body| Ok(response(200, body))).collect()
}

/// A 201 answer that names the new object in `x-restli-id`.
pub(crate) fn created(id: &str) -> Response {
    Response {
        status: 201,
        headers: vec![("x-restli-id".into(), id.into())],
        body: Vec::new(),
    }
}

/// The structured answer of a call that worked.
pub(crate) fn answer_of(tool: &str, body: &Value, transport: &mut FakeTransport) -> Value {
    let answer = call(tool, body, transport).expect("the call");
    structured_of(&answer)
}

pub(crate) fn structured_of(answer: &ToolResponse) -> Value {
    assert!(!answer.is_error, "{answer:?}");
    serde_json::from_str(answer.structured.as_deref().expect("structured content")).unwrap()
}

/// The text of a tool error.
pub(crate) fn error_of(answer: &ToolResponse) -> String {
    assert!(answer.is_error, "{answer:?}");
    let content: Value = serde_json::from_str(&answer.content).unwrap();
    content[0]["text"].as_str().unwrap().to_owned()
}

/// The text of the tool error `tool` answers `body` with, given `answers`.
pub(crate) fn tool_error_of(tool: &str, body: &Value, answers: &[(u16, &str)]) -> String {
    let mut transport = FakeTransport::answering(answers.iter().copied());
    error_of(&call(tool, body, &mut transport).expect("a tool error"))
}

/// Whether the call failed as invalid input saying `needle`.
pub(crate) fn refused(answer: &Result<ToolResponse, ConnectorError>, needle: &str) -> bool {
    matches!(answer, Err(ConnectorError::InvalidInput(message)) if message.contains(needle))
}

/// Asserts that `tool` refuses `body` before sending anything, saying
/// `needle`.
pub(crate) fn refuses(tool: &str, body: &Value, needle: &str) {
    let mut transport = FakeTransport::default();
    let answer = call(tool, body, &mut transport);
    assert!(refused(&answer, needle), "{tool} {body}: {answer:?}");
    assert_eq!(transport.sent.len(), 0, "{tool} {body} sent nothing");
}

/// The method and URL of the `n`th request, the URL after the base.
pub(crate) fn sent(transport: &FakeTransport, n: usize) -> String {
    let request = &transport.sent[n];
    let url = request
        .url
        .strip_prefix("https://api.linkedin.com/rest/")
        .unwrap_or(&request.url);
    format!("{:?} {url}", request.method)
}

#[test]
fn unknown_tools_are_not_found() {
    let answer = call("nope", &json!({}), &mut FakeTransport::default());
    assert_eq!(answer, Err(ConnectorError::NotFound("no tool nope".into())));
}

#[test]
fn off_wasm_nothing_is_sent() {
    let sent = LinkedinAds::call_tool(request("listAdAccounts", &json!({})));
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
        "https://api.linkedin.com"
    );
    assert!(DEFAULT_BASE_URL.starts_with("https://api.linkedin.com/"));
    assert_eq!(manifest["inputs"][0]["default"], DEFAULT_API_VERSION);
    let schemes = &manifest["auth"]["schemes"];
    assert_eq!(schemes[0]["type"], "oauth2");
    assert_eq!(schemes[1], json!({ "type": "bearer" }));
    let instructions = manifest["instructions"].as_str().unwrap();
    assert!(instructions.contains("skill://linkedin-ads/linkedin-ads/SKILL.md"));
    assert!(instructions.contains("60 days"));
    let skill = LinkedinAds::skills()
        .read("skill://linkedin-ads/SKILL.md")
        .expect("the skill");
    let tools = manifest["tools"].as_array().unwrap();
    assert_eq!(tools.len(), TOOLS.len());
    for tool in tools {
        let name = tool["name"].as_str().unwrap();
        assert!(name.parse::<Tool>().is_ok(), "{name}");
        assert!(TOOLS.contains(&name), "{name}");
        assert!(tool["inputSchema"]["examples"].is_array(), "{name}");
        assert!(tool["outputSchema"]["examples"].is_array(), "{name}");
        assert_eq!(tool["annotations"].as_object().unwrap().len(), 4, "{name}");
        assert!(
            skill.contains(&format!("### {name}")),
            "the skill shows {name}"
        );
    }
}

#[test]
fn every_tool_refuses_unknown_input() {
    for tool in TOOLS {
        refuses(tool, &json!({ "bogus": 1 }), "bogus");
    }
}

#[test]
fn every_request_names_the_version_and_protocol() {
    let settings = FakeSettings::new([
        ("api_version", "202610"),
        ("base_url", "https://api.example.test/rest/"),
    ]);
    let mut transport = ok(&[EMPTY]);
    call_with("findTargeting", &json!({}), &mut transport, &settings).unwrap();
    assert_eq!(
        transport.sent[0].url,
        "https://api.example.test/rest/adTargetingFacets"
    );
    assert_eq!(transport.header(0, "linkedin-version"), Some("202610"));
    assert_eq!(
        transport.header(0, "x-restli-protocol-version"),
        Some("2.0.0")
    );

    let mut transport = ok(&[EMPTY]);
    call("findTargeting", &json!({}), &mut transport).unwrap();
    assert_eq!(transport.header(0, "linkedin-version"), Some("202611"));

    for bad in ["2026-11", "20261", "v202611"] {
        let settings = FakeSettings::new([("api_version", bad)]);
        let answer = call_with(
            "findTargeting",
            &json!({}),
            &mut FakeTransport::default(),
            &settings,
        );
        assert!(refused(&answer, "api_version"), "{bad}: {answer:?}");
    }
}

#[test]
fn ids_take_digits_numbers_or_urns() {
    let id = |value: Value| serde_json::from_value::<Id>(value).unwrap();
    assert_eq!(
        id(json!(701_234_567)).of(Kind::Campaign, "x"),
        Ok(CAMPAIGN.into())
    );
    assert_eq!(
        id(json!(" 701234567 ")).of(Kind::Campaign, "x"),
        Ok(CAMPAIGN.into())
    );
    assert_eq!(
        id(json!("urn:li:sponsoredCampaign:701234567")).of(Kind::Campaign, "x"),
        Ok(CAMPAIGN.into())
    );
    let long = "1".repeat(21);
    for bad in [
        json!(""),
        json!("abc"),
        json!("urn:li:sponsoredCampaignGroup:1"),
        json!(long),
    ] {
        let err = id(bad.clone())
            .of(Kind::Campaign, "campaignId")
            .expect_err("refused");
        assert!(format!("{err:?}").contains("campaignId"), "{bad}: {err:?}");
    }
}

#[test]
fn money_takes_numbers_or_decimal_text() {
    let money = |value: Value| serde_json::from_value::<Money>(value).unwrap();
    assert_eq!(money(json!(50)).amount("x"), Ok("50".into()));
    assert_eq!(money(json!(49.9)).amount("x"), Ok("49.9".into()));
    assert_eq!(money(json!(" 6.50 ")).amount("x"), Ok("6.50".into()));
    for bad in [
        json!(-1),
        json!(""),
        json!("1.2.3"),
        json!("."),
        json!("5 USD"),
    ] {
        let err = money(bad.clone()).amount("bid").expect_err("refused");
        assert!(format!("{err:?}").contains("bid"), "{bad}: {err:?}");
    }
}

#[test]
fn times_take_iso_8601_or_unix_seconds() {
    let time = |value: Value| serde_json::from_value::<Time>(value).unwrap();
    assert_eq!(
        time(json!(1_798_502_400)).millis("x"),
        Ok(1_798_502_400_000)
    );
    assert_eq!(time(json!("2027-01-01")).millis("x"), Ok(1_798_761_600_000));
    for bad in [json!(-5), json!("soon")] {
        let err = time(bad).millis("start").expect_err("refused");
        assert!(format!("{err:?}").contains("start"), "{err:?}");
    }
    let start = time(json!("2027-01-02"));
    let end = time(json!("2027-01-01"));
    let err = schedule(Some(&start), Some(&end)).expect_err("refused");
    assert!(format!("{err:?}").contains("end must be after start"));
    let now = schedule(None, None).unwrap();
    assert!(now["start"].as_i64().unwrap() > 1_700_000_000_000);
}

#[test]
fn iso_dates_come_from_milliseconds() {
    assert_eq!(iso(0), "1970-01-01T00:00:00Z");
    assert_eq!(iso(1_798_761_600_000), "2027-01-01T00:00:00Z");
    assert_eq!(iso(951_782_400_000 + 3_723_000), "2000-02-29T01:02:03Z");
    assert_eq!(iso(-86_400_000), "1969-12-31T00:00:00Z");
}

#[test]
fn locales_take_language_and_country() {
    assert_eq!(locale(None), Ok(("en".into(), "US".into())));
    assert_eq!(locale(Some(" de-de ")), Ok(("de".into(), "DE".into())));
    for bad in ["english", "e_US", "en_U1", "1n_US"] {
        let err = locale(Some(bad)).expect_err("refused");
        assert!(format!("{err:?}").contains("locale"), "{bad}");
    }
}

#[test]
fn escapes_decode() {
    assert_eq!(
        decode("urn%3Ali%3AsponsoredCreative%3A1"),
        "urn:li:sponsoredCreative:1"
    );
    assert_eq!(decode("100%"), "100%");
    assert_eq!(decode("%zz1"), "%zz1");
    assert_eq!(last_part("12"), "12");
    assert_eq!(text_of(&json!(true)), None);
    assert_eq!(money_out(&json!({})), None);
}

#[test]
fn refusals_quote_linkedin() {
    let answer = tool_error_of(
        "findTargeting",
        &json!({}),
        &[(
            401,
            r#"{"status":401,"serviceErrorCode":65600,"code":"INVALID_ACCESS_TOKEN","message":"Invalid access token"}"#,
        )],
    );
    assert_eq!(answer, "LinkedIn answered 401: Invalid access token");
}

#[test]
fn a_failed_request_or_an_unreadable_answer_is_an_error_of_the_call() {
    let mut transport = FakeTransport::new([Err(HttpError::Transport("offline".into()))]);
    let answer = call("findTargeting", &json!({}), &mut transport);
    assert!(
        matches!(&answer, Err(ConnectorError::Upstream(m)) if m.contains("offline")),
        "{answer:?}"
    );
    let answer = call("findTargeting", &json!({}), &mut ok(&["<html>"]));
    assert!(
        matches!(&answer, Err(ConnectorError::Upstream(m)) if m.contains("could not be read")),
        "{answer:?}"
    );
}

#[test]
fn a_create_without_an_id_is_an_error_of_the_call() {
    for headers in [vec![], vec![("x-restli-id".to_owned(), String::new())]] {
        let mut transport = FakeTransport::new([Ok(Response {
            status: 201,
            headers,
            body: Vec::new(),
        })]);
        let answer = call(
            "createCreative",
            &json!({ "accountId": ACCOUNT, "campaignId": CAMPAIGN, "postUrn": "urn:li:share:1" }),
            &mut transport,
        );
        assert!(
            matches!(&answer, Err(ConnectorError::Upstream(m)) if m.contains("x-restli-id")),
            "{answer:?}"
        );
    }
}

/// A working call of each tool, with the answers of its requests in order.
fn scenarios() -> Vec<(&'static str, Value, Vec<&'static str>)> {
    let targeting = json!({ "include": [{ "locations": ["urn:li:geo:103035651"] }] });
    vec![
        ("listAdAccounts", json!({}), vec![ONE_ROLE, EMPTY]),
        ("listCampaigns", json!({}), vec![ONE_ROLE, EMPTY, EMPTY]),
        ("listCreatives", json!({}), vec![ONE_ROLE, EMPTY]),
        (
            "updateCampaign",
            json!({ "campaignId": CAMPAIGN, "bid": 5, "end": "2027-03-01" }),
            vec![
                ONE_ROLE,
                ACCOUNT_INFO,
                r#"{"runSchedule":{"start":1798761600000}}"#,
                "",
            ],
        ),
        (
            "getAdAnalytics",
            json!({ "start": "2027-01-01", "pivots": ["CAMPAIGN"] }),
            vec![
                ONE_ROLE,
                ACCOUNT_INFO,
                r#"{"elements":[{"pivotValues":["urn:li:sponsoredCampaign:701234567"]}]}"#,
                EMPTY,
            ],
        ),
        (
            "findTargeting",
            json!({ "facet": "seniorities" }),
            vec![EMPTY],
        ),
        (
            "estimateAudience",
            json!({ "targeting": targeting, "campaignType": "TEXT_AD" }),
            vec![EMPTY, ONE_ROLE, ACCOUNT_INFO, EMPTY],
        ),
        (
            "createCampaignGroup",
            json!({ "name": "G", "end": "2099-01-01", "totalBudget": 10 }),
            vec![ONE_ROLE, ACCOUNT_INFO],
        ),
        (
            "createCampaign",
            json!({ "campaignGroupId": GROUP, "name": "C", "dailyBudget": 5, "targeting": targeting }),
            vec![ONE_ROLE, ACCOUNT_INFO],
        ),
        (
            "createCreative",
            json!({ "campaignId": CAMPAIGN, "postUrn": "urn:li:share:1" }),
            vec![ONE_ROLE],
        ),
    ]
}

/// Every request each tool makes, failing in turn: each failure stops the
/// tool with what went wrong. Creates end with a POST answered 201, which
/// the scenario leaves out and this test adds.
#[test]
fn every_request_can_fail() {
    for (tool, input, answers) in scenarios() {
        let creates = tool.starts_with("create");
        let mut working = good(&answers);
        if creates {
            working.push(Ok(created("urn:li:sponsoredCampaign:1")));
        }
        let answer = call(tool, &input, &mut FakeTransport::new(working));
        assert!(
            answer.as_ref().is_ok_and(|answer| !answer.is_error),
            "{tool}: {answer:?}"
        );
        let steps = answers.len() + usize::from(creates);
        for at in 0..steps {
            let mut refused = good(&answers[..at.min(answers.len())]);
            refused.push(Ok(response(500, r#"{"message":"down","status":500}"#)));
            let answer = call(tool, &input, &mut FakeTransport::new(refused)).unwrap();
            assert_eq!(
                error_of(&answer),
                "LinkedIn answered 500: down",
                "{tool} with request {at} refused"
            );

            let mut failed = good(&answers[..at.min(answers.len())]);
            failed.push(Err(HttpError::Transport("offline".into())));
            let answer = call(tool, &input, &mut FakeTransport::new(failed));
            assert!(
                matches!(&answer, Err(ConnectorError::Upstream(m)) if m.contains("offline")),
                "{tool} with request {at} failed: {answer:?}"
            );
        }
    }
}
