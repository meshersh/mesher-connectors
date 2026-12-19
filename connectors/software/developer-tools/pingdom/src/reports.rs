// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! How checks did: a period's uptime, outages and response times for
//! either kind of check (`summary.*`, `tms/check/{id}/report/*`), an uptime
//! check's raw test results (`results`), and the alerts sent (`actions`).

use mesher_connectors_kit::time::{DAY, parse_time};
use mesher_connectors_kit::{Failure, Transport, structured};
use mesher_sdk::ToolResponse;
use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::checks::Kind;
use crate::{
    Client, Query, boolean, bounded, int, invalid, iso, iso_of, joined, list, next_offset, period,
    put,
};

/// `getCheckReport`'s input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct GetCheckReport {
    check_id: u64,
    kind: Option<Kind>,
    from: Option<String>,
    to: Option<String>,
    resolution: Option<String>,
    include_intervals: Option<bool>,
}

/// The interval sizes a report can have.
const RESOLUTIONS: [&str; 3] = ["hour", "day", "week"];

/// A period's uptime, downtime, outages and response times for one check
/// of either kind, with a series of intervals.
pub(crate) fn get_check_report(
    client: &mut Client<'_, impl Transport>,
    args: &GetCheckReport,
    now: i64,
) -> Result<ToolResponse, Failure> {
    let (from, to) = period(args.from.as_deref(), args.to.as_deref(), now, 7 * DAY)?;
    let resolution = match args.resolution.as_deref() {
        Some(given) if RESOLUTIONS.contains(&given) => given,
        Some(given) => {
            return Err(invalid(format!(
                "resolution {given:?} is not one of hour, day, week"
            )));
        }
        None if to - from <= 2 * DAY => "hour",
        None if to - from <= 60 * DAY => "day",
        None => "week",
    };
    let kind = args.kind.unwrap_or_default();
    let id = args.check_id;
    let mut report = match kind {
        Kind::Uptime => uptime_report(client, id, from, to, resolution)?,
        Kind::Transaction => transaction_report(client, id, from, to, resolution)?,
    };
    if !args.include_intervals.unwrap_or(true) {
        report.remove("intervals");
    }
    structured(&Value::Object(report))
}

/// The start of a report: which check, the period and its resolution.
fn head(id: u64, kind: Kind, from: i64, to: i64, resolution: &str) -> Map<String, Value> {
    let mut out = Map::new();
    out.insert("checkId".into(), json!(id));
    out.insert("kind".into(), json!(kind.as_str()));
    out.insert("from".into(), json!(iso(from)));
    out.insert("to".into(), json!(iso(to)));
    out.insert("resolution".into(), json!(resolution));
    out
}

/// Seconds up, down and unknown, as a report shows them with the uptime
/// percentage (of the time known).
fn totals(out: &mut Map<String, Value>, up: i64, down: i64, unknown: i64) {
    let known = up + down;
    let percent = (known > 0).then(|| {
        #[expect(clippy::cast_precision_loss, reason = "seconds in a report")]
        let share = up as f64 * 100.0 / known as f64;
        (share * 1000.0).round() / 1000.0
    });
    put(out, "uptimePercent", percent.map(|p| json!(p)));
    out.insert("upSeconds".into(), json!(up));
    out.insert("downSeconds".into(), json!(down));
    out.insert("unknownSeconds".into(), json!(unknown));
}

