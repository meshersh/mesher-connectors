// Copyright 2027 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use mesher_connectors_kit::fake::{FakeSettings, FakeTransport, binary, response};
use mesher_connectors_kit::media::decode_base64;
use mesher_sdk::http::HttpError;
use serde_json::json;

use super::*;

mod inputs;
mod shapes;

const MANIFEST: &str = include_str!("../manifest.json");

/// The worked examples of the manifest and the skill, with what the API is
/// sent and answers.
const EXAMPLES: &str = include_str!("tests/examples.json");

const TOOLS: [&str; 13] = [
    "readPage",
    "takeScreenshot",
    "createPdf",
    "extractData",
    "crawlSite",
    "getCrawl",
    "cancelCrawl",
    "runBrowserScript",
    "openBrowser",
    "getLiveView",
    "listBrowsers",
    "closeBrowsers",
    "getRecording",
];

const ACCOUNT: &str = "023e105f4ecef8ad9ca31a8372d0c353";
const SESSION: &str = "1909cef7-23e8-4394-bc31-27404bf4348f";
const TAB: &str = "8E598E996530FB09E46A22B8B7754F7F";
const CRAWL: &str = "c7f8c2d9-a8e7-4b6e-8e4d-3d4a1b2c3f4e";

/// A refusal with no hint of its own.
const REFUSAL: &str =
    r#"{"success":false,"errors":[{"code":1101,"message":"Worker threw exception."}]}"#;
const REFUSED: &str = "Cloudflare answered 500: Worker threw exception (1101)";

/// A clock that only counts.
#[derive(Default)]
struct Waits(Vec<u64>);

impl Pause for Waits {
    fn pause(&mut self, seconds: u64) {
        self.0.push(seconds);
    }
}

fn settings() -> FakeSettings {
    FakeSettings::new([("account_id", ACCOUNT)])
}

/// A transport answering each `(status, body)` in turn.
fn answering(answers: &[(u16, Value)]) -> FakeTransport {
    let answers = answers.iter();
    FakeTransport::new(answers.map(|(status, body)| Ok(response(*status, &body.to_string()))))
}

fn request(tool: &str, body: &Value) -> ToolRequest {
    ToolRequest {
        tool: tool.into(),
        body: body.to_string(),
        ..ToolRequest::default()
    }
}

fn call_with(
    tool: &str,
    body: &Value,
    transport: &mut FakeTransport,
    settings: &FakeSettings,
) -> Result<ToolResponse, ConnectorError> {
    let mut waits = Waits::default();
    finish(run(&request(tool, body), transport, settings, &mut waits))
}

fn call(
    tool: &str,
    body: &Value,
    transport: &mut FakeTransport,
) -> Result<ToolResponse, ConnectorError> {
    call_with(tool, body, transport, &settings())
}

fn structured_of(answer: &ToolResponse) -> Value {
    serde_json::from_str(answer.structured.as_deref().expect("structured content")).unwrap()
}

/// The content blocks of an answer after its text.
fn blocks_of(answer: &ToolResponse) -> Vec<Value> {
    let blocks: Value = serde_json::from_str(&answer.content).unwrap();
    list(&blocks)[1..].to_vec()
}

/// The structured answer of a call that succeeds.
fn ok(tool: &str, body: &Value, transport: &mut FakeTransport) -> Value {
    let answer = call(tool, body, transport).expect("an answer");
    assert!(!answer.is_error, "{tool}: {}", text_of(&answer));
    structured_of(&answer)
}

fn text_of(answer: &ToolResponse) -> String {
    let blocks: Value = serde_json::from_str(&answer.content).unwrap();
    blocks[0]["text"].as_str().unwrap().to_owned()
}

/// The text of a tool error.
fn error_of(answer: Result<ToolResponse, ConnectorError>) -> String {
    let answer = answer.expect("a tool answer");
    assert!(answer.is_error, "{answer:?}");
    text_of(&answer)
}

/// The message of an `InvalidInput`, nothing having been sent.
fn refused(tool: &str, body: &Value) -> String {
    let mut transport = FakeTransport::default();
    match call(tool, body, &mut transport) {
        Err(ConnectorError::InvalidInput(message)) => message,
        other => panic!("{tool} {body} not refused as invalid: {other:?}"),
    }
}

