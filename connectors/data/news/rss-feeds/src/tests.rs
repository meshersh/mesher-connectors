// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use mesher_connectors_kit::fake::{FakeTransport, response};
use mesher_sdk::http::{HttpError, Response};
use serde_json::{Map, Value, json};

use super::*;

mod fetching;
mod formats;
mod inputs;
mod markup;

/// Every tool, by name.
const TOOLS: [&str; 3] = ["findFeeds", "readFeed", "latestItems"];

/// The worked examples: each tool's inputs, what the sites answer, the
/// requests the tool sends and its output.
const EXAMPLES: &str = include_str!("tests/examples.json");

/// The moment the examples run at: 2026-12-19T12:00:00Z.
pub(crate) const NOW: i64 = 1_797_681_600;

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
    finish(run(&request(tool, body), transport, NOW))
}

pub(crate) fn structured_of(answer: &ToolResponse) -> Value {
    serde_json::from_str(answer.structured.as_deref().expect("structured content")).unwrap()
}

/// The structured answer of a call that succeeds.
pub(crate) fn ok(tool: &str, body: &Value, transport: &mut FakeTransport) -> Value {
    let answer = call(tool, body, transport).expect("an answer");
    assert!(!answer.is_error, "{answer:?}");
    structured_of(&answer)
}

/// The text of a tool error.
pub(crate) fn error_of(answer: Result<ToolResponse, ConnectorError>) -> String {
    let answer = answer.expect("a tool answer");
    assert!(answer.is_error, "{answer:?}");
    text_of(&answer)
}