/// An uptime check's report: `summary.average` (with uptime),
/// `summary.outage` and `summary.performance`.
fn uptime_report(
    client: &mut Client<'_, impl Transport>,
    id: u64,
    from: i64,
    to: i64,
    resolution: &str,
) -> Result<Map<String, Value>, Failure> {
    let span: Query = vec![("from", from.to_string()), ("to", to.to_string())];
    let mut average = span.clone();
    average.push(("includeuptime", "true".to_owned()));
    let average = client.get(&format!("summary.average/{id}"), &average)?;
    let outage = client.get(&format!("summary.outage/{id}"), &span)?;
    let mut performance = span;
    performance.push(("resolution", resolution.to_owned()));
    performance.push(("includeuptime", "true".to_owned()));
    let performance = client.get(&format!("summary.performance/{id}"), &performance)?;

    let mut out = head(id, Kind::Uptime, from, to, resolution);
    let status = &average["summary"]["status"];
    totals(
        &mut out,
        int(&status["totalup"]).unwrap_or(0),
        int(&status["totaldown"]).unwrap_or(0),
        int(&status["totalunknown"]).unwrap_or(0),
    );
    put(
        &mut out,
        "averageResponseMs",
        int(&average["summary"]["responsetime"]["avgresponse"]).map(|ms| json!(ms)),
    );
    let outages: Vec<Value> = list(&outage["summary"]["states"])
        .iter()
        .filter(|state| state["status"] == "down")
        .map(|state| {
            let start = int(&state["timefrom"]).unwrap_or(0);
            let end = int(&state["timeto"]).unwrap_or(start);
            json!({ "from": iso(start), "to": iso(end), "durationSeconds": end - start })
        })
        .collect();
    out.insert("outageCount".into(), json!(outages.len()));
    out.insert("outages".into(), Value::Array(outages));
    let summary = &performance["summary"];
    let rows = ["hours", "days", "weeks"]
        .iter()
        .find_map(|key| summary.get(*key).and_then(Value::as_array))
        .map_or(&[][..], Vec::as_slice);
    let intervals: Vec<Value> = rows
        .iter()
        .map(|row| {
            let mut interval = Map::new();
            put(&mut interval, "start", iso_of(&row["starttime"]));
            for (key, name) in [
                ("avgresponse", "averageResponseMs"),
                ("uptime", "upSeconds"),
                ("downtime", "downSeconds"),
                ("unmonitored", "unmonitoredSeconds"),
            ] {
                put(&mut interval, name, row.get(key).cloned());
            }
            Value::Object(interval)
        })
        .collect();
    out.insert("intervals".into(), Value::Array(intervals));
    Ok(out)
}

/// A transaction check's report: `report/status` and `report/performance`
/// (with uptime), whose times are RFC 3339.
fn transaction_report(
    client: &mut Client<'_, impl Transport>,
    id: u64,
    from: i64,
    to: i64,
    resolution: &str,
) -> Result<Map<String, Value>, Failure> {
    let span: Query = vec![("from", iso(from)), ("to", iso(to))];
    let status = client.get(&format!("tms/check/{id}/report/status"), &span)?;
    let mut performance = span;
    performance.push(("resolution", resolution.to_owned()));
    performance.push(("include_uptime", "true".to_owned()));
    let performance = client.get(&format!("tms/check/{id}/report/performance"), &performance)?;

    let mut out = head(id, Kind::Transaction, from, to, resolution);
    let report = &status["report"];
    put(&mut out, "name", report.get("name").cloned());
    let (mut up, mut down, mut unknown) = (0, 0, 0);
    let mut outages = Vec::new();
    for state in list(&report["states"]) {
        let start = state["from"].as_str().and_then(parse_time).unwrap_or(from);
        let end = state["to"].as_str().and_then(parse_time).unwrap_or(to);
        let seconds = end - start;
        match state["status"].as_str() {
            Some("up") => up += seconds,
            Some("down") => {
                down += seconds;
                let mut outage = Map::new();
                outage.insert("from".into(), json!(iso(start)));
                outage.insert("to".into(), json!(iso(end)));
                outage.insert("durationSeconds".into(), json!(seconds));
                put(
                    &mut outage,
                    "errorInStep",
                    state.get("error_in_step").cloned(),
                );
                put(&mut outage, "message", state.get("message").cloned());
                outages.push(Value::Object(outage));
            }
            _ => unknown += seconds,
        }
    }
    totals(&mut out, up, down, unknown);
    let rows = list(&performance["report"]["intervals"]);
    let responses: Vec<i64> = rows
        .iter()
        .filter_map(|row| int(&row["average_response"]))
        .filter(|ms| *ms > 0)
        .collect();
    let count = i64::try_from(responses.len()).unwrap_or(i64::MAX);
    put(
        &mut out,
        "averageResponseMs",
        (count > 0).then(|| json!(responses.iter().sum::<i64>() / count)),
    );
    out.insert("outageCount".into(), json!(outages.len()));
    out.insert("outages".into(), Value::Array(outages));
    let intervals: Vec<Value> = rows
        .iter()
        .map(|row| {
            let mut interval = Map::new();
            put(
                &mut interval,
                "start",
                row["from"]
                    .as_str()
                    .and_then(parse_time)
                    .map(|t| json!(iso(t))),
            );
            for (key, name) in [
                ("average_response", "averageResponseMs"),
                ("uptime", "upSeconds"),
                ("downtime", "downSeconds"),
                ("unmonitored", "unmonitoredSeconds"),
            ] {
                put(&mut interval, name, row.get(key).cloned());
            }
            Value::Object(interval)
        })
        .collect();
    out.insert("intervals".into(), Value::Array(intervals));
    Ok(out)
}

