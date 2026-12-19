// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use mesher_connectors_kit::fake::{FakeSettings, FakeTransport, response};
use mesher_sdk::http::{HttpError, Method, Response};
use serde_json::{Value, json};

use super::*;

mod alerting;
mod checks;
mod others;

/// Every tool, by name.
const TOOLS: [&str; 19] = [
    "listChecks",
    "getCheck",
    "createCheck",
    "updateCheck",
    "pauseChecks",
    "deleteChecks",
    "getCheckReport",
    "getCheckResults",
    "listAlerts",
    "listMaintenance",
    "scheduleMaintenance",
    "updateMaintenance",
    "deleteMaintenance",
    "listContacts",
    "saveContact",
    "saveTeam",
    "deleteContacts",
    "runTest",
    "getAccount",
];

/// The worked examples: each tool's inputs, the answers Pingdom gives, the
/// requests the tool sends and its output.
const EXAMPLES: &str = include_str!("tests/examples.json");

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

/// The `n`th request as `METHOD path?query` after the base URL.
pub(crate) fn line_of(transport: &FakeTransport, n: usize) -> String {
    let sent = &transport.sent[n];
    let path = sent
        .url
        .strip_prefix("https://api.pingdom.com/api/3.1/")
        .expect("the API's base");
    let method = match sent.method {
        Method::Get => "GET",
        Method::Post => "POST",
        Method::Put => "PUT",
        Method::Delete => "DELETE",
        _ => "OTHER",
    };
    format!("{method} {path}")
}

/// One worked example.
pub(crate) struct Example {
    pub(crate) input: Value,
    pub(crate) answers: Vec<Response>,
    pub(crate) requests: Vec<Value>,
    pub(crate) output: Value,
}

/// The worked examples of `tool`.
pub(crate) fn examples(tool: &str) -> Vec<Example> {
    let all: Value = serde_json::from_str(EXAMPLES).unwrap();
    all[tool]
        .as_array()
        .unwrap()
        .iter()
        .map(|example| Example {
            input: example["input"].clone(),
            answers: example["answers"]
                .as_array()
                .unwrap()
                .iter()
                .map(|answer| {
                    let status = u16::try_from(answer["status"].as_u64().unwrap()).unwrap();
                    response(status, &answer["body"].to_string())
                })
                .collect(),
            requests: example["requests"].as_array().unwrap().clone(),
            output: example["output"].clone(),
        })
        .collect()
}

/// Runs `tool` on `example`, failing its step `step` with a refusal and
/// with a lost connection: either stops the tool there, unless the tool
/// reports refusals per item (then only the lost connection stops it).
pub(crate) fn fails_at_every_step(tool: &str, example: &Example) {
    for step in 0..example.answers.len() {
        let before = || -> Vec<Result<Response, HttpError>> {
            example.answers[..step].iter().cloned().map(Ok).collect()
        };
        let mut answers = before();
        answers.push(Ok(response(
            500,
            r#"{"error":{"statuscode":500,"statusdesc":"Internal Server Error","errormessage":"Something went wrong"}}"#,
        )));
        answers.extend(example.answers[step + 1..].iter().cloned().map(Ok));
        let mut transport = FakeTransport::new(answers);
        let answer = call(tool, &example.input, &mut transport).expect("a tool answer");
        let text = if answer.is_error {
            error_of(Ok(answer))
        } else {
            answer.structured.clone().unwrap_or_default()
        };
        assert!(
            text.contains("Pingdom answered 500: Something went wrong"),
            "{tool} failing at step {step}: {text}"
        );
        let mut answers = before();
        answers.push(Err(HttpError::Transport("connection reset".into())));
        let mut transport = FakeTransport::new(answers);
        assert!(
            call(tool, &example.input, &mut transport).is_err(),
            "{tool} lost at {step}"
        );
    }
}

#[test]
fn every_example_sends_what_it_says_and_answers_as_documented() {
    let manifest: Value = serde_json::from_str(MANIFEST).unwrap();
    for name in TOOLS {
        let tool = manifest["tools"]
            .as_array()
            .unwrap()
            .iter()
            .find(|tool| tool["name"] == name)
            .unwrap();
        let documented = tool["outputSchema"]["examples"].as_array().unwrap();
        for (at, example) in examples(name).iter().enumerate() {
            assert_eq!(tool["inputSchema"]["examples"][at], example.input, "{name}");
            let mut transport = FakeTransport::new(example.answers.iter().cloned().map(Ok));
            let answer = structured_of(&call(name, &example.input, &mut transport).unwrap());
            assert_eq!(answer, example.output, "{name} {at}");
            assert_eq!(
                documented[at], example.output,
                "{name} {at} in the manifest"
            );
            assert_eq!(transport.sent.len(), example.requests.len(), "{name} {at}");
            for (n, sent) in example.requests.iter().enumerate() {
                assert_eq!(line_of(&transport, n), sent["request"], "{name} {at}");
                match sent.get("body") {
                    Some(body) => assert_eq!(&transport.body(n), body, "{name} {at} {n}"),
                    None => assert_eq!(transport.sent[n].body.len(), 0, "{name} {at} {n}"),
                }
            }
        }
    }
}

