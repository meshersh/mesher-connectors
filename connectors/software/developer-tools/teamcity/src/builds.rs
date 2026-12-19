// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! Builds: list them, open one with what failed and why, start one, and
//! cancel a queued or running one.

use mesher_connectors_kit::{Failure, Transport, cut, encode};
use mesher_sdk::http::Method;
use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::{
    Client, Id, api_error, bounded, branch, invalid, iso_time, list, moment, more, optional, put,
    required, tc_time, time_of, value,
};

/// The fields of a build in a list.
pub(crate) const LIST_FIELDS: &str = "id,buildTypeId,number,status,state,branchName,\
    defaultBranch,personal,failedToStart,statusText,webUrl,queuedDate,startDate,finishDate,\
    percentageComplete,waitReason,buildType(name,projectName),triggered(type,details,\
    user(username,name)),agent(id,name),canceledInfo(text,timestamp,user(username,name))";

/// The fields of one build opened on its own.
const DETAIL_FIELDS: &str = "id,buildTypeId,number,status,state,branchName,defaultBranch,\
    personal,failedToStart,statusText,webUrl,queuedDate,startDate,finishDate,\
    percentageComplete,waitReason,buildType(name,projectName),triggered(type,details,\
    user(username,name)),agent(id,name),canceledInfo(text,timestamp,user(username,name)),\
    comment(text),tags(tag(name)),pinned,revisions(revision(version,vcsBranchName)),\
    testOccurrences(count,passed,failed,newFailed,ignored,muted),\
    problemOccurrences(count,newFailed),changes(count)";

/// The most characters of a failed test's details an answer keeps.
const MAX_DETAILS: usize = 2000;

/// The value of `branch` that means the default branch.
const DEFAULT_BRANCH: &str = "<default>";

/// A build's state, as filters name it.
#[derive(Debug, Clone, Copy, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
enum State {
    /// Waiting in the queue.
    Queued,
    /// Running on an agent.
    Running,
    /// Done.
    Finished,
    /// Any of them.
    #[default]
    Any,
}

impl State {
    /// The name `TeamCity` gives it.
    fn as_str(self) -> &'static str {
        match self {
            Self::Queued => "queued",
            Self::Running => "running",
            Self::Finished => "finished",
            Self::Any => "any",
        }
    }
}

/// A build's result.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase")]
enum Status {
    /// Passed.
    Success,
    /// Failed.
    Failure,
    /// Neither (canceled before it finished).
    Unknown,
}

impl Status {
    /// The name `TeamCity` gives it.
    fn as_str(self) -> &'static str {
        match self {
            Self::Success => "SUCCESS",
            Self::Failure => "FAILURE",
            Self::Unknown => "UNKNOWN",
        }
    }
}

/// `listBuilds` input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct ListBuilds {
    configuration: Option<String>,
    project: Option<String>,
    branch: Option<String>,
    #[serde(default)]
    state: State,
    status: Option<Status>,
    user: Option<String>,
    agent: Option<String>,
    tag: Option<String>,
    since: Option<String>,
    #[serde(default)]
    include_canceled: bool,
    #[serde(default)]
    include_personal: bool,
    limit: Option<usize>,
}

