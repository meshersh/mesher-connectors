// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use mesher_connectors_kit::fake::{FakeSettings, FakeTransport, response};
use mesher_sdk::http::{HttpError, Method, Response};
use serde_json::{Value, json};

use super::*;

mod inputs;
mod runs;
mod writes;

/// Every tool, by name.
const TOOLS: [&str; 10] = [
    "listQueries",
    "getQuery",
    "runQuery",
    "saveQuery",
    "listDashboards",
    "getDashboard",
    "saveDashboard",
    "listDataSources",
    "listAlerts",
    "saveAlert",
];

/// The worked examples: each tool's inputs, the answers Redash gives, the
/// requests the tool sends and its output.
const EXAMPLES: &str = include_str!("tests/examples.json");

/// The instance the examples use.
const BASE: &str = "https://redash.example.com/";

/// The inputs the examples use.
pub(crate) fn settings() -> FakeSettings {
    FakeSettings::new([("instance", "redash.example.com")])
}

/// A pause that only records how long it was asked to wait.
#[derive(Debug, Default)]
pub(crate) struct Paused(pub Vec<u64>);

impl Pause for Paused {
    fn pause(&mut self, seconds: u64) {
        self.0.push(seconds);
    }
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
    finish(run(&request(tool, body), transport, settings, pause))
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
    text_of(&answer)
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

/// The `n`th request as `METHOD path?query` after the instance's address.
pub(crate) fn line_of(transport: &FakeTransport, n: usize) -> String {
    let sent = &transport.sent[n];
    let path = sent.url.strip_prefix(BASE).expect("the instance's address");
    let method = match sent.method {
        Method::Get => "GET",
        Method::Post => "POST",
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

/// An answer in the examples: `null` is an empty body.
fn answer_of(answer: &Value) -> Response {
    let status = u16::try_from(answer["status"].as_u64().unwrap()).unwrap();
    match &answer["body"] {
        Value::Null => response(status, ""),
        body => response(status, &body.to_string()),
    }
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
                .map(answer_of)
                .collect(),
            requests: example["requests"].as_array().unwrap().clone(),
            output: example["output"].clone(),
        })
        .collect()
}

/// The refusal the failing steps answer.
const REFUSAL: &str = r#"{"message": "Something went wrong"}"#;

/// Runs `tool` on `example`, failing its step `step` with a refusal and
/// with a lost connection: a refusal stops the tool there (or, for a
/// dashboard widget's run, shows on that widget), a lost connection always.
fn fails_at_every_step(tool: &str, example: &Example) {
    for step in 0..example.answers.len() {
        let before = || -> Vec<Result<Response, HttpError>> {
            example.answers[..step].iter().cloned().map(Ok).collect()
        };
        let mut answers = before();
        answers.push(Ok(response(500, REFUSAL)));
        answers.extend(example.answers[step + 1..].iter().cloned().map(Ok));
        let mut transport = FakeTransport::new(answers);
        let answer = call(tool, &example.input, &mut transport).expect("a tool answer");
        let shown = if answer.is_error {
            text_of(&answer)
        } else {
            answer.structured.unwrap_or_default()
        };
        assert!(
            shown.contains("Redash answered 500: Something went wrong"),
            "{tool} failing at step {step}: {shown}"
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
/// `REDASH_OUTPUTS=<file> cargo test -p redash -- --ignored`).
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
                    Ok(answer) if !answer.is_error => structured_of(&answer),
                    other => json!({ "ERROR": format!("{other:?}") }),
                }
            })
            .collect();
        all.insert(name.into(), Value::Array(outputs));
    }
    let path = std::env::var("REDASH_OUTPUTS").expect("REDASH_OUTPUTS");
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
    let refusal = r#"{"message": "Couldn't find resource. Please login and try again."}"#;
    for tool in manifest["tools"].as_array().unwrap() {
        let name = tool["name"].as_str().unwrap();
        for example in tool["inputSchema"]["examples"].as_array().unwrap() {
            let mut transport = FakeTransport::answering([(404, refusal); 4]);
            let text = error_of(call(name, example, &mut transport));
            assert!(
                text.starts_with(
                    "Redash answered 404: Couldn't find resource. Please login and try again. The \
                     API key was refused"
                ),
                "{name} {example}: {text}"
            );
        }
    }
}

#[test]
fn ships_its_skill_and_a_complete_manifest() {
    let manifest: Value = serde_json::from_str(MANIFEST).unwrap();
    assert_eq!(manifest["version"], env!("CARGO_PKG_VERSION"));
    let allow = manifest["permissions"]["http"]["allow"].as_array().unwrap();
    assert!(allow.contains(&json!("https://*.com")));
    assert_eq!(manifest["inputs"][0]["name"], "instance");
    assert_eq!(manifest["inputs"][0]["required"], true);
    assert_eq!(manifest["inputs"][1]["name"], "base_url");
    assert_eq!(manifest["inputs"][1]["default"], json!(DEFAULT_BASE_URL));
    assert_eq!(
        manifest["auth"]["schemes"],
        json!([{ "type": "header", "name": "Authorization", "prefix": "Key " }])
    );
    assert_eq!(manifest["auth"]["keyUrl"], json!(KEY_PAGE));
    let instructions = manifest["instructions"].as_str().unwrap();
    assert!(instructions.contains("skill://redash/redash/SKILL.md"));
    let skill: Value = serde_json::from_str(
        &Redash::skills()
            .read("skill://redash/SKILL.md")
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
fn off_wasm_nothing_is_sent() {
    let sent = Redash::call_tool(request("listAlerts", &json!({})));
    assert!(sent.is_err(), "{sent:?}");
    Sleep.pause(0);
}
