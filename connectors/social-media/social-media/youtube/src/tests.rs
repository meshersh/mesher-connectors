// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use mesher_connectors_kit::fake::{FakeSettings, FakeTransport, response};
use mesher_sdk::http::{HttpError, Method, Response};
use serde_json::{Value, json};

use super::*;

mod analytics;
mod channels;
mod comments;
mod playlists;
mod search;
mod videos;

pub(crate) const DATA: &str = "https://youtube.googleapis.com/youtube/v3";
pub(crate) const CH: &str = "UCx8bZ3mesherDemo0000001";
pub(crate) const UP: &str = "UUx8bZ3mesherDemo0000001";
pub(crate) const V1: &str = "aBcDeFgHiJ1";
pub(crate) const V2: &str = "kLmNoPqRsT2";
pub(crate) const PL: &str = "PLmesherDemoTutorials01";

/// 2026-12-19T09:00:00Z, which is 19 December in Pacific Time.
pub(crate) const NOW: i64 = 1_797_670_800;

pub(crate) fn request(tool: &str, body: &Value) -> ToolRequest {
    ToolRequest {
        tool: tool.into(),
        body: body.to_string(),
        ..ToolRequest::default()
    }
}

/// Runs `tool` with no input set.
pub(crate) fn call(
    tool: &str,
    body: &Value,
    transport: &mut FakeTransport,
) -> Result<ToolResponse, ConnectorError> {
    call_with(tool, body, transport, &FakeSettings::default())
}

pub(crate) fn call_with(
    tool: &str,
    body: &Value,
    transport: &mut FakeTransport,
    settings: &FakeSettings,
) -> Result<ToolResponse, ConnectorError> {
    finish(run(&request(tool, body), transport, settings, NOW))
}

/// Runs `tool` against `answers`, all 200 (`null` for an empty body): its
/// structured answer and the transport, to check what was sent.
pub(crate) fn ok(tool: &str, body: &Value, answers: &[Value]) -> (Value, FakeTransport) {
    let bodies = texts(answers);
    let mut transport = FakeTransport::answering(bodies.iter().map(|b| (200, b.as_str())));
    let answer = call(tool, body, &mut transport).unwrap();
    assert_eq!(
        transport.sent.len(),
        answers.len(),
        "{tool}: every answer used"
    );
    (structured_of(&answer), transport)
}

/// Answers as bodies: `null` is an empty one.
fn texts(answers: &[Value]) -> Vec<String> {
    answers
        .iter()
        .map(|answer| {
            if answer.is_null() {
                String::new()
            } else {
                answer.to_string()
            }
        })
        .collect()
}

pub(crate) fn structured_of(answer: &ToolResponse) -> Value {
    assert!(!answer.is_error, "{answer:?}");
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

/// What `tool` refuses `body` with, before sending anything.
pub(crate) fn refused(tool: &str, body: &Value) -> String {
    let mut transport = FakeTransport::default();
    let message = invalid_of(call(tool, body, &mut transport));
    assert_eq!(transport.sent.len(), 0, "{tool}: nothing sent");
    message
}

/// A Google refusal with `message`.
pub(crate) fn refusal(code: u16, message: &str) -> String {
    json!({ "error": { "code": code, "message": message, "errors": [{ "reason": "x" }], "status": "X" } })
        .to_string()
}

/// The path and the decoded query pairs of the `n`th request.
pub(crate) fn sent(transport: &FakeTransport, n: usize) -> (String, Vec<(String, String)>) {
    let url = &transport.sent[n].url;
    let (path, query) = url.split_once('?').unwrap_or((url, ""));
    let pairs = query
        .split('&')
        .filter(|pair| !pair.is_empty())
        .map(|pair| {
            let (key, value) = pair.split_once('=').unwrap();
            (key.to_owned(), decode(value))
        })
        .collect();
    (path.to_owned(), pairs)
}

/// The value of `key` in the `n`th request's query.
pub(crate) fn param(transport: &FakeTransport, n: usize, key: &str) -> Option<String> {
    sent(transport, n)
        .1
        .into_iter()
        .find(|(name, _)| name == key)
        .map(|(_, value)| value)
}

fn decode(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            out.push(u8::from_str_radix(&value[i + 1..i + 3], 16).unwrap());
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).unwrap()
}

