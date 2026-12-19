// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use mesher_connectors_kit::fake::{FakeSettings, FakeTransport, response};
use mesher_sdk::http::{HttpError, Method, Response};
use serde_json::{Value, json};

use super::*;

mod checks;
mod others;

/// Every tool, by name.
const TOOLS: [&str; 14] = [
    "listChecks",
    "getCheck",
    "createCheck",
    "updateCheck",
    "pauseChecks",
    "deleteChecks",
    "getCheckHistory",
    "listMaintenanceWindows",
    "saveMaintenanceWindow",
    "deleteMaintenanceWindows",
    "listContactGroups",
    "saveContactGroup",
    "deleteContactGroups",
    "listLocations",
];

/// The worked examples: each tool's inputs, the answers `StatusCake`
/// gives, the requests the tool sends and its output.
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

/// A list answer of `items` on one page.
pub(crate) fn page(items: &[Value]) -> Value {
    json!({ "data": items, "metadata": { "page": 1, "page_count": 1 } })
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
        .strip_prefix("https://api.statuscake.com/v1/")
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

/// The form body of the `n`th request.
pub(crate) fn form_of(transport: &FakeTransport, n: usize) -> String {
    String::from_utf8(transport.sent[n].body.clone()).unwrap()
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
const REFUSAL: &str =
    r#"{"message":"Something went wrong","errors":{"check_rate":["must be one of 0, 30"]}}"#;

/// Runs `tool` on `example`, failing its step `step` with a refusal and
/// with a lost connection: either stops the tool there, unless the tool
/// reports refusals per item (then only the lost connection stops it).
pub(crate) fn fails_at_every_step(tool: &str, example: &Example) {
    for step in 0..example.answers.len() {
        let before = || -> Vec<Result<Response, HttpError>> {
            example.answers[..step].iter().cloned().map(Ok).collect()
        };
        let mut answers = before();
        answers.push(Ok(response(500, REFUSAL)));
        answers.extend(example.answers[step + 1..].iter().cloned().map(Ok));
        let mut transport = FakeTransport::new(answers);
        let answer = call(tool, &example.input, &mut transport).expect("a tool answer");
        let text = if answer.is_error {
            error_of(Ok(answer))
        } else {
            answer.structured.clone().unwrap_or_default()
        };
        assert!(
            text.contains(
                "StatusCake answered 500: Something went wrong (check_rate: must be one of 0, 30)"
            ),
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
                    Some(body) => assert_eq!(&form_of(&transport, n), body, "{name} {at} {n}"),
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
/// `STATUSCAKE_OUTPUTS=<file> cargo test -p statuscake -- --ignored`).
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
    let path = std::env::var("STATUSCAKE_OUTPUTS").expect("STATUSCAKE_OUTPUTS");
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
    for tool in manifest["tools"].as_array().unwrap() {
        let name = tool["name"].as_str().unwrap();
        for example in tool["inputSchema"]["examples"].as_array().unwrap() {
            let mut transport = FakeTransport::answering([(403, ""); 10]);
            let answer = call(name, example, &mut transport).expect("a tool answer");
            let text = if answer.is_error {
                error_of(Ok(answer))
            } else {
                answer.structured.unwrap_or_default()
            };
            assert!(
                text.contains("StatusCake answered 403: the API token was refused"),
                "{name} {example}: {text}"
            );
        }
    }
}

#[test]
fn every_request_carries_the_user_agent_and_a_form_but_no_token() {
    let mut transport = answering(&[page(&[])]);
    ok("listChecks", &json!({ "kinds": ["ssl"] }), &mut transport);
    let sent = &transport.sent[0];
    assert_eq!(sent.method, Method::Get);
    assert_eq!(transport.header(0, "user-agent"), Some(USER_AGENT));
    assert!(USER_AGENT.starts_with("mesher-statuscake/"));
    assert_eq!(transport.header(0, "accept"), Some("application/json"));
    assert!(transport.header(0, "content-type").is_none());
    assert!(
        transport.header(0, "authorization").is_none(),
        "the host adds it"
    );

    let mut transport = FakeTransport::answering([(204, "")]);
    ok(
        "pauseChecks",
        &json!({ "checks": [{ "kind": "ssl", "id": 1 }] }),
        &mut transport,
    );
    assert_eq!(
        transport.header(0, "content-type"),
        Some("application/x-www-form-urlencoded")
    );
}

#[test]
fn a_changed_base_url_is_used_without_its_slash() {
    let mut transport = answering(&[json!({ "data": [] })]);
    let settings = FakeSettings::new([("base_url", "https://statuscake.example.com/v1/")]);
    finish(run(
        &request("listLocations", &json!({})),
        &mut transport,
        &settings,
        NOW,
    ))
    .unwrap();
    assert_eq!(
        transport.sent[0].url,
        "https://statuscake.example.com/v1/uptime-locations"
    );
}

#[test]
fn a_refusal_quotes_statuscake_or_says_how_to_get_a_token() {
    for (status, body, expected) in [
        (
            404,
            r#"{"message":"  No results found "}"#,
            "StatusCake answered 404: No results found",
        ),
        (
            400,
            r#"{"message":"The request could not be processed","errors":{"website_url":["is required","is not a valid URL"],"period":"too short","n":[3]}}"#,
            "StatusCake answered 400: The request could not be processed (website_url: is \
             required, is not a valid URL; period: too short; n: 3)",
        ),
        (
            422,
            r#"{"message":"Nope","errors":{"x":7}}"#,
            "StatusCake answered 422: Nope (x: 7)",
        ),
        (
            429,
            "Too Many Requests",
            "StatusCake answered 429: Too Many Requests",
        ),
        (
            401,
            " ",
            "StatusCake answered 401: the API token was refused (missing, wrong or deleted). \
             Make one at https://app.statuscake.com/User.php and sign in again with it",
        ),
        (403, "denied", "StatusCake answered 403: denied"),
        (500, r#"{"message":" "}"#, "StatusCake answered 500"),
    ] {
        let mut transport = FakeTransport::answering([(status, body)]);
        let message = error_of(call("listLocations", &json!({}), &mut transport));
        assert_eq!(message, expected);
    }
}

#[test]
fn answers_that_are_empty_or_not_json() {
    let mut transport = FakeTransport::answering([(200, " \n")]);
    let answer = ok("listLocations", &json!({}), &mut transport);
    assert_eq!(answer["total"], 0);
    let mut transport = FakeTransport::answering([(200, "<html>oops</html>")]);
    let message = upstream_of(call("listLocations", &json!({}), &mut transport));
    assert_eq!(
        message,
        "StatusCake sent an answer that is not JSON (<html>oops</html>)"
    );
    let mut transport = FakeTransport::answering([(200, "<html>oops</html>")]);
    let message = upstream_of(call(
        "deleteContactGroups",
        &json!({ "groupIds": [1] }),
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
    ] {
        let message = format!("{:?}", moment("from", bad, NOW).expect_err(bad));
        assert!(message.contains("is not a time"), "{message}");
    }
    assert_eq!(iso(0), "1970-01-01T00:00:00Z");
    assert_eq!(iso(NOW + 3661), "2026-12-19T09:01:01Z");
}

#[test]
fn helpers_read_ids_keys_links_and_forms() {
    assert_eq!(camel("website_url"), "websiteUrl");
    assert_eq!(camel("id"), "id");
    assert_eq!(
        camelize(&json!([{ "a_b": [{ "c_d": 1 }] }])),
        json!([{ "aB": [{ "cD": 1 }] }])
    );
    assert_eq!(object(&json!(null)).len(), 0);
    assert_eq!(list(&json!(null)).len(), 0);
    assert_eq!(before_of("https://x/v1/a?limit=1&before=17"), Some(17));
    assert_eq!(before_of("https://x/v1/a?limit=1"), None);
    assert_eq!(before_of("https://x/v1/a"), None);
    assert_eq!(before_of("https://x/v1/a?before=x"), None);
    assert_eq!(Id::Number(12).digits("id").unwrap(), "12");
    assert_eq!(Id::Text(" 12 ".into()).digits("id").unwrap(), "12");
    for bad in [
        Id::Number(0),
        Id::Number(-3),
        Id::Text("abc".into()),
        Id::Text(String::new()),
    ] {
        let message = format!("{:?}", bad.digits("checkId").unwrap_err());
        assert!(message.contains("checkId must be an id"), "{message}");
    }
    assert!(format!("{:?}", id_list("ids", &[]).unwrap_err()).contains("ids is empty"));
    assert!(format!("{:?}", required("name", " ").unwrap_err()).contains("name is empty"));
    assert!(
        format!("{:?}", bounded("limit", Some(0), 1, 1, 2).unwrap_err())
            .contains("limit must be from 1 to 2, not 0")
    );
    assert_eq!(new_id(&json!({ "data": { "new_id": 9 } })).unwrap(), "9");
    assert!(format!("{:?}", new_id(&json!({})).unwrap_err()).contains("no new_id"));
    let mut form = Form::default();
    form.text("name", "A & B");
    form.list("tags", &[]);
    form.list("regions", &["london".into(), "paris".into()]);
    assert_eq!(
        form.encoded(),
        "name=A%20%26%20B&tags[]=&regions[]=london&regions[]=paris"
    );
    assert_eq!(
        url(
            "https://x",
            "a",
            &vec![("q", "a b".into()), ("n", "1".into())]
        ),
        "https://x/a?q=a%20b&n=1"
    );
}

#[test]
fn off_wasm_nothing_is_sent() {
    let sent = StatusCake::call_tool(request("listLocations", &json!({})));
    assert!(sent.is_err(), "{sent:?}");
    assert!(now() > NOW - 365 * DAY);
}

#[test]
fn ships_its_skill_and_a_complete_manifest() {
    let manifest: Value = serde_json::from_str(MANIFEST).unwrap();
    assert_eq!(manifest["version"], env!("CARGO_PKG_VERSION"));
    assert_eq!(
        manifest["permissions"]["http"]["allow"],
        json!(["https://api.statuscake.com"])
    );
    assert!(DEFAULT_BASE_URL.starts_with("https://api.statuscake.com/"));
    assert_eq!(manifest["inputs"][0]["name"], "base_url");
    assert_eq!(manifest["inputs"][0]["default"], json!(DEFAULT_BASE_URL));
    assert_eq!(manifest["auth"]["schemes"], json!([{ "type": "bearer" }]));
    assert_eq!(manifest["auth"]["keyUrl"], json!(KEY_PAGE));
    let instructions = manifest["instructions"].as_str().unwrap();
    assert!(instructions.contains("skill://statuscake/statuscake/SKILL.md"));
    let skill: Value = serde_json::from_str(
        &StatusCake::skills()
            .read("skill://statuscake/SKILL.md")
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
