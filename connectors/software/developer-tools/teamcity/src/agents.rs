// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! Build agents: who is connected, busy or idle, the queue's length, and
//! enabling, disabling or authorizing an agent.

use mesher_connectors_kit::{Failure, Transport, encode};
use mesher_sdk::http::Method;
use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::{Client, Id, bounded, invalid, list, more, optional, put, time_of, value};

/// The fields of an agent.
const AGENT_FIELDS: &str = "id,name,connected,enabled,authorized,ip,version,pool(id,name),\
    build(id,number,buildTypeId,branchName,percentageComplete,webUrl),\
    enabledInfo(comment(text,timestamp,user(username,name))),webUrl";

/// `listAgents` input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct ListAgents {
    search: Option<String>,
    pool: Option<String>,
    connected: Option<bool>,
    enabled: Option<bool>,
    authorized: Option<bool>,
    limit: Option<usize>,
}

/// The build agents with what each is running, counts by state, and how
/// many builds wait in the queue.
///
/// # Errors
///
/// [`Failure::Connector`] for a bad limit, and as [`Client::get`].
pub(crate) fn list_agents(
    client: &mut Client<'_, impl Transport>,
    input: &ListAgents,
) -> Result<Map<String, Value>, Failure> {
    let limit = bounded("limit", input.limit, 100, 1000)?;
    let mut parts = vec![format!(
        "authorized:{}",
        input
            .authorized
            .map_or("any".to_owned(), |flag| flag.to_string())
    )];
    if let Some(connected) = input.connected {
        parts.push(format!("connected:{connected}"));
    }
    if let Some(enabled) = input.enabled {
        parts.push(format!("enabled:{enabled}"));
    }
    if let Some(pool) = optional(input.pool.as_ref()) {
        let by = if pool.bytes().all(|byte| byte.is_ascii_digit()) {
            "id"
        } else {
            "name"
        };
        parts.push(format!("pool:({by}:{})", value(&pool)));
    }
    parts.push(format!("count:{limit}"));
    let answer = client.get(
        "app/rest/agents",
        &vec![
            ("locator", parts.join(",")),
            ("fields", format!("count,nextHref,agent({AGENT_FIELDS})")),
        ],
    )?;
    let queue = client.get("app/rest/buildQueue", &vec![("fields", "count".to_owned())])?;
    let search = optional(input.search.as_ref()).map(|text| text.to_lowercase());
    let agents: Vec<Map<String, Value>> = list(&answer["agent"])
        .iter()
        .filter(|item| {
            search.as_deref().is_none_or(|search| {
                item["name"]
                    .as_str()
                    .is_some_and(|name| name.to_lowercase().contains(search))
            })
        })
        .map(agent)
        .collect();
    let counts = summary(&agents);
    let mut out = Map::new();
    out.insert("summary".into(), counts);
    out.insert(
        "queuedBuilds".into(),
        json!(queue["count"].as_u64().unwrap_or_default()),
    );
    out.insert("more".into(), json!(more(&answer)));
    out.insert(
        "agents".into(),
        Value::Array(agents.into_iter().map(Value::Object).collect()),
    );
    Ok(out)
}

/// How many `agents` are in each state.
fn summary(agents: &[Map<String, Value>]) -> Value {
    let count = |check: &dyn Fn(&Map<String, Value>) -> bool| {
        agents.iter().filter(|agent| check(agent)).count()
    };
    let flag = |agent: &Map<String, Value>, key: &str| agent.get(key) == Some(&json!(true));
    json!({
        "total": agents.len(),
        "connected": count(&|agent| flag(agent, "connected")),
        "disconnected": count(&|agent| !flag(agent, "connected")),
        "enabled": count(&|agent| flag(agent, "enabled")),
        "disabled": count(&|agent| !flag(agent, "enabled")),
        "unauthorized": count(&|agent| !flag(agent, "authorized")),
        "busy": count(&|agent| agent.contains_key("build")),
        "idle": count(&|agent| {
            ["connected", "enabled", "authorized"].iter().all(|key| flag(agent, key))
                && !agent.contains_key("build")
        }),
    })
}

/// An agent as the tools show it.
fn agent(item: &Value) -> Map<String, Value> {
    let mut out = Map::new();
    put(&mut out, "id", item["id"].clone());
    put(&mut out, "name", item["name"].clone());
    for key in ["connected", "enabled", "authorized"] {
        out.insert(key.into(), json!(item[key].as_bool().unwrap_or_default()));
    }
    put(&mut out, "pool", item["pool"]["name"].clone());
    put(&mut out, "ip", item["ip"].clone());
    put(&mut out, "version", item["version"].clone());
    let running = &item["build"];
    if running.is_object() {
        let mut build = Map::new();
        put(&mut build, "id", running["id"].clone());
        put(&mut build, "number", running["number"].clone());
        put(
            &mut build,
            "configurationId",
            running["buildTypeId"].clone(),
        );
        put(&mut build, "branch", running["branchName"].clone());
        put(
            &mut build,
            "percentComplete",
            running["percentageComplete"].clone(),
        );
        put(&mut build, "webUrl", running["webUrl"].clone());
        out.insert("build".into(), Value::Object(build));
    }
    let comment = &item["enabledInfo"]["comment"];
    if let Some(text) = comment["text"].as_str() {
        let mut note = Map::new();
        note.insert("text".into(), json!(text));
        put(&mut note, "by", comment["user"]["username"].clone());
        put(&mut note, "at", time_of(&comment["timestamp"]));
        out.insert("enabledComment".into(), Value::Object(note));
    }
    put(&mut out, "webUrl", item["webUrl"].clone());
    out
}

/// `updateAgent` input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct UpdateAgent {
    agent_id: Option<Id>,
    name: Option<String>,
    enabled: Option<bool>,
    authorized: Option<bool>,
    comment: Option<String>,
}

/// Enables or disables an agent, authorizes or unauthorizes it, then
/// reads it back.
///
/// # Errors
///
/// [`Failure::Connector`] when the input names no agent or no change, and
/// as [`Client::write`] and [`Client::get`].
pub(crate) fn update_agent(
    client: &mut Client<'_, impl Transport>,
    input: &UpdateAgent,
) -> Result<Map<String, Value>, Failure> {
    let locator = match (&input.agent_id, optional(input.name.as_ref())) {
        (Some(id), _) => format!("id:{}", id.digits("agentId")?),
        (None, Some(name)) => format!("name:{}", value(&name)),
        (None, None) => {
            return Err(invalid("give agentId or name (listAgents lists them)"));
        }
    };
    if input.enabled.is_none() && input.authorized.is_none() {
        return Err(invalid(
            "nothing to change: give enabled, authorized or both",
        ));
    }
    let path = format!("app/rest/agents/{}", encode(&locator));
    let comment = optional(input.comment.as_ref());
    for (field, status) in [
        ("enabledInfo", input.enabled),
        ("authorizedInfo", input.authorized),
    ] {
        let Some(status) = status else { continue };
        let mut body = Map::new();
        body.insert("status".into(), json!(status));
        if let Some(text) = &comment {
            body.insert("comment".into(), json!({ "text": text }));
        }
        client.write(
            Method::Put,
            &format!("{path}/{field}"),
            &Value::Object(body),
        )?;
    }
    let item = client.get(&path, &vec![("fields", AGENT_FIELDS.to_owned())])?;
    let mut out = Map::new();
    out.insert("agent".into(), Value::Object(agent(&item)));
    Ok(out)
}