#[test]
fn every_example_stops_at_a_failing_step() {
    for name in TOOLS {
        for example in examples(name) {
            fails_at_every_step(name, &example);
        }
    }
}

/// Writes the examples' outputs for the generator (run on purpose:
/// `PINGDOM_OUTPUTS=<file> cargo test -p pingdom -- --ignored`).
#[test]
#[ignore = "writes the example outputs the manifest and skill show"]
fn write_example_outputs() {
    let mut all = Map::new();
    for name in TOOLS {
        let outputs: Vec<Value> = examples(name)
            .iter()
            .map(|example| {
                let mut transport = FakeTransport::new(example.answers.iter().cloned().map(Ok));
                match call(name, &example.input, &mut transport) {
                    Ok(answer) => structured_of(&answer),
                    Err(err) => json!({ "ERROR": format!("{err:?}") }),
                }
            })
            .collect();
        all.insert(name.into(), Value::Array(outputs));
    }
    let path = std::env::var("PINGDOM_OUTPUTS").expect("PINGDOM_OUTPUTS");
    std::fs::write(path, serde_json::to_string_pretty(&all).unwrap()).unwrap();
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
    let refusal = r#"{"error":{"statuscode":401,"statusdesc":"Unauthorized","errormessage":"Please provide a valid API token"}}"#;
    for tool in manifest["tools"].as_array().unwrap() {
        let name = tool["name"].as_str().unwrap();
        for example in tool["inputSchema"]["examples"].as_array().unwrap() {
            let mut transport = FakeTransport::answering([(401, refusal); 10]);
            let answer = call(name, example, &mut transport).expect("a tool answer");
            let text = if answer.is_error {
                error_of(Ok(answer))
            } else {
                answer.structured.unwrap_or_default()
            };
            assert!(
                text.contains("Pingdom answered 401: Please provide a valid API token"),
                "{name} {example}: {text}"
            );
        }
    }
}

#[test]
fn every_request_carries_the_user_agent_and_json_but_no_token() {
    let mut transport = answering(&[json!({ "checks": [] }), json!({ "checks": [] })]);
    ok("listChecks", &json!({}), &mut transport);
    let sent = &transport.sent[0];
    assert_eq!(sent.method, Method::Get);
    assert_eq!(transport.header(0, "user-agent"), Some(USER_AGENT));
    assert!(USER_AGENT.starts_with("mesher-pingdom/"));
    assert_eq!(transport.header(0, "accept"), Some("application/json"));
    assert!(transport.header(0, "content-type").is_none());
    assert!(
        transport.header(0, "authorization").is_none(),
        "the host adds it"
    );

    let mut transport = answering(&[json!({ "message": "ok" })]);
    ok(
        "pauseChecks",
        &json!({ "paused": true, "checkIds": [1] }),
        &mut transport,
    );
    assert_eq!(
        transport.header(0, "content-type"),
        Some("application/json")
    );
}

#[test]
fn a_changed_base_url_is_used_without_its_slash() {
    let mut transport = answering(&[json!({ "credits": {} }), json!({ "probes": [] })]);
    let settings = FakeSettings::new([("base_url", "https://pingdom.example.com/api/3.1/")]);
    finish(run(
        &request("getAccount", &json!({})),
        &mut transport,
        &settings,
        NOW,
    ))
    .unwrap();
    assert_eq!(
        transport.sent[0].url,
        "https://pingdom.example.com/api/3.1/credits"
    );
}