/// Builds that match the filters, newest first.
///
/// # Errors
///
/// [`Failure::Connector`] for a bad `since` or `limit`, and as
/// [`Client::get`].
pub(crate) fn list_builds(
    client: &mut Client<'_, impl Transport>,
    input: &ListBuilds,
    now: i64,
) -> Result<Map<String, Value>, Failure> {
    let limit = bounded("limit", input.limit, 20, 100)?;
    let since = match optional(input.since.as_ref()) {
        Some(since) => Some(moment("since", &since, now)?),
        None => None,
    };
    let mut parts = vec!["defaultFilter:false".to_owned()];
    if let Some(configuration) = optional(input.configuration.as_ref()) {
        parts.push(format!("buildType:(id:{})", value(&configuration)));
    }
    if let Some(project) = optional(input.project.as_ref()) {
        parts.push(format!("affectedProject:(id:{})", value(&project)));
    }
    parts.push(branch_part(input.branch.as_ref(), "default:any"));
    parts.push(format!("state:{}", input.state.as_str()));
    if let Some(status) = input.status {
        parts.push(format!("status:{}", status.as_str()));
    }
    if let Some(user) = optional(input.user.as_ref()) {
        parts.push(format!("user:(username:{})", value(&user)));
    }
    if let Some(agent) = optional(input.agent.as_ref()) {
        parts.push(format!("agent:(name:{})", value(&agent)));
    }
    if let Some(tag) = optional(input.tag.as_ref()) {
        parts.push(format!("tag:{}", value(&tag)));
    }
    if let Some(since) = since {
        parts.push(format!(
            "queuedDate:(date:{},condition:after)",
            tc_time(since)
        ));
    }
    parts.push(format!("canceled:{}", any_or_false(input.include_canceled)));
    parts.push(format!("personal:{}", any_or_false(input.include_personal)));
    parts.push(format!("count:{limit}"));
    let answer = client.get(
        "app/rest/builds",
        &vec![
            ("locator", parts.join(",")),
            ("fields", format!("count,nextHref,build({LIST_FIELDS})")),
        ],
    )?;
    let builds: Vec<Value> = list(&answer["build"])
        .iter()
        .map(|item| Value::Object(build(item)))
        .collect();
    let mut out = Map::new();
    out.insert("count".into(), json!(builds.len()));
    out.insert("more".into(), json!(more(&answer)));
    out.insert("builds".into(), Value::Array(builds));
    Ok(out)
}

/// `any` when `include`, else `false`.
fn any_or_false(include: bool) -> &'static str {
    if include { "any" } else { "false" }
}

/// The `branch:` dimension: every branch when none is given (`otherwise`),
/// the default branch for [`DEFAULT_BRANCH`], else the branch named.
fn branch_part(given: Option<&String>, otherwise: &str) -> String {
    match optional(given) {
        None => format!("branch:{otherwise}"),
        Some(name) if name == DEFAULT_BRANCH => "branch:default:true".to_owned(),
        Some(name) => format!("branch:{}", branch(&name)),
    }
}

/// A build as the tools show it.
pub(crate) fn build(item: &Value) -> Map<String, Value> {
    let mut out = Map::new();
    put(&mut out, "id", item["id"].clone());
    put(&mut out, "number", item["number"].clone());
    put(&mut out, "configurationId", item["buildTypeId"].clone());
    let kind = &item["buildType"];
    if let (Some(project), Some(name)) = (kind["projectName"].as_str(), kind["name"].as_str()) {
        out.insert("configuration".into(), json!(format!("{project} / {name}")));
    }
    put(&mut out, "branch", item["branchName"].clone());
    put(&mut out, "defaultBranch", item["defaultBranch"].clone());
    put(&mut out, "state", item["state"].clone());
    put(&mut out, "status", item["status"].clone());
    put(&mut out, "statusText", item["statusText"].clone());
    put(&mut out, "personal", item["personal"].clone());
    put(&mut out, "failedToStart", item["failedToStart"].clone());
    put(
        &mut out,
        "percentComplete",
        item["percentageComplete"].clone(),
    );
    put(&mut out, "waitReason", item["waitReason"].clone());
    put(&mut out, "queuedAt", time_of(&item["queuedDate"]));
    put(&mut out, "startedAt", time_of(&item["startDate"]));
    put(&mut out, "finishedAt", time_of(&item["finishDate"]));
    put(&mut out, "durationSeconds", duration(item));
    put(&mut out, "triggeredBy", triggered_by(&item["triggered"]));
    put(&mut out, "agent", item["agent"]["name"].clone());
    let canceled = &item["canceledInfo"];
    if canceled.is_object() {
        let mut info = Map::new();
        put(&mut info, "by", user_name(&canceled["user"]));
        put(&mut info, "comment", canceled["text"].clone());
        put(&mut info, "at", time_of(&canceled["timestamp"]));
        out.insert("canceled".into(), Value::Object(info));
    }
    put(&mut out, "webUrl", item["webUrl"].clone());
    out
}