/// The `n`th request as `METHOD path?query` after the account's address.
fn line_of(transport: &FakeTransport, n: usize) -> String {
    let sent = &transport.sent[n];
    let base = format!("{DEFAULT_BASE_URL}/accounts/{ACCOUNT}/browser-run");
    let path = sent.url.strip_prefix(&base).expect("the account's address");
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
struct Example {
    input: Value,
    answers: Vec<Response>,
    requests: Vec<Value>,
    output: Value,
}

/// An answer of the examples: status, headers, and a JSON or binary body.
fn answer_of(answer: &Value) -> Response {
    let status = u16::try_from(answer["status"].as_u64().unwrap()).unwrap();
    let mut out = match answer["base64"].as_str() {
        Some(data) => {
            let mut out = binary(status, "", &decode_base64("base64", data).unwrap());
            out.headers.clear();
            out
        }
        None => response(status, &answer["body"].to_string()),
    };
    for (name, value) in answer["headers"].as_object().into_iter().flatten() {
        let value = value.as_str().unwrap().to_owned();
        out.headers.push((name.clone(), value));
    }
    out
}

/// The worked examples of `tool`.
fn examples(tool: &str) -> Vec<Example> {
    let all: Value = serde_json::from_str(EXAMPLES).unwrap();
    list(&all[tool])
        .iter()
        .map(|example| Example {
            input: example["input"].clone(),
            answers: list(&example["answers"]).iter().map(answer_of).collect(),
            requests: list(&example["requests"]).to_vec(),
            output: example["output"].clone(),
        })
        .collect()
}

#[test]
fn every_example_sends_what_it_says_and_answers_as_documented() {
    let manifest: Value = serde_json::from_str(MANIFEST).unwrap();
    for name in TOOLS {
        let mut tools = list(&manifest["tools"]).iter();
        let tool = tools.find(|tool| tool["name"] == name).unwrap();
        for (at, example) in examples(name).iter().enumerate() {
            assert_eq!(tool["inputSchema"]["examples"][at], example.input, "{name}");
            let mut transport = FakeTransport::new(example.answers.iter().cloned().map(Ok));
            let answer = ok(name, &example.input, &mut transport);
            for (n, sent) in example.requests.iter().enumerate() {
                assert_eq!(line_of(&transport, n), sent["request"], "{name} {at}");
                match sent.get("body") {
                    Some(body) => assert_eq!(&transport.body(n), body, "{name} {at} {n}"),
                    None => assert_eq!(transport.sent[n].body.len(), 0, "{name} {at} {n}"),
                }
                assert_eq!(transport.header(n, "user-agent"), Some(USER_AGENT));
                let key = transport.header(n, "authorization");
                assert_eq!(key, None, "the host adds it");
            }
            assert_eq!(transport.sent.len(), example.requests.len(), "{name} {at}");
            assert_eq!(answer, example.output, "{name} {at}");
            let documented = &tool["outputSchema"]["examples"][at];
            assert_eq!(documented, &example.output, "{name} {at} in the manifest");
            let fields = tool["outputSchema"]["properties"].as_object().unwrap();
            for key in answer.as_object().unwrap().keys() {
                assert!(fields.contains_key(key), "{name}'s outputSchema has {key}");
            }
        }
    }
}

/// The field a refusal at `step` lands in, when it does not end the call.
fn soft(tool: &str, example: &Example, step: usize) -> Option<&'static str> {
    let first = example.input["sessionId"].is_null();
    match (tool, step) {
        ("crawlSite", 1..) => Some("readError"),
        ("runBrowserScript", 2) if first => Some("snapshotError"),
        ("runBrowserScript", 1) if !first => Some("screenshotError"),
        ("runBrowserScript", 2) => Some("closeError"),
        ("closeBrowsers", _) => Some("results"),
        ("getRecording", 1) => Some("requestsError"),
        _ => None,
    }
}