#[test]
fn a_refusal_quotes_pingdom_or_its_body() {
    let mut transport = FakeTransport::answering([(
        403,
        r#"{"error":{"statuscode":403,"statusdesc":"Forbidden","errormessage":"  Not allowed with a read-only token "}}"#,
    )]);
    let message = error_of(call("getAccount", &json!({}), &mut transport));
    assert_eq!(
        message,
        "Pingdom answered 403: Not allowed with a read-only token"
    );

    let mut transport =
        FakeTransport::answering([(429, "Request limit exceeded, try again later")]);
    let message = error_of(call("getAccount", &json!({}), &mut transport));
    assert_eq!(
        message,
        "Pingdom answered 429: Request limit exceeded, try again later"
    );

    let mut transport = FakeTransport::answering([(404, r#"{"error":{"errormessage":" "}}"#)]);
    let message = error_of(call("getAccount", &json!({}), &mut transport));
    assert!(message.starts_with("Pingdom answered 404"), "{message}");
}

#[test]
fn answers_that_are_empty_or_not_json() {
    let mut transport = FakeTransport::answering([(200, " \n"), (200, "{}")]);
    let answer = ok("getAccount", &json!({}), &mut transport);
    assert_eq!(answer["credits"], json!({}));
    let mut transport = FakeTransport::answering([(200, "<html>oops</html>")]);
    let message = upstream_of(call("getAccount", &json!({}), &mut transport));
    assert_eq!(
        message,
        "Pingdom sent an answer that is not JSON (<html>oops</html>)"
    );
    let mut transport = FakeTransport::answering([(200, "<html>oops</html>")]);
    let message = upstream_of(call(
        "deleteContacts",
        &json!({ "contactIds": [1] }),
        &mut transport,
    ));
    assert!(message.contains("not JSON"), "{message}");
}

#[test]
fn times_are_moments_agents_write() {
    assert_eq!(moment("from", " now ", NOW).unwrap(), NOW);
    assert_eq!(moment("from", "1797600000", NOW).unwrap(), 1_797_600_000);
    assert_eq!(
        moment("from", "2026-12-19T09:00:00+01:00", NOW).unwrap(),
        NOW
    );
    assert_eq!(moment("from", "2026-12-19", NOW).unwrap(), NOW - 8 * 3600);
    assert_eq!(moment("from", "today", NOW).unwrap(), NOW - 8 * 3600);
    assert_eq!(
        moment("from", "2daysAgo", NOW).unwrap(),
        NOW - 8 * 3600 - 2 * DAY
    );
    assert_eq!(moment("from", "6hoursAgo", NOW).unwrap(), NOW - 6 * 3600);
    for bad in [
        "hoursAgo",
        "-1hoursAgo",
        "99999999999999999999hoursAgo",
        "soon",
        "2026-13-01",
    ] {
        let message = format!("{:?}", moment("from", bad, NOW).expect_err(bad));
        assert!(message.contains("is not a time"), "{message}");
    }
    assert_eq!(period(None, None, NOW, DAY).unwrap(), (NOW - DAY, NOW));
    let message = format!(
        "{:?}",
        period(Some("now"), Some("1hoursAgo"), NOW, DAY).unwrap_err()
    );
    assert!(
        message.contains("from (2026-12-19T08:00:00Z) must be before to (2026-12-19T07:00:00Z)"),
        "{message}"
    );
    assert_eq!(iso(0), "1970-01-01T00:00:00Z");
    assert_eq!(iso(NOW + 3661), "2026-12-19T09:01:01Z");
    assert_eq!(
        iso_of(&json!("1797667200")),
        Some(json!("2026-12-19T08:00:00Z"))
    );
    assert_eq!(iso_of(&json!(0)), None);
    assert_eq!(iso_of(&json!(null)), None);
}

#[test]
fn helpers_read_numbers_booleans_and_pages() {
    assert_eq!(int(&json!(7)), Some(7));
    assert_eq!(int(&json!(7.6)), Some(8));
    assert_eq!(int(&json!(" 7 ")), Some(7));
    assert_eq!(int(&json!("x")), None);
    assert_eq!(boolean(&json!(true)), Some(true));
    assert_eq!(boolean(&json!("True")), Some(true));
    assert_eq!(boolean(&json!("false")), Some(false));
    assert_eq!(boolean(&json!("maybe")), None);
    assert_eq!(boolean(&json!(1)), None);
    assert_eq!(next_offset(0, 2, 2), Some(2));
    assert_eq!(next_offset(0, 2, 1), None);
    assert_eq!(joined(&[1, 2]), "1,2");
    assert_eq!(list(&json!(null)).len(), 0);
    let mut map = Map::new();
    put(&mut map, "a", Some(Value::Null));
    put(&mut map, "b", None);
    assert_eq!(map.len(), 0);
    assert!(format!("{:?}", required("name", " ").unwrap_err()).contains("name is empty"));
    assert!(
        format!("{:?}", bounded("limit", Some(0), 1, 1, 2).unwrap_err())
            .contains("limit must be from 1 to 2, not 0")
    );
}

#[test]
fn off_wasm_nothing_is_sent() {
    let sent = Pingdom::call_tool(request("getAccount", &json!({})));
    assert!(sent.is_err(), "{sent:?}");
    assert!(now() > NOW - 365 * DAY);
}

#[test]
fn ships_its_skill_and_a_complete_manifest() {
    let manifest: Value = serde_json::from_str(MANIFEST).unwrap();
    assert_eq!(manifest["version"], env!("CARGO_PKG_VERSION"));
    assert_eq!(
        manifest["permissions"]["http"]["allow"],
        json!(["https://api.pingdom.com"])
    );
    assert!(DEFAULT_BASE_URL.starts_with("https://api.pingdom.com/"));
    assert_eq!(manifest["inputs"][0]["name"], "base_url");
    assert_eq!(manifest["inputs"][0]["default"], json!(DEFAULT_BASE_URL));
    assert_eq!(manifest["auth"]["schemes"], json!([{ "type": "bearer" }]));
    let instructions = manifest["instructions"].as_str().unwrap();
    assert!(instructions.contains("skill://pingdom/pingdom/SKILL.md"));
    let skill: Value = serde_json::from_str(
        &Pingdom::skills()
            .read("skill://pingdom/SKILL.md")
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