/// `getCheckResults`' input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct GetCheckResults {
    check_id: u64,
    from: Option<String>,
    to: Option<String>,
    status: Option<Vec<String>>,
    probe_ids: Option<Vec<u64>>,
    limit: Option<u32>,
    offset: Option<u32>,
}

/// The statuses a test result can have.
const RESULT_STATUSES: [&str; 4] = ["up", "down", "unconfirmed", "unknown"];

/// An uptime check's raw test results, newest first, with where each probe
/// is.
pub(crate) fn get_check_results(
    client: &mut Client<'_, impl Transport>,
    args: &GetCheckResults,
    now: i64,
) -> Result<ToolResponse, Failure> {
    let (from, to) = period(args.from.as_deref(), args.to.as_deref(), now, DAY)?;
    let limit = bounded("limit", args.limit, 100, 1, 1000)?;
    let offset = bounded("offset", args.offset, 0, 0, 43_200)?;
    let mut query: Query = vec![
        ("from", from.to_string()),
        ("to", to.to_string()),
        ("limit", limit.to_string()),
        ("offset", offset.to_string()),
    ];
    if let Some(statuses) = args.status.as_ref().filter(|s| !s.is_empty()) {
        if let Some(bad) = statuses
            .iter()
            .find(|s| !RESULT_STATUSES.contains(&s.as_str()))
        {
            return Err(invalid(format!(
                "status {bad:?} is not one of {}",
                RESULT_STATUSES.join(", ")
            )));
        }
        query.push(("status", statuses.join(",")));
    }
    if let Some(probes) = args.probe_ids.as_ref().filter(|p| !p.is_empty()) {
        query.push(("probes", joined(probes)));
    }
    let body = client.get(&format!("results/{}", args.check_id), &query)?;
    let probes = client.get("probes", &Query::new())?;
    let names: Map<String, Value> = list(&probes["probes"])
        .iter()
        .map(|probe| (probe["id"].to_string(), probe["name"].clone()))
        .collect();
    let results: Vec<Value> = list(&body["results"])
        .iter()
        .map(|result| {
            let mut out = Map::new();
            put(&mut out, "time", iso_of(&result["time"]));
            put(&mut out, "status", result.get("status").cloned());
            put(&mut out, "responseMs", result.get("responsetime").cloned());
            put(&mut out, "probeId", result.get("probeid").cloned());
            put(
                &mut out,
                "probe",
                names.get(&result["probeid"].to_string()).cloned(),
            );
            put(&mut out, "statusDesc", result.get("statusdesc").cloned());
            put(
                &mut out,
                "statusDescLong",
                result.get("statusdesclong").cloned(),
            );
            Value::Object(out)
        })
        .collect();
    let next = next_offset(offset, limit, results.len());
    let mut out = Map::new();
    out.insert("checkId".into(), json!(args.check_id));
    out.insert("from".into(), json!(iso(from)));
    out.insert("to".into(), json!(iso(to)));
    out.insert("count".into(), json!(results.len()));
    out.insert("results".into(), Value::Array(results));
    put(&mut out, "nextOffset", next.map(|n| json!(n)));
    structured(&Value::Object(out))
}

