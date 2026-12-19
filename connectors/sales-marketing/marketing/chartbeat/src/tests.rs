// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use mesher_connectors_kit::fake::{FakeSettings, FakeTransport, response};
use mesher_sdk::http::{HttpError, Method, Response};
use serde_json::{Value, json};

use super::*;

mod insights;
#[expect(
    clippy::unreadable_literal,
    reason = "figures as Chartbeat writes them"
)]
mod live;
#[expect(
    clippy::unreadable_literal,
    reason = "figures as Chartbeat writes them"
)]
mod queries;

/// Every tool, by name.
const TOOLS: [&str; 9] = [
    "getLiveOverview",
    "getLiveTopPages",
    "runHistoricalQuery",
    "listRecurringReports",
    "getRecurringReport",
    "createRecurringReport",
    "cancelRecurringReport",
    "getHeadlineTests",
    "getTopConvertingArticles",
];

/// The site the tests work on.
pub(crate) const HOST: &str = "example.com";

/// 2026-12-19T08:00:00Z.
pub(crate) const NOW: i64 = 1_797_667_200;

/// A pause that only records how long it was asked to wait.
#[derive(Debug, Default)]
pub(crate) struct Paused(pub Vec<u64>);

impl Pause for Paused {
    fn pause(&mut self, seconds: u64) {
        self.0.push(seconds);
    }
}

/// Settings naming [`HOST`] as the default site.
pub(crate) fn settings() -> FakeSettings {
    FakeSettings::new([("host", HOST)])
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
    call_with(tool, body, transport, &settings(), &mut Paused::default())
}