/// The text of an answer's first content block.
pub(crate) fn text_of(answer: &ToolResponse) -> String {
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

/// `tool` refuses `body` before anything is sent, saying `part`.
pub(crate) fn refused(tool: &str, body: &Value, part: &str) {
    let mut transport = FakeTransport::default();
    let message = invalid_of(call(tool, body, &mut transport));
    assert!(message.contains(part), "{tool} {body}: {message}");
    assert_eq!(transport.sent.len(), 0, "{tool} sent nothing");
}

/// An answer with `status`, `headers` and `body`.
pub(crate) fn answer(status: u16, headers: &[(&str, &str)], body: &str) -> Response {
    Response {
        status,
        headers: headers
            .iter()
            .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
            .collect(),
        body: body.as_bytes().to_vec(),
    }
}

/// A transport answering each of `answers` in turn.
pub(crate) fn answering(answers: Vec<Response>) -> FakeTransport {
    FakeTransport::new(answers.into_iter().map(Ok))
}

/// The addresses `transport` was sent, in order.
pub(crate) fn urls(transport: &FakeTransport) -> Vec<&str> {
    transport
        .sent
        .iter()
        .map(|sent| sent.url.as_str())
        .collect()
}

/// One worked example.
pub(crate) struct Example {
    pub(crate) input: Value,
    pub(crate) answers: Vec<Response>,
    pub(crate) requests: Vec<Value>,
    pub(crate) output: Value,
}

/// An answer in the examples; `latin1` bodies are sent as ISO-8859-1.
fn answer_of(answer: &Value) -> Response {
    let body = answer["body"].as_str().unwrap();
    let body = if answer["latin1"] == true {
        body.chars()
            .map(|c| u8::try_from(u32::from(c)).unwrap())
            .collect()
    } else {
        body.as_bytes().to_vec()
    };
    Response {
        status: u16::try_from(answer["status"].as_u64().unwrap()).unwrap(),
        headers: answer["headers"]
            .as_object()
            .unwrap()
            .iter()
            .map(|(name, value)| (name.clone(), value.as_str().unwrap().to_owned()))
            .collect(),
        body,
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

/// The manifest's entry for `tool`.
fn manifest_tool(tool: &str) -> Value {
    let manifest: Value = serde_json::from_str(MANIFEST).unwrap();
    manifest["tools"]
        .as_array()
        .unwrap()
        .iter()
        .find(|entry| entry["name"] == tool)
        .unwrap()
        .clone()
}

/// The headers of a conditional GET.
const CONDITIONAL: [&str; 2] = ["if-none-match", "if-modified-since"];

#[test]
fn every_example_sends_what_it_says_and_answers_as_documented() {
    for name in TOOLS {
        let tool = manifest_tool(name);
        let documented = tool["outputSchema"]["examples"].as_array().unwrap();
        for (at, example) in examples(name).iter().enumerate() {
            assert_eq!(tool["inputSchema"]["examples"][at], example.input, "{name}");
            let mut transport = FakeTransport::new(example.answers.iter().cloned().map(Ok));
            let answer = ok(name, &example.input, &mut transport);
            assert_eq!(answer, example.output, "{name} {at}");
            assert_eq!(
                documented[at], example.output,
                "{name} {at} in the manifest"
            );
            assert_eq!(transport.sent.len(), example.requests.len(), "{name} {at}");
            for (n, sent) in example.requests.iter().enumerate() {
                assert_eq!(
                    format!("GET {}", transport.sent[n].url),
                    sent["request"],
                    "{name} {at}"
                );
                assert_eq!(transport.header(n, "user-agent"), Some(USER_AGENT));
                assert_eq!(transport.header(n, "accept"), Some(ACCEPT));
                for header in CONDITIONAL {
                    assert_eq!(
                        transport.header(n, header),
                        sent["headers"][header].as_str(),
                        "{name} {at} {n} {header}"
                    );
                }
            }
        }
    }
}

/// Whether failing step `step` of `tool`'s example `at` only means a
/// guessed address was not a feed.
fn is_guess(tool: &str, at: usize, step: usize) -> bool {
    tool == "findFeeds" && at == 1 && step > 0
}

#[test]
fn every_example_stops_or_reports_at_a_failing_step() {
    for name in TOOLS {
        for (at, example) in examples(name).iter().enumerate() {
            for step in 0..example.answers.len() {
                let queue = |failure: Result<Response, HttpError>| {
                    let mut answers: Vec<_> =
                        example.answers[..step].iter().cloned().map(Ok).collect();
                    answers.push(failure);
                    answers.extend(example.answers[step + 1..].iter().cloned().map(Ok));
                    // The guesses after a failed one find nothing.
                    answers.extend((0..GUESSES.len()).map(|_| Ok(response(404, "Not Found"))));
                    FakeTransport::new(answers)
                };
                let refusal = response(500, r#"{"message": "Something went wrong"}"#);
                let answer =
                    call(name, &example.input, &mut queue(Ok(refusal))).expect("an answer");
                let shown = if answer.is_error {
                    text_of(&answer)
                } else {
                    answer.structured.unwrap_or_default()
                };
                assert!(
                    shown.contains("answered 500: Something went wrong")
                        || is_guess(name, at, step),
                    "{name} {at} failing at step {step}: {shown}"
                );
                let lost = Err(HttpError::Transport("connection reset".into()));
                let answer = call(name, &example.input, &mut queue(lost));
                match answer {
                    Ok(answer) => assert!(
                        name == "latestItems"
                            && answer
                                .structured
                                .unwrap_or_default()
                                .contains("connection reset")
                            || is_guess(name, at, step),
                        "{name} {at} lost at {step}"
                    ),
                    Err(err) => assert!(
                        matches!(err, ConnectorError::Upstream(_)),
                        "{name} {at} lost at {step}: {err:?}"
                    ),
                }
            }
        }
    }
}

/// Writes the examples' outputs for the generator (run on purpose:
/// `RSS_FEEDS_OUTPUTS=<file> cargo test -p rss-feeds -- --ignored`).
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
    let path = std::env::var("RSS_FEEDS_OUTPUTS").expect("RSS_FEEDS_OUTPUTS");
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
fn every_input_example_is_accepted_and_reaches_the_site() {
    for name in TOOLS {
        let tool = manifest_tool(name);
        for example in tool["inputSchema"]["examples"].as_array().unwrap() {
            let gone = answer(410, &[("content-type", "text/plain")], "Gone for good");
            let mut transport = answering(vec![gone; 4]);
            let answer = call(name, example, &mut transport).expect("a tool answer");
            let shown = if answer.is_error {
                text_of(&answer)
            } else {
                answer.structured.unwrap_or_default()
            };
            assert!(
                shown.contains("answered 410: Gone for good"),
                "{name} {example}: {shown}"
            );
        }
    }
}

#[test]
fn ships_its_skill_and_a_complete_manifest() {
    let manifest: Value = serde_json::from_str(MANIFEST).unwrap();
    assert_eq!(manifest["version"], env!("CARGO_PKG_VERSION"));
    let allow = manifest["permissions"]["http"]["allow"].as_array().unwrap();
    for tld in ["com", "org", "io", "blog", "news", "xn--p1ai"] {
        assert!(allow.contains(&json!(format!("https://*.{tld}"))), "{tld}");
    }
    assert!(manifest.get("auth").is_none(), "no account");
    let instructions = manifest["instructions"].as_str().unwrap();
    assert!(instructions.contains("skill://rss-feeds/rss-feeds/SKILL.md"));
    let skill: Value = serde_json::from_str(
        &RssFeeds::skills()
            .read("skill://rss-feeds/SKILL.md")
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
        assert_eq!(tool["annotations"]["readOnlyHint"], true, "{name}");
        assert_eq!(tool["annotations"]["destructiveHint"], false, "{name}");
    }
}

#[test]
fn off_wasm_nothing_is_sent() {
    let sent = RssFeeds::call_tool(request(
        "readFeed",
        &json!({ "url": "https://example.com/feed" }),
    ));
    assert!(sent.is_err(), "{sent:?}");
    assert!(now() > NOW - 86_400, "the clock reads now");
}