/// Seconds from a build's start to its finish, when it has both.
fn duration(item: &Value) -> Value {
    let at = |key: &str| {
        item[key]
            .as_str()
            .and_then(|text| mesher_connectors_kit::time::parse_time(&iso_time(text)))
    };
    match (at("startDate"), at("finishDate")) {
        (Some(start), Some(finish)) => json!(finish - start),
        _ => Value::Null,
    }
}

/// Who or what started a build: `user jane`, `vcs jetbrains.git`,
/// `schedule`.
fn triggered_by(triggered: &Value) -> Value {
    if let Some(user) = user_name(&triggered["user"]).as_str() {
        return json!(format!("user {user}"));
    }
    let Some(kind) = triggered["type"].as_str() else {
        return Value::Null;
    };
    match triggered["details"].as_str() {
        Some(details) if !details.is_empty() => json!(format!("{kind} {details}")),
        _ => json!(kind),
    }
}

/// A user's username, else their name.
fn user_name(user: &Value) -> Value {
    user["username"]
        .as_str()
        .or_else(|| user["name"].as_str())
        .map_or(Value::Null, |name| json!(name))
}

/// What `getBuild` adds to a build.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
enum Part {
    /// Its failed tests.
    Tests,
    /// Its build problems (exit codes, compile errors, timeouts...).
    Problems,
    /// The commits it built.
    Changes,
    /// The end of its log.
    Log,
}

/// `getBuild` input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct GetBuild {
    build_id: Option<Id>,
    configuration: Option<String>,
    number: Option<String>,
    branch: Option<String>,
    include: Option<Vec<Part>>,
    log_lines: Option<usize>,
    limit: Option<usize>,
}

/// One build with its failed tests, problems, changes and log tail.
///
/// # Errors
///
/// [`Failure::Connector`] when the input names no build, and as
/// [`Client::get`].
pub(crate) fn get_build(
    client: &mut Client<'_, impl Transport>,
    input: &GetBuild,
) -> Result<Map<String, Value>, Failure> {
    let locator = build_locator(input)?;
    let limit = bounded("limit", input.limit, 20, 100)?;
    let lines = bounded("logLines", input.log_lines, 50, 500)?;
    let parts = input.include.clone().unwrap_or_else(|| {
        let mut parts = vec![Part::Tests, Part::Problems, Part::Changes];
        if input.log_lines.is_some() {
            parts.push(Part::Log);
        }
        parts
    });
    let item = client.get(
        &format!("app/rest/builds/{}", encode(&locator)),
        &vec![("fields", DETAIL_FIELDS.to_owned())],
    )?;
    let mut shown = build(&item);
    let id = item["id"].as_u64().unwrap_or_default();
    details(&mut shown, &item);
    let mut out = Map::new();
    let count = |key: &str, field: &str| item[key][field].as_u64().unwrap_or_default();
    if parts.contains(&Part::Tests) && count("testOccurrences", "failed") > 0 {
        let answer = client.get(
            "app/rest/testOccurrences",
            &vec![
                (
                    "locator",
                    format!("build:(id:{id}),status:FAILURE,count:{limit}"),
                ),
                (
                    "fields",
                    "count,nextHref,testOccurrence(name,duration,newFailure,muted,\
                     currentlyInvestigated,details)"
                        .to_owned(),
                ),
            ],
        )?;
        let tests: Vec<Value> = list(&answer["testOccurrence"])
            .iter()
            .map(|item| Value::Object(test(item)))
            .collect();
        out.insert("failedTests".into(), Value::Array(tests));
        put(&mut out, "moreFailedTests", json!(more(&answer)));
    }
    if parts.contains(&Part::Problems) && count("problemOccurrences", "count") > 0 {
        let answer = client.get(
            "app/rest/problemOccurrences",
            &vec![
                ("locator", format!("build:(id:{id}),count:{limit}")),
                (
                    "fields",
                    "count,nextHref,problemOccurrence(type,identity,details,newFailure,muted,\
                     currentlyInvestigated)"
                        .to_owned(),
                ),
            ],
        )?;
        let problems: Vec<Value> = list(&answer["problemOccurrence"])
            .iter()
            .map(|item| Value::Object(problem(item)))
            .collect();
        out.insert("problems".into(), Value::Array(problems));
    }
    if parts.contains(&Part::Changes) && count("changes", "count") > 0 {
        let answer = client.get(
            "app/rest/changes",
            &vec![
                ("locator", format!("build:(id:{id}),count:{limit}")),
                (
                    "fields",
                    "count,nextHref,change(version,username,date,comment,webUrl)".to_owned(),
                ),
            ],
        )?;
        let changes: Vec<Value> = list(&answer["change"]).iter().map(change).collect();
        out.insert("changes".into(), Value::Array(changes));
    }
    if parts.contains(&Part::Log) {
        let answer = client.get(
            "app/messages",
            &vec![
                ("buildId", id.to_string()),
                ("messagesCount", format!("0,-{lines}")),
                ("target", "tail".to_owned()),
                ("expandAll", "true".to_owned()),
            ],
        )?;
        let log: Vec<Value> = list(&answer["messages"])
            .iter()
            .filter_map(log_line)
            .collect();
        out.insert("log".into(), Value::Array(log));
    }
    let mut answer = Map::new();
    answer.insert("build".into(), Value::Object(shown));
    answer.extend(out);
    Ok(answer)
}