/// `listAlerts`' input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct ListAlerts {
    from: Option<String>,
    to: Option<String>,
    check_ids: Option<Vec<u64>>,
    status: Option<Vec<String>>,
    via: Option<Vec<String>>,
    limit: Option<u32>,
    offset: Option<u32>,
}

/// What became of an alert.
const ALERT_STATUSES: [&str; 5] = ["sent", "delivered", "error", "notdelivered", "nocredits"];

/// How an alert went out (`apns` is iPhone, `agcm` Android).
const ALERT_MEDIUMS: [&str; 5] = ["email", "sms", "twitter", "apns", "agcm"];

/// The alerts Pingdom sent in a period, newest first, with the name of
/// each check.
pub(crate) fn list_alerts(
    client: &mut Client<'_, impl Transport>,
    args: &ListAlerts,
    now: i64,
) -> Result<ToolResponse, Failure> {
    let (from, to) = period(args.from.as_deref(), args.to.as_deref(), now, 7 * DAY)?;
    let limit = bounded("limit", args.limit, 100, 1, 1000)?;
    let offset = args.offset.unwrap_or(0);
    let mut query: Query = vec![
        ("from", from.to_string()),
        ("to", to.to_string()),
        ("limit", limit.to_string()),
        ("offset", offset.to_string()),
    ];
    if let Some(ids) = args.check_ids.as_ref().filter(|ids| !ids.is_empty()) {
        query.push(("checkids", joined(ids)));
    }
    for (field, key, given, allowed) in [
        ("status", "status", &args.status, &ALERT_STATUSES),
        ("via", "via", &args.via, &ALERT_MEDIUMS),
    ] {
        let Some(given) = given.as_ref().filter(|g| !g.is_empty()) else {
            continue;
        };
        if let Some(bad) = given.iter().find(|g| !allowed.contains(&g.as_str())) {
            return Err(invalid(format!(
                "{field} {bad:?} is not one of {}",
                allowed.join(", ")
            )));
        }
        query.push((key, given.join(",")));
    }
    let body = client.get("actions", &query)?;
    let checks = client.get("checks", &Query::new())?;
    let names: Map<String, Value> = list(&checks["checks"])
        .iter()
        .filter_map(|check| int(&check["id"]).map(|id| (id.to_string(), check["name"].clone())))
        .collect();
    let alerts: Vec<Value> = list(&body["actions"]["alerts"])
        .iter()
        .map(|alert| {
            let check = int(&alert["checkid"]);
            let mut out = Map::new();
            put(&mut out, "time", iso_of(&alert["time"]));
            put(&mut out, "checkId", check.map(|id| json!(id)));
            put(
                &mut out,
                "check",
                check.and_then(|id| names.get(&id.to_string()).cloned()),
            );
            put(&mut out, "user", alert.get("username").cloned());
            put(
                &mut out,
                "userId",
                int(&alert["userid"]).map(|id| json!(id)),
            );
            put(&mut out, "via", alert.get("via").cloned());
            put(&mut out, "status", alert.get("status").cloned());
            put(&mut out, "message", alert.get("messageshort").cloned());
            put(&mut out, "messageFull", alert.get("messagefull").cloned());
            put(&mut out, "sentTo", alert.get("sentto").cloned());
            put(
                &mut out,
                "charged",
                boolean(&alert["charged"]).map(|c| json!(c)),
            );
            Value::Object(out)
        })
        .collect();
    let next = next_offset(offset, limit, alerts.len());
    let mut out = Map::new();
    out.insert("from".into(), json!(iso(from)));
    out.insert("to".into(), json!(iso(to)));
    out.insert("count".into(), json!(alerts.len()));
    out.insert("alerts".into(), Value::Array(alerts));
    put(&mut out, "nextOffset", next.map(|n| json!(n)));
    structured(&Value::Object(out))
}