/// Runs `tool` on `example` with `answer` at `step`; the last answers are
/// those of closing a browser, for the tools that close one on a failure.
fn failing(
    tool: &str,
    example: &Example,
    step: usize,
    answer: Result<Response, HttpError>,
) -> Result<ToolResponse, ConnectorError> {
    let mut answers: Vec<_> = example.answers[..step].iter().cloned().map(Ok).collect();
    answers.push(answer);
    answers.extend(example.answers[step + 1..].iter().cloned().map(Ok));
    answers.push(Ok(response(200, r#"{"status":"closing"}"#)));
    call(tool, &example.input, &mut FakeTransport::new(answers))
}

#[test]
fn every_example_says_which_step_failed() {
    for tool in TOOLS {
        for example in examples(tool) {
            for step in 0..example.requests.len() {
                let place = format!("{tool} at {step}");
                let got = failing(tool, &example, step, Ok(response(500, REFUSAL)));
                let lost = Err(HttpError::Transport("connection reset".into()));
                let lost = failing(tool, &example, step, lost);
                let html = failing(tool, &example, step, Ok(response(200, "<html>")));
                match soft(tool, &example, step) {
                    Some(field) => {
                        let got = structured_of(&got.unwrap());
                        assert!(got[field].to_string().contains(REFUSED), "{place}: {got}");
                    }
                    None => assert!(error_of(got).starts_with(REFUSED), "{place}"),
                }
                match lost {
                    Err(err) => assert!(format!("{err}").contains("reset"), "{place}: {err}"),
                    Ok(answer) => {
                        assert!(text_of(&answer).contains("connection reset"), "{place}");
                    }
                }
                // Files have no shape that could be wrong.
                let file = ["takeScreenshot", "createPdf"].contains(&tool)
                    || soft(tool, &example, step) == Some("screenshotError");
                match html {
                    Err(err) => assert!(format!("{err}").contains("could not be read"), "{place}"),
                    Ok(answer) => {
                        let said = text_of(&answer).contains("could not be read");
                        assert!(said != file, "{place}");
                    }
                }
            }
        }
    }
}

/// Writes the examples' outputs for the generator (run on purpose:
/// `CF_OUTPUTS=<file> cargo test -p cloudflare-browser-run -- --ignored`).
#[test]
#[ignore = "writes the example outputs the manifest and skill show"]
fn write_example_outputs() {
    let mut all = Map::new();
    for name in TOOLS {
        let outputs: Vec<Value> = examples(name)
            .iter()
            .map(|example| {
                let mut transport = FakeTransport::new(example.answers.iter().cloned().map(Ok));
                ok(name, &example.input, &mut transport)
            })
            .collect();
        all.insert(name.into(), Value::Array(outputs));
    }
    let path = std::env::var("CF_OUTPUTS").expect("CF_OUTPUTS");
    std::fs::write(path, serde_json::to_string_pretty(&all).unwrap()).unwrap();
}

#[test]
fn every_tool_is_named_and_refuses_a_body_it_does_not_take() {
    for name in TOOLS {
        let message = refused(name, &json!({ "bogus": 1 }));
        assert!(message.contains("bogus"), "{name}: {message}");
        refused(name, &json!("not an object"));
    }
    let answer = call("nope", &json!({}), &mut FakeTransport::default());
    assert!(
        matches!(answer, Err(ConnectorError::NotFound(_))),
        "{answer:?}"
    );
}

#[test]
fn ships_its_skill_and_a_complete_manifest() {
    let manifest: Value = serde_json::from_str(MANIFEST).unwrap();
    assert_eq!(manifest["version"], env!("CARGO_PKG_VERSION"));
    let allowed = &manifest["permissions"]["http"]["allow"];
    assert_eq!(allowed, &json!(["https://api.cloudflare.com"]));
    assert_eq!(manifest["auth"]["schemes"], json!([{ "type": "bearer" }]));
    assert_eq!(manifest["auth"]["keyUrl"], json!(KEY_PAGE));
    assert_eq!(manifest["inputs"][1]["name"], "account_id");
    assert_eq!(manifest["inputs"][1]["required"], true);
    assert_eq!(manifest["inputs"][2]["default"], json!(DEFAULT_BASE_URL));
    let uri = "skill://cloudflare-browser-run/SKILL.md";
    let skill = CloudflareBrowserRun::skills().read(uri).expect("the skill");
    let skill: Value = serde_json::from_str(&skill).unwrap();
    let skill = skill[0]["text"].as_str().unwrap();
    assert_eq!(list(&manifest["tools"]).len(), TOOLS.len());
    for name in TOOLS {
        assert!(skill.contains(&format!("## {name}\n")), "it shows {name}");
    }
}

#[test]
fn off_wasm_nothing_is_sent() {
    let sent = CloudflareBrowserRun::call_tool(request("listBrowsers", &json!({})));
    assert!(sent.is_err(), "{sent:?}");
}

#[test]
fn the_real_clock_waits() {
    Sleep.pause(0);
}
