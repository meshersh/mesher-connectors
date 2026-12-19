// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! Projects with their build configurations and last builds, and what is
//! failing now in a project.

use mesher_connectors_kit::{Failure, Transport};
use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::builds::{problem, test};
use crate::{Client, bounded, list, more, optional, put, time_of, value};

/// The most projects or configurations one request reads.
const MAX_ITEMS: usize = 1000;

/// The root project, which holds every other.
const ROOT: &str = "_Root";

/// `listProjects` input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct ListProjects {
    project: Option<String>,
    search: Option<String>,
    #[serde(default)]
    include_archived: bool,
    last_builds: Option<bool>,
}

/// Projects (all, or those under `project`) with their build
/// configurations and each one's last finished build on its default
/// branch.
///
/// # Errors
///
/// As [`Client::get`].
pub(crate) fn list_projects(
    client: &mut Client<'_, impl Transport>,
    input: &ListProjects,
) -> Result<Map<String, Value>, Failure> {
    let under = optional(input.project.as_ref());
    let scope = under
        .as_ref()
        .map_or_default(|project| format!("affectedProject:(id:{}),", value(project)));
    let archived = if input.include_archived {
        "any"
    } else {
        "false"
    };
    let projects = client.get(
        "app/rest/projects",
        &vec![
            (
                "locator",
                format!("{scope}archived:{archived},count:{MAX_ITEMS}"),
            ),
            (
                "fields",
                "count,nextHref,project(id,name,parentProjectId,archived,description,webUrl)"
                    .to_owned(),
            ),
        ],
    )?;
    let last = if input.last_builds.unwrap_or(true) {
        ",builds($locator(count:1),build(id,number,status,statusText,branchName,finishDate))"
    } else {
        ""
    };
    let kinds = client.get(
        "app/rest/buildTypes",
        &vec![
            ("locator", format!("{scope}count:{MAX_ITEMS}")),
            (
                "fields",
                format!(
                    "count,nextHref,buildType(id,name,projectId,projectName,paused,webUrl{last})"
                ),
            ),
        ],
    )?;
    let mut shown: Vec<Map<String, Value>> =
        list(&projects["project"]).iter().map(project).collect();
    for kind in list(&kinds["buildType"]) {
        let owner = kind["projectId"].as_str().unwrap_or_default();
        if !shown.iter().any(|item| item["id"] == owner) && under.as_deref() == Some(owner) {
            let mut parent = Map::new();
            parent.insert("id".into(), json!(owner));
            put(&mut parent, "name", kind["projectName"].clone());
            parent.insert("configurations".into(), json!([]));
            shown.insert(0, parent);
        }
        if let Some(item) = shown.iter_mut().find(|item| item["id"] == owner)
            && let Some(Value::Array(configurations)) = item.get_mut("configurations")
        {
            configurations.push(configuration(kind));
        }
    }
    if let Some(search) = optional(input.search.as_ref()) {
        shown = matching(shown, &search.to_lowercase());
    }
    let mut failing = Vec::new();
    let mut count = 0;
    for item in &shown {
        for configuration in list(&item["configurations"]) {
            count += 1;
            if configuration["lastBuild"]["status"] == "FAILURE" {
                failing.push(configuration["id"].clone());
            }
        }
    }
    let mut out = Map::new();
    out.insert("projectCount".into(), json!(shown.len()));
    out.insert("configurationCount".into(), json!(count));
    out.insert("failing".into(), Value::Array(failing));
    out.insert("more".into(), json!(more(&projects) || more(&kinds)));
    out.insert(
        "projects".into(),
        Value::Array(shown.into_iter().map(Value::Object).collect()),
    );
    Ok(out)
}

/// A project as `listProjects` shows it, with no configurations yet.
fn project(item: &Value) -> Map<String, Value> {
    let mut out = Map::new();
    put(&mut out, "id", item["id"].clone());
    put(&mut out, "name", item["name"].clone());
    put(&mut out, "parentId", item["parentProjectId"].clone());
    put(&mut out, "archived", item["archived"].clone());
    put(&mut out, "description", item["description"].clone());
    put(&mut out, "webUrl", item["webUrl"].clone());
    out.insert("configurations".into(), json!([]));
    out
}