/// The user's channel as `channels.list` answers it.
pub(crate) fn channel_item() -> Value {
    json!({
        "id": CH,
        "snippet": {
            "title": "Mesher Demo",
            "customUrl": "@mesherdemo",
            "description": "Tutorials.",
            "country": "US",
            "publishedAt": "2021-03-14T09:26:53Z",
            "thumbnails": { "default": { "url": "https://yt3/d" }, "high": { "url": "https://yt3/h" } }
        },
        "statistics": { "viewCount": "1830554", "subscriberCount": "12400", "hiddenSubscriberCount": false, "videoCount": "87" },
        "contentDetails": { "relatedPlaylists": { "likes": "", "uploads": UP } },
        "status": { "privacyStatus": "public", "madeForKids": false }
    })
}

/// A `channels.list` answer with the user's channel.
pub(crate) fn channels_answer() -> Value {
    json!({ "items": [channel_item()] })
}

/// A video as `videos.list` answers it.
pub(crate) fn video_item(id: &str) -> Value {
    json!({
        "id": id,
        "snippet": {
            "title": format!("Video {id}"),
            "description": "About it.",
            "publishedAt": "2026-12-10T15:00:00Z",
            "channelId": CH,
            "channelTitle": "Mesher Demo",
            "tags": ["agents"],
            "categoryId": "28",
            "defaultAudioLanguage": "en",
            "liveBroadcastContent": "none",
            "thumbnails": { "medium": { "url": format!("https://i.ytimg.com/vi/{id}/m.jpg") } }
        },
        "contentDetails": { "duration": "PT6M41S", "definition": "hd", "caption": "false" },
        "status": {
            "privacyStatus": "public",
            "uploadStatus": "processed",
            "license": "youtube",
            "embeddable": true,
            "publicStatsViewable": true,
            "madeForKids": false
        },
        "statistics": { "viewCount": "15230", "likeCount": "841", "commentCount": 96 }
    })
}

/// A `videos.list` answer with `ids`.
pub(crate) fn videos_answer(ids: &[&str]) -> Value {
    json!({ "items": ids.iter().map(|id| video_item(id)).collect::<Vec<_>>() })
}

#[test]
fn unknown_tools_are_not_found() {
    let answer = call("nope", &json!({}), &mut FakeTransport::default());
    assert_eq!(answer, Err(ConnectorError::NotFound("no tool nope".into())));
}

#[test]
fn off_wasm_nothing_is_sent() {
    let sent = YouTube::call_tool(request("listChannels", &json!({})));
    assert!(
        matches!(&sent, Err(ConnectorError::Upstream(m)) if m.contains("wasm32-wasip2")),
        "{sent:?}"
    );
    assert!(now() > 1_790_000_000, "the clock reads the real time");
}

/// Every tool.
const TOOLS: [&str; 9] = [
    "listChannels",
    "listVideos",
    "updateVideo",
    "listPlaylists",
    "managePlaylist",
    "listComments",
    "manageComments",
    "searchYouTube",
    "queryAnalytics",
];

