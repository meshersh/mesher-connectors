// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use mesher_connectors_kit::fake::{FakeSettings, FakeTransport, response};
use mesher_sdk::http::{HttpError, Method, Response};
use serde_json::{Value, json};

use super::*;

mod admin;
#[expect(clippy::unreadable_literal, reason = "figures as Matomo writes them")]
mod goals;
mod period;
mod reports;
#[expect(
    clippy::unreadable_literal,
    reason = "ids and Unix times as Matomo writes them"
)]
mod visitors;

/// Every tool, by name.
const TOOLS: [&str; 10] = [
    "listSites",
    "getOverview",
    "getReport",
    "listReports",
    "getVisitorLog",
    "getGoals",
    "manageGoals",
    "manageSegments",
    "manageSites",
    "manageAnnotations",
];

/// A transport answering 200 with each body in turn.
pub(crate) fn answering(bodies: &[String]) -> FakeTransport {
    FakeTransport::answering(bodies.iter().map(|body| (200, body.as_str())))
}

/// The settings of the `acme` Matomo Cloud account.
pub(crate) fn acme() -> FakeSettings {
    FakeSettings::new([("instance", "acme")])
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
    call_with(tool, body, transport, &acme())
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

/// The API method of the `n`th request.
pub(crate) fn method(transport: &FakeTransport, n: usize) -> String {
    let url = &transport.sent[n].url;
    let (_, after) = url.split_once("method=").expect("a method");
    after.split('&').next().unwrap().to_owned()
}

/// `query` (`a=b&c=d`) as decoded pairs.
fn pairs(query: &str) -> Vec<(String, String)> {
    if query.is_empty() {
        return Vec::new();
    }
    query
        .split('&')
        .map(|pair| {
            let (key, value) = pair.split_once('=').unwrap();
            (decode(key), decode(value))
        })
        .collect()
}

/// The form fields of the `n`th request, decoded.
pub(crate) fn form_of(transport: &FakeTransport, n: usize) -> Vec<(String, String)> {
    pairs(&String::from_utf8(transport.sent[n].body.clone()).unwrap())
}

/// The value of form field `key` in the `n`th request.
pub(crate) fn field(transport: &FakeTransport, n: usize, key: &str) -> Option<String> {
    form_of(transport, n)
        .into_iter()
        .find(|(name, _)| name == key)
        .map(|(_, value)| value)
}

/// Every value of form field `key` in the `n`th request.
pub(crate) fn fields(transport: &FakeTransport, n: usize, key: &str) -> Vec<String> {
    form_of(transport, n)
        .into_iter()
        .filter(|(name, _)| name == key)
        .map(|(_, value)| value)
        .collect()
}

/// The calls of the bulk request sent `n`th: each one's fields.
pub(crate) fn bulk_of(transport: &FakeTransport, n: usize) -> Vec<Vec<(String, String)>> {
    assert_eq!(method(transport, n), "API.getBulkRequest");
    form_of(transport, n)
        .into_iter()
        .map(|(_, url)| pairs(&url))
        .collect()
}

/// The value of `key` in one bulk call's fields.
pub(crate) fn get<'a>(fields: &'a [(String, String)], key: &str) -> Option<&'a str> {
    fields
        .iter()
        .find(|(name, _)| name == key)
        .map(|(_, value)| value.as_str())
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
pub(crate) fn fails_at_every_step(tool: &str, body: &Value, bodies: &[String]) {
    for step in 0..bodies.len() {
        let before = || -> Vec<Result<Response, HttpError>> {
            bodies[..step]
                .iter()
                .map(|body| Ok(response(200, body)))
                .collect()
        };
        let mut answers = before();
        answers.push(Ok(response(
            500,
            r#"{"result":"error","message":"internal"}"#,
        )));
        let mut transport = FakeTransport::new(answers);
        assert_eq!(
            error_of(call(tool, body, &mut transport)),
            "Matomo answered 500: internal",
            "{tool} failing at step {step}"
        );
        assert_eq!(
            transport.sent.len(),
            step + 1,
            "{tool} stops at step {step}"
        );
        let mut answers = before();
        answers.push(Err(HttpError::Transport("connection reset".into())));
        let mut transport = FakeTransport::new(answers);
        assert!(
            call(tool, body, &mut transport).is_err(),
            "{tool} lost at {step}"
        );
    }
}