pub(crate) fn call_with(
    tool: &str,
    body: &Value,
    transport: &mut FakeTransport,
    settings: &FakeSettings,
    pause: &mut Paused,
) -> Result<ToolResponse, ConnectorError> {
    finish(run(&request(tool, body), transport, settings, pause, NOW))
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

/// The message of a [`Failure`] that refuses input.
fn invalid_failure<T: std::fmt::Debug>(result: Result<T, Failure>) -> String {
    match result {
        Err(Failure::Connector(ConnectorError::InvalidInput(message))) => message,
        other => panic!("not refused as invalid: {other:?}"),
    }
}

/// `tool` refuses `body` before anything is sent, saying `part`.
pub(crate) fn refused(tool: &str, body: &Value, part: &str) {
    let mut transport = FakeTransport::default();
    let message = invalid_of(call(tool, body, &mut transport));
    assert!(message.contains(part), "{tool} {body}: {message}");
    assert_eq!(transport.sent.len(), 0, "{tool} sent nothing");
}

/// The URL of the `n`th request before its query.
pub(crate) fn path_of(transport: &FakeTransport, n: usize) -> String {
    let url = &transport.sent[n].url;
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

/// The query of the `n`th request as `key=value` pairs, for comparing.
pub(crate) fn pairs_of(transport: &FakeTransport, n: usize) -> Vec<String> {
    query_of(transport, n)
        .into_iter()
        .map(|(key, value)| format!("{key}={value}"))
        .collect()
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
pub(crate) fn fails_at_every_step(tool: &str, body: &Value, bodies: &[Value]) {
    for step in 0..bodies.len() {
        let before = || -> Vec<Result<Response, HttpError>> {
            bodies[..step]
                .iter()
                .map(|body| Ok(response(200, &body.to_string())))
                .collect()
        };
        let mut answers = before();
        answers.push(Ok(response(
            500,
            r#"{"error": {"code": 500, "message": "internal"}}"#,
        )));
        let mut transport = FakeTransport::new(answers);
        assert_eq!(
            error_of(call(tool, body, &mut transport)),
            "Chartbeat answered 500: internal",
            "{tool} failing at step {step}"
        );
        assert_eq!(transport.sent.len(), step + 1, "{tool} stops at {step}");
        let mut answers = before();
        answers.push(Err(HttpError::Transport("connection reset".into())));
        let mut transport = FakeTransport::new(answers);
        assert!(
            call(tool, body, &mut transport).is_err(),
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
            let mut transport = FakeTransport::answering([(
                401,
                r#"{"error":"This key or session does not have access to this domain."}"#,
            )]);
            let answer = call(name, example, &mut transport);
            assert_eq!(
                error_of(answer),
                "Chartbeat answered 401: This key or session does not have access to this \
                 domain.",
                "{name} {example}"
            );
        }
    }
}

#[test]
fn every_request_carries_the_site_and_user_agent_but_no_key() {
    let mut transport = answering(&[json!({ "pages": [] })]);
    ok("getLiveTopPages", &json!({}), &mut transport);
    let sent = &transport.sent[0];
    assert_eq!(
        sent.url,
        "https://api.chartbeat.com/live/toppages/v3/?host=example.com&limit=10&all_platforms=1&\
         loyalty=1&types=1"
    );
    assert_eq!(sent.method, Method::Get);
    assert_eq!(transport.header(0, "user-agent"), Some(USER_AGENT));
    assert!(USER_AGENT.starts_with("mesher-chartbeat/"));
    assert_eq!(transport.header(0, "accept"), Some("application/json"));
    assert!(
        transport.header(0, "x-cb-ak").is_none(),
        "the host adds the key"
    );
    assert!(!sent.url.contains("apikey"));
    assert_eq!(sent.body.len(), 0);
}

#[test]
fn changed_base_urls_are_used_without_their_slash() {
    let settings = FakeSettings::new([
        ("host", HOST),
        ("base_url", "https://cb.example.net/"),
        ("dashapi_base_url", "https://dash.example.net/"),
    ]);
    let mut transport = answering(&[json!({ "pages": [] }), json!({ "queries": [] })]);
    let mut pause = Paused::default();
    for tool in ["getLiveTopPages", "listRecurringReports"] {
        call_with(tool, &json!({}), &mut transport, &settings, &mut pause).unwrap();
    }
    assert_eq!(
        path_of(&transport, 0),
        "https://cb.example.net/live/toppages/v3/"
    );
    assert_eq!(
        path_of(&transport, 1),
        "https://dash.example.net/query/v2/recurring/list/"
    );
}

#[test]
fn the_site_is_the_one_named_else_the_input() {
    let mut transport = answering(&[json!({ "pages": [] })]);
    let answer = ok(
        "getLiveTopPages",
        &json!({ "host": " https://News.Example.org/world?x=1 " }),
        &mut transport,
    );
    assert_eq!(answer["host"], "news.example.org");
    assert_eq!(query_of(&transport, 0)[0].1, "news.example.org");

    for host in ["video@example.com", "example.co.uk", "my_site-2.com"] {
        assert_eq!(site(Some(host)).ok(), Some(host.to_owned()));
    }
    for host in ["exa mple.com", "https://", "/news", "ex%41.com"] {
        let message = invalid_failure(site(Some(host)));
        assert!(message.contains("is not a Chartbeat site ID"), "{message}");
    }

    let mut transport = FakeTransport::default();
    let message = invalid_of(call_with(
        "getLiveTopPages",
        &json!({}),
        &mut transport,
        &FakeSettings::default(),
        &mut Paused::default(),
    ));
    assert!(message.contains("name the site with host"), "{message}");
    refused("getLiveTopPages", &json!({ "host": "  " }), "name the site");
}

#[test]
fn every_tool_refuses_a_host_that_cannot_be_one() {
    for (tool, body) in [
        ("getLiveOverview", json!({})),
        ("getLiveTopPages", json!({})),
        ("runHistoricalQuery", json!({ "metrics": ["page_views"] })),
        ("listRecurringReports", json!({})),
        ("getRecurringReport", json!({ "queryId": "a-1" })),
        (
            "createRecurringReport",
            json!({ "dateRange": "day", "metrics": ["page_views"] }),
        ),
        ("cancelRecurringReport", json!({ "queryId": "a-1" })),
        ("getHeadlineTests", json!({})),
        (
            "getTopConvertingArticles",
            json!({ "eventType": "paywall_complete" }),
        ),
    ] {
        let mut body = body;
        body["host"] = json!("not a host");
        refused(tool, &body, "is not a Chartbeat site ID");
    }
}

#[test]
fn answers_that_are_empty_or_not_json() {
    let mut transport = FakeTransport::answering([(200, " ")]);
    let answer = ok("getLiveTopPages", &json!({}), &mut transport);
    assert_eq!(answer["pages"], json!([]));

    let mut transport = FakeTransport::answering([(200, "<html>oops</html>")]);
    let message = upstream_of(call("getLiveTopPages", &json!({}), &mut transport));
    assert_eq!(
        message,
        "Chartbeat sent an answer that is not JSON (<html>oops</html>)"
    );
}

#[test]
fn a_refusal_quotes_chartbeat_in_either_shape() {
    for (status, body, said) in [
        (
            401,
            r#"{"error":"This key or session does not have access to this domain."}"#,
            "Chartbeat answered 401: This key or session does not have access to this domain.",
        ),
        (
            403,
            r#"{"error": {"code": 403, "message": "No Access"}}"#,
            "Chartbeat answered 403: No Access",
        ),
        (
            503,
            r#"{ "error": "503 Service Unavailable" }"#,
            "Chartbeat answered 503: 503 Service Unavailable",
        ),
    ] {
        let mut transport = FakeTransport::answering([(status, body)]);
        assert_eq!(
            error_of(call("getLiveTopPages", &json!({}), &mut transport)),
            said
        );
    }
}

#[test]
fn helpers_read_rows_histograms_counts_and_times() {
    assert_eq!(rows(json!([{ "a": 1 }])), vec![json!({ "a": 1 })]);
    assert_eq!(
        rows(json!({ "data": [{ "a": 1 }] })),
        vec![json!({ "a": 1 })]
    );
    assert_eq!(rows(json!({ "data": { "a": 1 } })), vec![json!({ "a": 1 })]);
    assert_eq!(rows(json!({ "data": null })), Vec::<Value>::new());
    assert_eq!(rows(json!({ "status": "ok" })), Vec::<Value>::new());
    assert_eq!(rows(Value::Null), Vec::<Value>::new());

    let histogram = json!({ "breaks": [1, 2], "hist": [3, 4], "median": 1, "avg": 1.5 });
    assert_eq!(
        compact(json!({ "a": [histogram], "b": 2 })),
        json!({ "a": [{ "median": 1, "avg": 1.5 }], "b": 2 })
    );
    assert_eq!(compact(json!({ "hist": [1] })), json!({ "hist": [1] }));

    assert_eq!(
        counts(&json!({ "b": 2, "a": 5, "c": "x" }), "name"),
        vec![
            json!({ "name": "a", "concurrents": 5 }),
            json!({ "name": "b", "concurrents": 2 }),
            json!({ "name": "c", "concurrents": "x" }),
        ]
    );
    assert_eq!(counts(&Value::Null, "name"), Vec::<Value>::new());

    assert_eq!(iso(1_591_959_600), "2020-06-12T11:00:00Z");
    assert_eq!(iso(-1), "1969-12-31T23:59:59Z");
}

#[test]
fn days_zones_ids_and_bounds_are_checked() {
    let today = NOW.div_euclid(DAY);
    assert_eq!(period(None, None, today).ok(), Some((today - 7, today)));
    assert_eq!(format_day(today), "2026-12-19");
    let message = invalid_failure(period(Some("today"), Some("yesterday"), today));
    assert_eq!(message, "end 2026-12-18 comes before start 2026-12-19");
    assert!(period(Some("soon"), None, today).is_err());
    assert!(period(None, Some("2026-13-01"), today).is_err());

    assert_eq!(timezone(None).ok(), Some("UTC".to_owned()));
    assert_eq!(
        timezone(Some(" America/Argentina/Buenos_Aires ")).ok(),
        Some("America/Argentina/Buenos_Aires".to_owned())
    );
    assert_eq!(
        timezone(Some("Etc/GMT+5")).ok(),
        Some("Etc/GMT+5".to_owned())
    );
    for zone in ["", "New York", &"A".repeat(65)] {
        assert!(timezone(Some(zone)).is_err(), "{zone}");
    }

    assert_eq!(id("queryId", " a-1 ").ok(), Some("a-1".to_owned()));
    assert!(id("queryId", "").is_err());
    assert!(id("queryId", "a/../b").is_err());

    assert_eq!(bounded("limit", None, 10, 1, 20).ok(), Some(10));
    assert!(bounded("limit", Some(21), 10, 1, 20).is_err());
    assert_eq!(optional("path", None).ok(), Some(None));
    assert!(optional("path", Some(" ")).is_err());
    assert_eq!(
        joined("sections", &["a".into(), " b ".into()]).ok(),
        Some("a,b".into())
    );
    assert!(joined("sections", &["a".into(), String::new()]).is_err());
}

#[test]
fn off_wasm_nothing_is_sent() {
    let sent = Chartbeat::call_tool(request("getLiveTopPages", &json!({ "host": HOST })));
    assert!(sent.is_err(), "{sent:?}");
    assert!(now() > NOW);
    HostPause.pause(0);
}

#[test]
fn ships_its_skill_and_a_complete_manifest() {
    let manifest: Value = serde_json::from_str(MANIFEST).unwrap();
    assert_eq!(manifest["version"], env!("CARGO_PKG_VERSION"));
    assert_eq!(
        manifest["permissions"]["http"]["allow"],
        json!([DEFAULT_BASE_URL, DEFAULT_DASHAPI_BASE_URL])
    );
    assert_eq!(manifest["inputs"][0]["name"], "host");
    assert_eq!(manifest["inputs"][1]["default"], json!(DEFAULT_BASE_URL));
    assert_eq!(
        manifest["inputs"][2]["default"],
        json!(DEFAULT_DASHAPI_BASE_URL)
    );
    assert_eq!(
        manifest["auth"]["schemes"],
        json!([{ "type": "header", "name": "X-CB-AK" }])
    );
    let instructions = manifest["instructions"].as_str().unwrap();
    assert!(instructions.contains("skill://chartbeat/chartbeat/SKILL.md"));
    let skill: Value = serde_json::from_str(
        &Chartbeat::skills()
            .read("skill://chartbeat/SKILL.md")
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
        let output = &tool["outputSchema"];
        for example in output["examples"].as_array().unwrap() {
            for key in example.as_object().unwrap().keys() {
                assert!(output["properties"].get(key).is_some(), "{name} {key}");
            }
            for key in output["required"].as_array().unwrap() {
                assert!(example.get(key.as_str().unwrap()).is_some(), "{name} {key}");
            }
        }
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
