// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! Zendesk Talk: today's stats (the queue now, the account's calls, the
//! agents') and the call records changed since a time.

use mesher_connectors_kit::structured;
use mesher_connectors_kit::time::parse_time;
use mesher_sdk::ToolResponse;
use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::{Api, Failure, Query, camel, invalid, iso, joined, list, one_of};

/// Where Talk's stats are.
const STATS: &str = "/channels/voice/stats";

/// How a call can end.
const OUTCOMES: [&str; 7] = [
    "completed",
    "abandoned_in_queue",
    "abandoned_in_ivr",
    "abandoned_in_voicemail",
    "abandoned_on_hold",
    "pending_voicemail",
    "failed",
];

/// Call directions.
const DIRECTIONS: [&str; 2] = ["inbound", "outbound"];

/// getTalkStats' input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct Stats {
    #[serde(default)]
    agents: bool,
    phone_number_ids: Option<Vec<u64>>,
    group_ids: Option<Vec<u64>>,
}

/// Today's Talk stats.
///
/// # Errors
///
/// [`Failure`] when the input is refused or a request fails.
pub(crate) fn stats(api: &mut Api<'_>, input: &Stats) -> Result<ToolResponse, Failure> {
    for ids in [&input.phone_number_ids, &input.group_ids]
        .into_iter()
        .flatten()
    {
        if ids.is_empty() || ids.len() > 100 {
            return Err(invalid("phoneNumberIds and groupIds take 1 to 100 ids"));
        }
    }
    if input.group_ids.is_some() && !input.agents {
        return Err(invalid(
            "groupIds filters the agents' activity: give agents: true with it",
        ));
    }
    let phones = || {
        Query::default().raw(
            "phone_number_ids",
            input.phone_number_ids.as_deref().map(joined),
        )
    };
    let queue = api.get(&phones().on(&format!("{STATS}/current_queue_activity")))?;
    let account = api.get(&phones().on(&format!("{STATS}/account_overview")))?;
    let agents = api.get(&format!("{STATS}/agents_overview"))?;
    let mut out = Map::new();
    out.insert("queue".into(), camel(&queue["current_queue_activity"]));
    out.insert("account".into(), camel(&account["account_overview"]));
    out.insert("agents".into(), camel(&agents["agents_overview"]));
    if input.agents {
        let path = Query::default()
            .raw("group_ids", input.group_ids.as_deref().map(joined))
            .on(&format!("{STATS}/agents_activity"));
        let activity = api.get(&path)?;
        let each: Vec<Value> = list(activity.get("agents_activity"))
            .iter()
            .map(camel)
            .collect();
        out.insert("agentActivity".into(), Value::Array(each));
    }
    structured(&Value::Object(out))
}

/// findCalls' input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct Calls {
    since: String,
    direction: Option<String>,
    completion_status: Option<String>,
    agent_id: Option<u64>,
    ticket_id: Option<u64>,
    limit: Option<u64>,
}

/// The calls created or changed since a time, filtered.
///
/// # Errors
///
/// [`Failure`] when the input is refused or the request fails.
pub(crate) fn calls(api: &mut Api<'_>, input: &Calls) -> Result<ToolResponse, Failure> {
    let Some(start) = parse_time(input.since.trim()) else {
        return Err(invalid(format!(
            "since {:?} is not a date (2026-12-18), an ISO 8601 date-time or Unix seconds",
            input.since
        )));
    };
    let direction = one_of("direction", input.direction.as_ref(), &DIRECTIONS)?;
    let outcome = one_of(
        "completionStatus",
        input.completion_status.as_ref(),
        &OUTCOMES,
    )?;
    let limit = input.limit.unwrap_or(100);
    if !(1..=1000).contains(&limit) {
        return Err(invalid("limit must be 1 to 1000"));
    }
    let answer = api.get(&format!(
        "{STATS}/incremental/calls?start_time={}",
        start.max(0)
    ))?;
    let wanted = |call: &&Value| {
        direction.is_none_or(|direction| call["direction"] == direction)
            && outcome.is_none_or(|outcome| call["completion_status"] == outcome)
            && input.agent_id.is_none_or(|agent| call["agent_id"] == agent)
            && input
                .ticket_id
                .is_none_or(|ticket| call["ticket_id"] == ticket)
    };
    let matched: Vec<&Value> = list(answer.get("calls")).iter().filter(wanted).collect();
    let cap = usize::try_from(limit).unwrap_or(usize::MAX);
    let truncated = matched.len() > cap;
    let next = match matched.get(cap) {
        Some(first_left) => first_left["updated_at"].clone(),
        None => Value::from(iso(answer["end_time"].as_i64().unwrap_or(start))),
    };
    let calls: Vec<Value> = matched.iter().take(cap).map(|call| camel(call)).collect();
    structured(&json!({ "calls": calls, "nextSince": next, "truncated": truncated }))
}