/// A build configuration with its last build.
fn configuration(item: &Value) -> Value {
    let mut out = Map::new();
    put(&mut out, "id", item["id"].clone());
    put(&mut out, "name", item["name"].clone());
    put(&mut out, "paused", item["paused"].clone());
    if let Some(last) = list(&item["builds"]["build"]).first() {
        let mut build = Map::new();
        put(&mut build, "id", last["id"].clone());
        put(&mut build, "number", last["number"].clone());
        put(&mut build, "status", last["status"].clone());
        put(&mut build, "statusText", last["statusText"].clone());
        put(&mut build, "branch", last["branchName"].clone());
        put(&mut build, "finishedAt", time_of(&last["finishDate"]));
        out.insert("lastBuild".into(), Value::Object(build));
    }
    put(&mut out, "webUrl", item["webUrl"].clone());
    Value::Object(out)
}

/// The projects whose id or name holds `search` (lowercase), with every
/// configuration, and of the others those configurations whose id or name
/// holds it.
fn matching(projects: Vec<Map<String, Value>>, search: &str) -> Vec<Map<String, Value>> {
    let holds = |item: &Value| {
        ["id", "name"].iter().any(|key| {
            item[*key]
                .as_str()
                .is_some_and(|text| text.to_lowercase().contains(search))
        })
    };
    projects
        .into_iter()
        .filter_map(|mut item| {
            if holds(&Value::Object(item.clone())) {
                return Some(item);
            }
            let kept: Vec<Value> = list(&item["configurations"])
                .iter()
                .filter(|configuration| holds(configuration))
                .cloned()
                .collect();
            if kept.is_empty() {
                return None;
            }
            item.insert("configurations".into(), Value::Array(kept));
            Some(item)
        })
        .collect()
}

/// What `listFailures` lists.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
enum Kind {
    /// Tests failing now.
    Tests,
    /// Build problems failing now.
    Problems,
}

/// `listFailures` input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct ListFailures {
    project: Option<String>,
    configuration: Option<String>,
    include: Option<Vec<Kind>>,
    limit: Option<usize>,
}

/// The tests and build problems failing now under a project.
///
/// # Errors
///
/// [`Failure::Connector`] for a bad limit, and as [`Client::get`].
pub(crate) fn list_failures(
    client: &mut Client<'_, impl Transport>,
    input: &ListFailures,
) -> Result<Map<String, Value>, Failure> {
    let limit = bounded("limit", input.limit, 50, 200)?;
    let project = optional(input.project.as_ref()).unwrap_or_else(|| ROOT.to_owned());
    let only = optional(input.configuration.as_ref());
    let kinds = input
        .include
        .clone()
        .unwrap_or_else(|| vec![Kind::Tests, Kind::Problems]);
    let locator = format!(
        "affectedProject:(id:{}),currentlyFailing:true,count:{limit}",
        value(&project)
    );
    let build = "build(id,number,buildTypeId,branchName,finishDate)";
    let mut out = Map::new();
    out.insert("project".into(), json!(project));
    for (kind, path, key, fields) in [
        (
            Kind::Tests,
            "app/rest/testOccurrences",
            "testOccurrence",
            "name,newFailure,muted,currentlyInvestigated",
        ),
        (
            Kind::Problems,
            "app/rest/problemOccurrences",
            "problemOccurrence",
            "type,identity,details,newFailure,muted,currentlyInvestigated",
        ),
    ] {
        if !kinds.contains(&kind) {
            continue;
        }
        let answer = client.get(
            path,
            &vec![
                ("locator", locator.clone()),
                ("fields", format!("count,nextHref,{key}({fields},{build})")),
            ],
        )?;
        let items: Vec<Value> = list(&answer[key])
            .iter()
            .filter(|item| {
                only.as_deref()
                    .is_none_or(|only| item["build"]["buildTypeId"] == only)
            })
            .map(|item| failure(kind, item))
            .collect();
        let (name, more_name) = match kind {
            Kind::Tests => ("tests", "moreTests"),
            Kind::Problems => ("problems", "moreProblems"),
        };
        out.insert(format!("{name}Count"), json!(items.len()));
        out.insert(name.into(), Value::Array(items));
        put(&mut out, more_name, json!(more(&answer)));
    }
    Ok(out)
}

/// A failing test or problem with the build it last failed in.
fn failure(kind: Kind, item: &Value) -> Value {
    let mut shown = match kind {
        Kind::Tests => test(item),
        Kind::Problems => problem(item),
    };
    let found = &item["build"];
    let mut build = Map::new();
    put(&mut build, "id", found["id"].clone());
    put(&mut build, "number", found["number"].clone());
    put(&mut build, "configurationId", found["buildTypeId"].clone());
    put(&mut build, "branch", found["branchName"].clone());
    put(&mut build, "finishedAt", time_of(&found["finishDate"]));
    shown.insert("build".into(), Value::Object(build));
    Value::Object(shown)
}
