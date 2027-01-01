// Copyright 2027 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! `getRecording`: what a recorded browser did, tab by tab: the pages it
//! visited and the requests it made.

use mesher_connectors_kit::{Failure, structured, with_query};
use mesher_sdk::ToolResponse;
use mesher_sdk::http::Method;
use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::sessions::target_id;
use crate::{Api, decode, invalid, list, put, uuid, within};

/// The kind of rrweb event that says which page a tab shows.
const META_EVENT: u64 = 4;

/// `getRecording`'s input.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct GetRecording {
    session_id: String,
    #[serde(default)]
    requests: bool,
    target_id: Option<String>,
    #[serde(default)]
    failed_only: bool,
    limit: Option<u64>,
}

/// Answers what a recorded browser did.
pub(crate) fn get(api: &mut Api<'_>, ask: &GetRecording) -> Result<ToolResponse, Failure> {
    let id = uuid("sessionId", &ask.session_id)?;
    let target = target_id(ask.target_id.as_deref())?;
    let limit = within("limit", ask.limit.unwrap_or(100), 1, 1000)?;
    if !ask.requests && (target.is_some() || ask.failed_only || ask.limit.is_some()) {
        return Err(invalid(
            "targetId, failedOnly and limit choose requests: set requests: true too",
        ));
    }
    let answer = api.get(&format!("/recording/{id}"))?;
    let recording = &answer["result"];
    let nothing = Map::new();
    let events = recording["events"].as_object().unwrap_or(&nothing);
    let tabs: Vec<Value> = events
        .iter()
        .map(|(target, events)| json!({ "targetId": target, "pages": pages(list(events)) }))
        .collect();
    let mut out = Map::new();
    put(&mut out, "sessionId", id);
    put(&mut out, "durationMs", recording["duration"].clone());
    out.insert("tabs".into(), Value::Array(tabs));
    let target = target.or_else(|| events.keys().next().map(String::as_str));
    if let (true, Some(target)) = (ask.requests, target) {
        let path = with_query(
            &format!("/recording/{id}/network"),
            [
                ("target", Some(target.to_owned())),
                ("format", Some("har".to_owned())),
            ],
        );
        put(&mut out, "requestsTargetId", target);
        match api.exchange(Method::Get, &path, None)? {
            Ok(response) => {
                let har = decode(&response)?;
                let requests: Vec<Value> = list(&har["log"]["entries"])
                    .iter()
                    .filter(|entry| !ask.failed_only || failed(entry))
                    .map(request)
                    .collect();
                put(&mut out, "requestCount", requests.len());
                let shown = requests
                    .into_iter()
                    .take(usize::try_from(limit).unwrap_or(usize::MAX));
                out.insert("requests".into(), shown.collect());
            }
            Err(text) => put(&mut out, "requestsError", text),
        }
    }
    structured(&Value::Object(out))
}

/// The addresses a tab went through, in order.
fn pages(events: &[Value]) -> Vec<&str> {
    let mut pages: Vec<&str> = events
        .iter()
        .filter(|event| event["type"] == META_EVENT)
        .filter_map(|event| event["data"]["href"].as_str())
        .collect();
    pages.dedup();
    pages
}

/// Whether a HAR entry's request got no answer or an error.
fn failed(entry: &Value) -> bool {
    let status = entry["response"]["status"].as_u64().unwrap_or(0);
    status == 0 || status >= 400
}

/// A HAR entry's request in short.
fn request(entry: &Value) -> Value {
    let mut out = Map::new();
    put(&mut out, "method", entry["request"]["method"].clone());
    put(&mut out, "url", entry["request"]["url"].clone());
    put(&mut out, "status", entry["response"]["status"].clone());
    let content = &entry["response"]["content"];
    put(&mut out, "mimeType", content["mimeType"].clone());
    put(&mut out, "bytes", content["size"].clone());
    put(&mut out, "ms", entry["time"].clone());
    put(&mut out, "startedAt", entry["startedDateTime"].clone());
    Value::Object(out)
}