/// The locator of the one build `input` names: its id, a configuration's
/// build number, or a configuration's latest finished build (on `branch`,
/// else the default branch).
///
/// # Errors
///
/// [`Failure::Connector`] when it names none, or a number without a
/// configuration.
fn build_locator(input: &GetBuild) -> Result<String, Failure> {
    if let Some(id) = &input.build_id {
        return Ok(format!("id:{}", id.digits("buildId")?));
    }
    let Some(configuration) = optional(input.configuration.as_ref()) else {
        return Err(invalid(
            "give buildId (listBuilds gives it), or configuration with a number or a branch \
             (its latest finished build)",
        ));
    };
    let kind = format!("buildType:(id:{})", value(&configuration));
    Ok(match optional(input.number.as_ref()) {
        Some(number) => format!("{kind},number:{},defaultFilter:false", value(&number)),
        None => format!(
            "{kind},{}",
            branch_part(input.branch.as_ref(), "default:true")
        ),
    })
}

/// What only a build opened on its own has: its comment, tags, revisions,
/// test counts, problem and change counts.
fn details(shown: &mut Map<String, Value>, item: &Value) {
    put(shown, "comment", item["comment"]["text"].clone());
    let tags: Vec<Value> = list(&item["tags"]["tag"])
        .iter()
        .map(|tag| tag["name"].clone())
        .collect();
    if !tags.is_empty() {
        shown.insert("tags".into(), Value::Array(tags));
    }
    put(shown, "pinned", item["pinned"].clone());
    let revisions: Vec<Value> = list(&item["revisions"]["revision"])
        .iter()
        .map(|revision| json!({ "version": revision["version"], "branch": revision["vcsBranchName"] }))
        .collect();
    if !revisions.is_empty() {
        shown.insert("revisions".into(), Value::Array(revisions));
    }
    let tests = &item["testOccurrences"];
    if tests.is_object() {
        let mut counts = Map::new();
        for (key, name) in [
            ("count", "total"),
            ("passed", "passed"),
            ("failed", "failed"),
            ("newFailed", "newFailed"),
            ("ignored", "ignored"),
            ("muted", "muted"),
        ] {
            put(&mut counts, name, tests[key].clone());
        }
        shown.insert("tests".into(), Value::Object(counts));
    }
    put(
        shown,
        "problemCount",
        item["problemOccurrences"]["count"].clone(),
    );
    put(shown, "changeCount", item["changes"]["count"].clone());
}

