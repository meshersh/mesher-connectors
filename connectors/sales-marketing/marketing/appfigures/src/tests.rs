// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use mesher_connectors_kit::fake::{FakeSettings, FakeTransport, response};
use mesher_sdk::http::{HttpError, Method, Response};
use serde_json::{Value, json};

use super::*;

#[expect(clippy::unreadable_literal, reason = "ids as Appfigures writes them")]
mod account;
#[expect(clippy::unreadable_literal, reason = "ids as Appfigures writes them")]
mod reports;
#[expect(clippy::unreadable_literal, reason = "ids as Appfigures writes them")]
mod reviews;
#[expect(clippy::unreadable_literal, reason = "ids as Appfigures writes them")]
mod store;

/// Every tool, by name.
const TOOLS: [&str; 12] = [
    "getAccount",
    "listProducts",
    "findProducts",
    "updateProduct",
    "getReport",
    "listReviews",
    "replyToReview",
    "getRanks",
    "getTopCharts",
    "getKeywordRanks",
    "getFeatured",
    "manageEvents",
];

/// 2026-12-19T08:00:00Z.
pub(crate) const NOW: i64 = 1_797_667_200;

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
    finish(run(
        &request(tool, body),
        transport,
        &FakeSettings::default(),
        NOW,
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
        .strip_prefix("https://api.appfigures.com/v2/")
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

/// The query of the `n`th request as `key=value` pairs joined by `&`,
/// decoded.
pub(crate) fn query_text(transport: &FakeTransport, n: usize) -> String {
    query_of(transport, n)
        .iter()
        .map(|(key, value)| format!("{key}={value}"))
        .collect::<Vec<_>>()
        .join("&")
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
        answers.push(Ok(response(500, r#"{"status":500,"message":"Oops"}"#)));
        let mut transport = FakeTransport::new(answers);
        assert_eq!(
            error_of(call(tool, body, &mut transport)),
            "Appfigures answered 500: Oops",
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
                r#"{"status":401,"message":"AccessToken invalid","additional":""}"#,
            )]);
            let answer = call(name, example, &mut transport);
            assert_eq!(
                error_of(answer),
                "Appfigures answered 401: AccessToken invalid",
                "{name} {example}"
            );
        }
    }
}

#[test]
fn every_request_names_the_app_but_carries_no_token() {
    let mut transport = answering(&[json!({})]);
    ok("listProducts", &json!({}), &mut transport);
    let sent = &transport.sent[0];
    assert_eq!(sent.url, "https://api.appfigures.com/v2/products/mine");
    assert_eq!(sent.method, Method::Get);
    assert_eq!(transport.header(0, "user-agent"), Some(USER_AGENT));
    assert!(USER_AGENT.starts_with("mesher-appfigures/"));
    assert_eq!(transport.header(0, "accept"), Some("application/json"));
    assert!(transport.header(0, "content-type").is_none());
    assert!(
        transport.header(0, "authorization").is_none(),
        "the host adds it"
    );
    assert_eq!(sent.body.len(), 0);
}

#[test]
fn a_changed_base_url_is_used_without_its_slash() {
    let mut transport = answering(&[json!({})]);
    let settings = FakeSettings::new([("base_url", "https://af.example.com/v2/")]);
    let answer = run(
        &request("listProducts", &json!({})),
        &mut transport,
        &settings,
        NOW,
    );
    assert!(answer.is_ok());
    assert_eq!(
        transport.sent[0].url,
        "https://af.example.com/v2/products/mine"
    );
}

#[test]
fn a_refusal_quotes_appfigures_message_and_details() {
    let cases = [
        (
            403,
            r#"{"status":403,"message":"No API Access","additional":"The authenticated account is locked due to an unpaid balance."}"#,
            "Appfigures answered 403: No API Access: The authenticated account is locked due to \
             an unpaid balance.",
        ),
        (
            401,
            r#"{"status":401,"message":"AccessToken invalid","error":"oauth_error","additional":""}"#,
            "Appfigures answered 401: AccessToken invalid",
        ),
        (
            404,
            r#"{"status":404,"message":"Not Found","additional":{"see":"http://docs.appfigures.com/"}}"#,
            "Appfigures answered 404: Not Found",
        ),
        (502, "Bad gateway", "Appfigures answered 502: Bad gateway"),
        (500, r#"{"message":""}"#, "Appfigures answered 500"),
    ];
    for (status, body, expected) in cases {
        let mut transport = FakeTransport::answering([(status, body)]);
        let message = error_of(call("listProducts", &json!({}), &mut transport));
        assert_eq!(message, expected);
    }
}

#[test]
fn answers_that_are_empty_or_not_json() {
    let mut transport = FakeTransport::answering([(200, " \n")]);
    let answer = ok("listProducts", &json!({}), &mut transport);
    assert_eq!(answer, json!({ "count": 0, "products": [] }));
    let mut transport = FakeTransport::answering([(200, "<html>oops</html>")]);
    let message = upstream_of(call("listProducts", &json!({}), &mut transport));
    assert_eq!(
        message,
        "Appfigures sent an answer that is not JSON (<html>oops</html>)"
    );
}

#[test]
fn helpers_read_lists_fields_and_numbers() {
    assert_eq!(entries(&json!([1, 2])), vec![json!(1), json!(2)]);
    assert_eq!(entries(&json!({ "results": [3] })), vec![json!(3)]);
    assert_eq!(
        entries(&json!({ "7": { "id": 7 }, "total": 1 })),
        vec![json!({ "id": 7 })]
    );
    assert_eq!(entries(&json!(null)), Vec::<Value>::new());
    assert_eq!(list(&json!([1])), &[json!(1)]);
    assert_eq!(list(&json!({})).len(), 0);
    assert_eq!(
        Value::Object(pick(
            &json!({ "a": 1, "b": null }),
            &[("a", "x"), ("b", "y"), ("c", "z")]
        )),
        json!({ "x": 1 })
    );
    assert_eq!(number(&json!("5.00")), json!(5.0));
    assert_eq!(number(&json!("4.2.1")), json!("4.2.1"));
    assert_eq!(number(&json!("NaN")), json!("NaN"));
    assert_eq!(number(&json!(3)), json!(3));
    assert_eq!(joined(&[1, 2], ";"), "1;2");
    let many = (0..25).map(|n| n.to_string()).collect::<Vec<_>>();
    assert!(choices(&many).ends_with("19, …"));
    assert_eq!(choices(&many[..2]), "0, 1");
}

#[test]
fn days_are_dates_words_or_offsets() {
    let today = NOW.div_euclid(DAY);
    assert_eq!(day("start", "2026-12-01", today).unwrap(), "2026-12-01");
    assert_eq!(day("start", " today ", today).unwrap(), "2026-12-19");
    assert_eq!(day("start", "yesterday", today).unwrap(), "2026-12-18");
    assert_eq!(day("start", "7daysAgo", today).unwrap(), "2026-12-12");
    assert_eq!(day("start", "-30", today).unwrap(), "2026-11-19");
    for bad in ["-", "-x", "-99999999999999999999", "2026-13-01", "soon"] {
        let message = format!("{:?}", day("start", bad, today).expect_err(bad));
        assert!(message.contains("is not a day"), "{message}");
    }
    assert_eq!(report_day("start", "-2w", today).unwrap(), "-2w");
    assert_eq!(report_day("start", "w", today).unwrap(), "w");
    assert_eq!(report_day("start", "-1y", today).unwrap(), "-1y");
    assert_eq!(report_day("start", "-30", today).unwrap(), "2026-11-19");
    for bad in ["-2ww", "-2d", "x1m", "nope"] {
        let message = format!("{:?}", report_day("end", bad, today).expect_err(bad));
        assert!(message.contains("is not a date"), "{message}");
    }
}

#[test]
fn countries_numbers_and_text_are_checked() {
    assert_eq!(
        countries(&["us".into(), " gb ".into()], ";").unwrap(),
        "US;GB"
    );
    for bad in ["USA", "U1", ""] {
        let message = format!("{:?}", country(bad).expect_err(bad));
        assert!(message.contains("two-letter ISO code"), "{message}");
    }
    assert_eq!(bounded("count", None, 25, 1, 500).unwrap(), 25);
    let message = format!("{:?}", bounded("count", Some(0), 25, 1, 500).unwrap_err());
    assert!(
        message.contains("count must be from 1 to 500, not 0"),
        "{message}"
    );
    assert_eq!(required("q", " a ").unwrap(), "a");
    let message = format!("{:?}", required("q", " ").unwrap_err());
    assert!(message.contains("q is empty"), "{message}");
}

#[test]
fn off_wasm_nothing_is_sent() {
    let sent = Appfigures::call_tool(request("getAccount", &json!({})));
    assert!(sent.is_err(), "{sent:?}");
    assert!(now() > NOW);
}

#[test]
fn ships_its_skill_and_a_complete_manifest() {
    let manifest: Value = serde_json::from_str(MANIFEST).unwrap();
    assert_eq!(manifest["version"], env!("CARGO_PKG_VERSION"));
    assert_eq!(
        manifest["permissions"]["http"]["allow"],
        json!(["https://api.appfigures.com"])
    );
    assert_eq!(manifest["inputs"][0]["name"], "base_url");
    assert_eq!(manifest["inputs"][0]["default"], json!(DEFAULT_BASE_URL));
    assert_eq!(manifest["auth"]["schemes"], json!([{ "type": "bearer" }]));
    let instructions = manifest["instructions"].as_str().unwrap();
    assert!(instructions.contains("skill://appfigures/appfigures/SKILL.md"));
    let skill: Value = serde_json::from_str(
        &Appfigures::skills()
            .read("skill://appfigures/SKILL.md")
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