#[test]
fn ships_its_skill_and_a_complete_manifest() {
    let manifest: Value = serde_json::from_str(MANIFEST).unwrap();
    let allow = &manifest["permissions"]["http"]["allow"];
    assert_eq!(allow[0], DEFAULT_BASE_URL);
    assert_eq!(allow[1], DEFAULT_ANALYTICS_BASE_URL);
    let scheme = &manifest["auth"]["schemes"][0];
    assert_eq!(scheme["type"], "oauth2");
    let scopes: Vec<&str> = scheme["scopes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|scope| scope["name"].as_str().unwrap())
        .collect();
    assert_eq!(
        scopes,
        [
            "https://www.googleapis.com/auth/youtube.readonly",
            "https://www.googleapis.com/auth/youtube.force-ssl",
            "https://www.googleapis.com/auth/yt-analytics.readonly",
        ]
    );
    let instructions = manifest["instructions"].as_str().unwrap();
    assert!(instructions.contains("skill://youtube/youtube/SKILL.md"));
    let skill = YouTube::skills()
        .read("skill://youtube/SKILL.md")
        .expect("the skill");
    let tools = manifest["tools"].as_array().unwrap();
    assert_eq!(tools.len(), TOOLS.len());
    for tool in tools {
        let name = tool["name"].as_str().unwrap();
        assert!(TOOLS.contains(&name), "{name}");
        assert!(name.parse::<Tool>().is_ok(), "{name}");
        assert!(tool["inputSchema"]["examples"].is_array(), "{name}");
        assert!(tool["outputSchema"]["examples"].is_array(), "{name}");
        assert!(skill.contains(&format!("## {name}")), "{name}");
    }
}

#[test]
fn a_body_that_does_not_fit_the_tool_is_refused() {
    for tool in TOOLS {
        let message = invalid_of(call(
            tool,
            &json!({ "bogus": 1 }),
            &mut FakeTransport::default(),
        ));
        assert!(message.contains("bogus"), "{tool}: {message}");
    }
}

#[test]
fn a_refusal_quotes_youtube_and_a_broken_answer_fails_the_call() {
    let message = "The request cannot be completed because you have exceeded your quota.";
    let mut transport = FakeTransport::answering([(403, refusal(403, message).as_str())]);
    let answer = call("listChannels", &json!({}), &mut transport).unwrap();
    assert_eq!(
        error_of(&answer),
        format!("YouTube answered 403: {message}")
    );
    let mut transport = FakeTransport::answering([(200, "not json")]);
    let failed = call("listChannels", &json!({}), &mut transport);
    assert!(
        matches!(&failed, Err(ConnectorError::Upstream(m)) if m.starts_with("YouTube sent an answer that could not be read")),
        "{failed:?}"
    );
}

#[test]
fn requests_go_to_the_base_urls_and_accept_json() {
    let settings = FakeSettings::new([
        ("base_url", "https://proxy.test/"),
        ("analytics_base_url", "https://analytics.test"),
    ]);
    let mut transport = FakeTransport::answering([(200, "{}"), (200, "{}")]);
    call_with("listChannels", &json!({}), &mut transport, &settings).unwrap();
    assert!(
        transport.sent[0]
            .url
            .starts_with("https://proxy.test/youtube/v3/channels?part="),
        "{}",
        transport.sent[0].url
    );
    assert_eq!(transport.sent[0].method, Method::Get);
    assert_eq!(transport.header(0, "accept"), Some("application/json"));
    call_with("queryAnalytics", &json!({}), &mut transport, &settings).unwrap();
    assert!(
        transport.sent[1]
            .url
            .starts_with("https://analytics.test/v2/reports?ids=channel%3D%3DMINE"),
        "{}",
        transport.sent[1].url
    );
}

/// Working scenarios of every tool: its input and the answers it gets, in
/// order (writes that answer with no body get `{}`, so a failure that
/// skips a request leaves readable answers for the rest).
fn scenarios() -> Vec<(&'static str, Value, Vec<Value>)> {
    let channels = channels_answer();
    let videos = videos_answer(&[V1]);
    let items = json!({ "items": [{ "id": "item1", "contentDetails": { "videoId": V1 } }] });
    let playlists =
        json!({ "items": [{ "id": PL, "snippet": { "title": "T", "description": "D" } }] });
    let thread = json!({ "items": [{ "id": "th1", "snippet": { "topLevelComment": { "id": "th1", "snippet": {} } } }] });
    let comment = json!({ "id": "c1", "snippet": { "textDisplay": "hi" } });
    let report =
        json!({ "columnHeaders": [{ "name": "video" }, { "name": "views" }], "rows": [[V1, 3]] });
    let search = json!({ "items": [{ "id": { "kind": "youtube#video", "videoId": V1 } }] });
    vec![
        (
            "listChannels",
            json!({ "channel": "@mesherdemo" }),
            vec![channels.clone()],
        ),
        (
            "listVideos",
            json!({}),
            vec![channels.clone(), items.clone(), videos.clone()],
        ),
        (
            "updateVideo",
            json!({ "video": V1, "title": "New" }),
            vec![videos.clone(), video_item(V1)],
        ),
        (
            "listVideos",
            json!({ "videos": [V1] }),
            vec![videos.clone()],
        ),
        (
            "managePlaylist",
            json!({ "playlist": PL, "delete": true }),
            vec![json!({})],
        ),
        (
            "listPlaylists",
            json!({ "playlist": PL }),
            vec![playlists.clone(), items.clone()],
        ),
        (
            "listPlaylists",
            json!({ "channel": "@mesherdemo" }),
            vec![channels.clone(), playlists.clone()],
        ),
        (
            "managePlaylist",
            json!({ "playlist": PL, "update": { "title": "New" }, "addVideos": [V2], "removeVideos": [V1] }),
            vec![
                playlists.clone(),
                json!({}),
                json!({}),
                items,
                json!({}),
                playlists.clone(),
            ],
        ),
        (
            "managePlaylist",
            json!({ "create": { "title": "New" } }),
            vec![json!({ "id": "PLnew" }), playlists],
        ),
        (
            "listComments",
            json!({}),
            vec![channels.clone(), thread.clone()],
        ),
        (
            "listComments",
            json!({ "thread": "th1" }),
            vec![thread, json!({ "items": [comment] })],
        ),
        comments_scenario(),
        (
            "searchYouTube",
            json!({ "query": "agents", "channel": "@mesherdemo" }),
            vec![channels, search, videos.clone()],
        ),
        (
            "queryAnalytics",
            json!({ "dimensions": ["video"] }),
            vec![report, videos],
        ),
    ]
}

/// The `manageComments` scenario: every action once.
fn comments_scenario() -> (&'static str, Value, Vec<Value>) {
    let comment = json!({ "id": "c1", "snippet": { "textDisplay": "hi" } });
    (
        "manageComments",
        json!({ "actions": [
            { "action": "reply", "commentId": "th1", "text": "Thanks" },
            { "action": "comment", "video": V1, "text": "Pinned note" },
            { "action": "edit", "commentId": "c1", "text": "Edited" },
            { "action": "delete", "commentId": "c1" },
            { "action": "hold", "commentIds": ["c2"] },
            { "action": "publish", "commentIds": ["c3"] },
            { "action": "reject", "commentIds": ["c4"] },
        ] }),
        vec![
            comment.clone(),
            json!({ "snippet": { "topLevelComment": comment.clone() } }),
            comment,
            json!({}),
            json!({}),
            json!({}),
            json!({}),
        ],
    )
}

/// The answers of a scenario with `failure` at `step`, the rest after it
/// for a tool that goes on.
fn failing_at(
    answers: &[String],
    step: usize,
    failure: Result<Response, HttpError>,
) -> FakeTransport {
    let ok = |a: &String| Ok(response(200, a));
    let mut replies: Vec<_> = answers[..step].iter().map(ok).collect();
    replies.push(failure);
    replies.extend(answers[step + 1..].iter().map(ok));
    FakeTransport::new(replies)
}

#[test]
fn every_tool_works_and_a_failure_at_any_step_stops_it_or_is_reported() {
    let refused = refusal(500, "Backend Error");
    for (tool, body, answers) in scenarios() {
        ok(tool, &body, &answers);
        let answers = texts(&answers);
        for step in 0..answers.len() {
            let failure = Ok(response(500, &refused));
            let answer = call(tool, &body, &mut failing_at(&answers, step, failure)).unwrap();
            assert!(
                answer.content.contains("Backend Error"),
                "{tool} step {step}: {answer:?}"
            );
            let lost = Err(HttpError::Transport("reset".into()));
            assert!(
                call(tool, &body, &mut failing_at(&answers, step, lost)).is_err(),
                "{tool} step {step}"
            );
        }
    }
}