/// A failed test as the tools show it.
pub(crate) fn test(item: &Value) -> Map<String, Value> {
    let mut out = Map::new();
    put(&mut out, "name", item["name"].clone());
    put(&mut out, "newFailure", item["newFailure"].clone());
    put(&mut out, "muted", item["muted"].clone());
    put(
        &mut out,
        "investigated",
        item["currentlyInvestigated"].clone(),
    );
    put(&mut out, "durationMs", item["duration"].clone());
    if let Some(details) = item["details"].as_str() {
        out.insert("details".into(), json!(cut(details.trim(), MAX_DETAILS)));
    }
    out
}

/// A build problem as the tools show it.
pub(crate) fn problem(item: &Value) -> Map<String, Value> {
    let mut out = Map::new();
    put(&mut out, "type", item["type"].clone());
    put(&mut out, "identity", item["identity"].clone());
    put(&mut out, "details", item["details"].clone());
    put(&mut out, "newFailure", item["newFailure"].clone());
    put(&mut out, "muted", item["muted"].clone());
    put(
        &mut out,
        "investigated",
        item["currentlyInvestigated"].clone(),
    );
    out
}

/// A change (commit) as `getBuild` shows it.
fn change(item: &Value) -> Value {
    let mut out = Map::new();
    put(&mut out, "version", item["version"].clone());
    put(&mut out, "author", item["username"].clone());
    put(&mut out, "date", time_of(&item["date"]));
    if let Some(comment) = item["comment"].as_str() {
        out.insert("comment".into(), json!(comment.trim()));
    }
    put(&mut out, "webUrl", item["webUrl"].clone());
    Value::Object(out)
}

/// A log message as a line: `[06:09:15] ERROR: text`, indented by its
/// depth; none for a blank one.
fn log_line(message: &Value) -> Option<Value> {
    let text = message["text"].as_str()?.trim_end();
    if text.is_empty() {
        return None;
    }
    let depth = message["level"].as_u64().unwrap_or_default();
    let indent = "  ".repeat(usize::try_from(depth.saturating_sub(1)).unwrap_or_default());
    let time = message["timestamp"]
        .as_str()
        .and_then(|stamp| stamp.get(11..19))
        .map_or_default(|time| format!("[{time}] "));
    let severity = match message["status"].as_u64() {
        Some(4) => "ERROR: ",
        Some(2) => "WARNING: ",
        _ => "",
    };
    Some(json!(format!("{indent}{time}{severity}{text}")))
}

/// `triggerBuild` input.
#[derive(Debug, Deserialize)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "the input mirrors TeamCity's own on/off triggering options"
)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct TriggerBuild {
    configuration: String,
    branch: Option<String>,
    comment: Option<String>,
    parameters: Option<Map<String, Value>>,
    #[serde(default)]
    personal: bool,
    agent_id: Option<Id>,
    #[serde(default)]
    clean_sources: bool,
    #[serde(default)]
    rebuild_dependencies: bool,
    #[serde(default)]
    queue_at_top: bool,
    tags: Option<Vec<String>>,
}