/// A site as `SitesManager.getSiteFromId` answers it.
pub(crate) fn site_body(shop: bool) -> Value {
    json!({
        "idsite": 1, "name": "Example Shop", "main_url": "https://shop.example.com",
        "ts_created": "2021-06-27 09:42:22", "ecommerce": u8::from(shop), "sitesearch": 1,
        "sitesearch_keyword_parameters": "q,query", "sitesearch_category_parameters": "",
        "timezone": "Europe/Paris", "currency": "EUR", "exclude_unknown_urls": 0,
        "excluded_ips": "203.0.113.0/24", "excluded_parameters": "sessionid",
        "excluded_user_agents": "", "excluded_referrers": "", "group": "", "type": "website",
        "keep_url_fragment": 0
    })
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
fn every_request_posts_a_form_with_the_user_agent_and_no_token() {
    let mut transport = answering(&[json!([]).to_string()]);
    ok("listSites", &json!({}), &mut transport);
    let sent = &transport.sent[0];
    assert_eq!(
        sent.url,
        "https://acme.matomo.cloud/index.php?module=API&method=SitesManager.getSitesWithAtLeastViewAccess&format=JSON"
    );
    assert_eq!(sent.method, Method::Post);
    assert_eq!(transport.header(0, "user-agent"), Some(USER_AGENT));
    assert!(USER_AGENT.starts_with("mesher-matomo/"));
    assert_eq!(transport.header(0, "accept"), Some("application/json"));
    assert_eq!(
        transport.header(0, "content-type"),
        Some("application/x-www-form-urlencoded")
    );
    assert!(
        transport.header(0, "authorization").is_none(),
        "the host adds the token"
    );
    assert_eq!(sent.body.len(), 0);
}

#[test]
fn the_instance_is_a_cloud_account_a_host_or_a_url() {
    for (instance, base) in [
        ("acme", "https://acme.matomo.cloud"),
        ("ACME", "https://acme.matomo.cloud"),
        ("acme.matomo.cloud", "https://acme.matomo.cloud"),
        ("https://acme.matomo.cloud/", "https://acme.matomo.cloud"),
        ("analytics.example.com", "https://analytics.example.com"),
        (
            "https://Analytics.Example.com/Matomo/index.php?module=CoreHome#x",
            "https://analytics.example.com/Matomo",
        ),
        (
            "HTTPS://example.org:8443/stats/",
            "https://example.org:8443/stats",
        ),
        ("localhost:8443", "https://localhost:8443"),
    ] {
        let api = Api::new(&FakeSettings::new([("instance", instance)])).unwrap();
        assert_eq!(api.base, base, "{instance}");
    }
    let api = Api::new(&FakeSettings::new([(
        "base_url",
        "https://stats.example.net/",
    )]))
    .unwrap();
    assert_eq!(api.base, "https://stats.example.net");
    let api = Api::new(&FakeSettings::new([
        ("base_url", "https://{instance}.innocraft.cloud"),
        ("instance", "acme"),
    ]))
    .unwrap();
    assert_eq!(api.base, "https://acme.innocraft.cloud");
}

#[test]
fn an_instance_that_is_missing_plain_http_or_not_an_address_is_refused() {
    for (settings, part) in [
        (FakeSettings::default(), "instance input is not set"),
        (
            FakeSettings::new([("instance", "  ")]),
            "instance input is not set",
        ),
        (
            FakeSettings::new([("instance", "http://example.com")]),
            "plain http",
        ),
        (
            FakeSettings::new([("instance", "https://exa mple.com")]),
            "not a Matomo address",
        ),
        (
            FakeSettings::new([("instance", "https:///matomo")]),
            "not a Matomo address",
        ),
        (
            FakeSettings::new([("instance", "example.com/mat omo")]),
            "not a Matomo address",
        ),
    ] {
        let mut transport = FakeTransport::default();
        let message = invalid_of(call_with(
            "listSites",
            &json!({}),
            &mut transport,
            &settings,
        ));
        assert!(message.contains(part), "{message}");
        assert_eq!(transport.sent.len(), 0);
    }
}

#[test]
fn refusals_quote_matomo_whatever_the_status() {
    for (status, body, text) in [
        (
            401,
            r#"{"result":"error","message":"Unable to authenticate with the provided token. It is either invalid or expired."}"#,
            "Matomo answered 401: Unable to authenticate with the provided token. It is either invalid or expired.",
        ),
        (
            200,
            r#"{"result":"error","message":"The period 'dayz' is not supported."}"#,
            "Matomo answered 200: The period 'dayz' is not supported.",
        ),
        (502, "Bad Gateway", "Matomo answered 502: Bad Gateway"),
    ] {
        let mut transport = FakeTransport::answering([(status, body)]);
        assert_eq!(
            error_of(call("listSites", &json!({}), &mut transport)),
            text
        );
    }
}

#[test]
fn an_answer_that_is_not_json_points_at_the_instance_input() {
    let mut transport = FakeTransport::answering([(200, "<!DOCTYPE html><html>Welcome</html>")]);
    let message = upstream_of(call("listSites", &json!({}), &mut transport));
    assert!(
        message.starts_with("Matomo sent an answer that is not JSON (<!DOCTYPE"),
        "{message}"
    );
    assert!(message.contains("instance input"), "{message}");
    let mut transport = FakeTransport::new([Err(HttpError::Transport("reset".into()))]);
    assert!(matches!(
        call("listSites", &json!({}), &mut transport),
        Err(ConnectorError::Upstream(_))
    ));
}

#[test]
fn a_bulk_answer_must_hold_one_item_per_call_none_refused() {
    let body = json!({ "siteId": 1 });
    for (answer, part) in [
        (json!({}), "a bulk answer that is not a list"),
        (json!([{}]), "1 answers to 2 calls"),
    ] {
        let mut transport = answering(&[answer.to_string()]);
        let message = upstream_of(call("getGoals", &body, &mut transport));
        assert!(message.contains(part), "{message}");
    }
    let refused = json!([
        site_body(false),
        { "result": "error", "message": "You can't access this resource as it requires 'view' access for the website id = 1." }
    ]);
    let mut transport = answering(&[refused.to_string()]);
    assert_eq!(
        error_of(call("getGoals", &body, &mut transport)),
        "Matomo answered 200: You can't access this resource as it requires 'view' access for \
         the website id = 1. (Goals.getGoals)"
    );
}

#[test]
fn bulk_calls_are_encoded_urls_in_order() {
    let mut transport = answering(&[
        json!([site_body(false), []]).to_string(),
        json!([{}]).to_string(),
    ]);
    ok(
        "getGoals",
        &json!({ "siteId": "1", "segment": "pageUrl=@a&b;countryCode==fr" }),
        &mut transport,
    );
    let first = form_of(&transport, 0);
    assert_eq!(first[0].0, "urls[0]");
    assert_eq!(first[0].1, "method=SitesManager.getSiteFromId&idSite=1");
    let calls = bulk_of(&transport, 1);
    assert_eq!(get(&calls[0], "method"), Some("Goals.get"));
    assert_eq!(
        get(&calls[0], "segment"),
        Some("pageUrl=@a&b;countryCode==fr")
    );
    let raw = String::from_utf8(transport.sent[1].body.clone()).unwrap();
    assert!(raw.contains("segment%3DpageUrl%253D%2540a%2526b"), "{raw}");
}

#[test]
fn the_site_is_given_the_default_or_the_only_one() {
    let sites = |n: usize| {
        let list: Vec<Value> = (1..=n)
            .map(|id| json!({ "idsite": id.to_string(), "name": format!("Site {id}") }))
            .collect();
        Value::Array(list).to_string()
    };
    let goals = || json!([site_body(false), []]).to_string();
    let figures = || json!([{}]).to_string();
    let mut transport = answering(&[sites(1), goals(), figures()]);
    assert_eq!(ok("getGoals", &json!({}), &mut transport)["siteId"], 1);
    assert_eq!(
        method(&transport, 0),
        "SitesManager.getSitesWithAtLeastViewAccess"
    );
    assert_eq!(field(&transport, 0, "limit").as_deref(), Some("21"));
    let settings = FakeSettings::new([("instance", "acme"), ("site", " 7 ")]);
    let mut transport = answering(&[goals(), figures()]);
    let answer = call_with("getGoals", &json!({}), &mut transport, &settings).unwrap();
    assert_eq!(structured_of(&answer)["siteId"], 7);
    let settings = FakeSettings::new([("instance", "acme"), ("site", "shop")]);
    let mut transport = FakeTransport::default();
    let message = invalid_of(call_with("getGoals", &json!({}), &mut transport, &settings));
    assert!(
        message.starts_with("the site input must be a positive number"),
        "{message}"
    );
    let mut transport = answering(&[sites(0)]);
    assert!(error_of(call("getGoals", &json!({}), &mut transport)).contains("can see no site"));
    let mut transport = answering(&[sites(2)]);
    assert_eq!(
        error_of(call("getGoals", &json!({}), &mut transport)),
        "name the site with siteId: 1 (Site 1), 2 (Site 2) (listSites lists them)"
    );
    let mut transport = answering(&[sites(21)]);
    let message = error_of(call("getGoals", &json!({}), &mut transport));
    assert!(message.contains("20 (Site 20), … (listSites"), "{message}");
    let mut transport = answering(&[json!([{ "name": "x" }]).to_string()]);
    assert!(upstream_of(call("getGoals", &json!({}), &mut transport)).contains("without an id"));
}

#[test]
fn ids_are_positive_numbers() {
    for id in [json!(0), json!("x"), json!("-3"), json!("")] {
        refused(
            "getGoals",
            &json!({ "siteId": id }),
            "siteId must be a positive number",
        );
    }
    assert_eq!(Id::Text(" 12 ".into()).parse("x").unwrap(), 12);
}

#[test]
fn values_read_numbers_and_flags_as_numbers_or_strings() {
    use crate::value::{comma_list, flag, float, int, list, text};
    assert_eq!(text(&json!(true)), "true");
    assert_eq!(text(&json!(null)), "");
    assert_eq!(int(&json!(" 4 ")), Some(4));
    assert_eq!(int(&json!([])), None);
    assert_eq!(float(&json!("66%")), Some(0.66));
    assert_eq!(float(&json!("2.5")), Some(2.5));
    assert_eq!(float(&json!(null)), None);
    assert!(flag(&json!(true)) && flag(&json!("1")) && !flag(&json!(0)) && !flag(&json!(null)));
    assert_eq!(list(&json!({ "1": [1] })), vec![json!([1])]);
    assert_eq!(list(&json!(3)), Vec::<Value>::new());
    assert_eq!(comma_list(&json!(["a", "", 2])), vec!["a", "2"]);
    assert_eq!(comma_list(&json!(" a, ,b ")), vec!["a", "b"]);
}

#[test]
fn off_wasm_nothing_is_sent() {
    let sent = Matomo::call_tool(request("listSites", &json!({})));
    assert!(
        matches!(
            &sent,
            Err(ConnectorError::InvalidInput(_) | ConnectorError::Upstream(_))
        ),
        "{sent:?}"
    );
}

#[test]
fn ships_its_skill_and_a_complete_manifest() {
    let manifest: Value = serde_json::from_str(MANIFEST).unwrap();
    assert_eq!(manifest["version"], env!("CARGO_PKG_VERSION"));
    let allow = manifest["permissions"]["http"]["allow"].as_array().unwrap();
    assert_eq!(allow[0], "https://*.matomo.cloud");
    assert!(allow.contains(&json!("https://*.com")));
    assert_eq!(manifest["inputs"][0]["name"], "instance");
    assert_eq!(manifest["inputs"][0]["required"], true);
    assert_eq!(manifest["inputs"][1]["name"], "site");
    assert_eq!(manifest["inputs"][2]["name"], "base_url");
    assert_eq!(manifest["inputs"][2]["default"], json!(DEFAULT_BASE_URL));
    assert_eq!(manifest["auth"]["schemes"], json!([{ "type": "bearer" }]));
    let instructions = manifest["instructions"].as_str().unwrap();
    assert!(instructions.contains("skill://matomo/matomo/SKILL.md"));
    let skill: Value = serde_json::from_str(
        &Matomo::skills()
            .read("skill://matomo/SKILL.md")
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

#[test]
fn every_tool_stops_at_every_failing_step_finding_the_site_too() {
    let one_site = json!([{ "idsite": 1, "name": "Example Shop" }]).to_string();
    let shop = json!([site_body(true), []]).to_string();
    let site_back = json!([site_body(false), []]).to_string();
    let named = json!({ "name": "x" }).to_string();
    let some = |body: Value| body.to_string();
    let mut overview = vec![site_body(true)];
    overview.extend(std::iter::repeat_n(json!({}), 8));
    let scenarios: Vec<(&str, Value, Vec<String>)> = vec![
        (
            "getOverview",
            json!({ "period": "range", "date": "2026-11-01,2026-11-30" }),
            vec![one_site.clone(), some(Value::Array(overview))],
        ),
        (
            "getReport",
            json!({ "report": "pages" }),
            vec![one_site.clone(), some(json!({ "reportData": [] }))],
        ),
        (
            "listReports",
            json!({}),
            vec![one_site.clone(), "[]".into()],
        ),
        (
            "getVisitorLog",
            json!({}),
            vec![one_site.clone(), some(json!([[], []]))],
        ),
        (
            "getVisitorLog",
            json!({ "visitorId": "0e57d0683cda3c6a" }),
            vec![one_site.clone(), "{}".into()],
        ),
        (
            "getGoals",
            json!({}),
            vec![one_site.clone(), shop, some(json!([{}, {}, {}]))],
        ),
        (
            "manageGoals",
            json!({ "action": "create", "name": "G", "matchAttribute": "title", "pattern": "T" }),
            vec![one_site.clone(), some(json!({ "value": 11 }))],
        ),
        (
            "manageGoals",
            json!({ "action": "delete", "goalId": 4 }),
            vec![one_site.clone(), named.clone(), "{}".into()],
        ),
        (
            "manageSites",
            json!({ "action": "get" }),
            vec![one_site.clone(), site_back.clone()],
        ),
        (
            "manageSites",
            json!({ "action": "trackingCode" }),
            vec![one_site.clone(), some(json!({ "value": "x" }))],
        ),
        (
            "manageSites",
            json!({ "action": "create", "name": "X", "urls": ["https://x.example"] }),
            vec![
                some(json!({ "value": 4 })),
                some(json!([site_body(false), [], { "value": "x" }])),
            ],
        ),
        (
            "manageSegments",
            json!({ "action": "list" }),
            vec!["[]".into()],
        ),
        (
            "manageSegments",
            json!({ "action": "delete", "segmentId": 7 }),
            vec![named.clone(), "{}".into()],
        ),
        (
            "manageAnnotations",
            json!({ "action": "list" }),
            vec![one_site.clone(), "[]".into()],
        ),
        (
            "manageAnnotations",
            json!({ "action": "update", "annotationId": 3, "note": "Fixed" }),
            vec![one_site, "{}".into()],
        ),
    ];
    for (tool, body, bodies) in scenarios {
        let mut transport = answering(&bodies);
        call(tool, &body, &mut transport).expect("the scenario works");
        assert_eq!(transport.sent.len(), bodies.len(), "{tool} {body}");
        fails_at_every_step(tool, &body, &bodies);
    }
}