/// Puts a build of a configuration in the queue.
///
/// # Errors
///
/// [`Failure::Connector`] for a blank configuration, a parameter that is
/// not text, number or true/false, or a bad agent id; as
/// [`Client::write`].
pub(crate) fn trigger_build(
    client: &mut Client<'_, impl Transport>,
    input: &TriggerBuild,
) -> Result<Map<String, Value>, Failure> {
    let configuration = required("configuration", &input.configuration)?;
    let mut body = Map::new();
    body.insert("buildType".into(), json!({ "id": configuration }));
    if let Some(name) = optional(input.branch.as_ref()) {
        body.insert("branchName".into(), json!(name));
    }
    if let Some(text) = optional(input.comment.as_ref()) {
        body.insert("comment".into(), json!({ "text": text }));
    }
    if input.personal {
        body.insert("personal".into(), json!(true));
    }
    if let Some(agent) = &input.agent_id {
        let id: u64 = agent.digits("agentId")?.parse().unwrap_or_default();
        body.insert("agent".into(), json!({ "id": id }));
    }
    if let Some(parameters) = &input.parameters {
        body.insert(
            "properties".into(),
            json!({ "property": properties(parameters)? }),
        );
    }
    if input.clean_sources || input.rebuild_dependencies || input.queue_at_top {
        let mut options = Map::new();
        put(&mut options, "cleanSources", json!(input.clean_sources));
        put(
            &mut options,
            "rebuildAllDependencies",
            json!(input.rebuild_dependencies),
        );
        put(&mut options, "queueAtTop", json!(input.queue_at_top));
        body.insert("triggeringOptions".into(), Value::Object(options));
    }
    let tags: Vec<Value> = input
        .tags
        .iter()
        .flatten()
        .filter_map(|tag| optional(Some(tag)))
        .map(|tag| json!({ "name": tag }))
        .collect();
    if !tags.is_empty() {
        body.insert("tags".into(), json!({ "tag": tags }));
    }
    let answer = client.write(Method::Post, "app/rest/buildQueue", &Value::Object(body))?;
    let mut out = Map::new();
    out.insert("build".into(), Value::Object(build(&answer)));
    Ok(out)
}

/// `{"name": value}` as `TeamCity`'s `[{"name", "value"}]`.
///
/// # Errors
///
/// [`Failure::Connector`] for a blank name or a value that is a list, an
/// object or null.
fn properties(parameters: &Map<String, Value>) -> Result<Vec<Value>, Failure> {
    parameters
        .iter()
        .map(|(name, given)| {
            let text = match given {
                Value::String(text) => text.clone(),
                Value::Number(number) => number.to_string(),
                Value::Bool(flag) => flag.to_string(),
                _ => {
                    return Err(invalid(format!(
                        "parameters.{name} must be text, a number or true/false"
                    )));
                }
            };
            let name = required("a parameter's name", name)?;
            Ok(json!({ "name": name, "value": text }))
        })
        .collect()
}

/// `cancelBuild` input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct CancelBuild {
    build_id: Id,
    comment: Option<String>,
    #[serde(default)]
    requeue: bool,
}

/// Cancels a queued or running build.
///
/// # Errors
///
/// [`Failure::Api`] for a finished build, or a queued one to requeue; as
/// [`Client::get`] and [`Client::write`].
pub(crate) fn cancel_build(
    client: &mut Client<'_, impl Transport>,
    input: &CancelBuild,
) -> Result<Map<String, Value>, Failure> {
    let id = input.build_id.digits("buildId")?;
    let current = client.get(
        &format!("app/rest/builds/id:{id}"),
        &vec![("fields", "id,state,status".to_owned())],
    )?;
    let state = current["state"].as_str().unwrap_or_default().to_owned();
    let path = match state.as_str() {
        "queued" if input.requeue => {
            return Err(api_error(format!(
                "build {id} is still queued: requeue works only for a running build"
            )));
        }
        "queued" => format!("app/rest/buildQueue/id:{id}"),
        "running" => format!("app/rest/builds/id:{id}"),
        _ => {
            return Err(api_error(format!(
                "build {id} is {state} with status {}: only a queued or running build can be \
                 canceled",
                current["status"].as_str().unwrap_or("UNKNOWN")
            )));
        }
    };
    let body = json!({
        "comment": optional(input.comment.as_ref()).unwrap_or_default(),
        "readdIntoQueue": input.requeue,
    });
    let answer = client.write(Method::Post, &path, &body)?;
    let mut out = Map::new();
    out.insert(
        "canceled".into(),
        json!(id.parse::<u64>().unwrap_or_default()),
    );
    out.insert("wasState".into(), json!(state));
    out.insert("requeued".into(), json!(input.requeue));
    if answer.is_object() {
        out.insert("build".into(), Value::Object(build(&answer)));
    }
    Ok(out)
}
