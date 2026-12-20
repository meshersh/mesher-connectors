// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! Changes and problems: changes found by filter, view or list, problems
//! listed, and either read by id.

use mesher_connectors_kit::structured;
use mesher_sdk::ToolResponse;
use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::people::{agent, group};
use crate::{
    Api, CodeList, FILTER_PAGE, Failure, LEVELS, PRIORITIES, Query, Ref, any_of, day, filter_page,
    filter_query, invalid, list, named, next_page, paging, pick, plain,
};

/// Change statuses.
const CHANGE_STATUSES: [(u64, &str); 6] = [
    (1, "open"),
    (2, "planning"),
    (3, "awaiting_approval"),
    (4, "pending_release"),
    (5, "pending_review"),
    (6, "closed"),
];

/// Problem statuses.
const PROBLEM_STATUSES: [(u64, &str); 3] = [(1, "open"), (2, "change_requested"), (3, "closed")];

/// Change types.
const CHANGE_TYPES: [(u64, &str); 4] = [
    (1, "minor"),
    (2, "standard"),
    (3, "major"),
    (4, "emergency"),
];

/// Change risks.
const RISKS: [(u64, &str); 4] = [(1, "low"), (2, "medium"), (3, "high"), (4, "very_high")];

/// findChanges' input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct Find {
    kind: Option<String>,
    id: Option<u64>,
    status: Option<CodeList>,
    priority: Option<CodeList>,
    impact: Option<CodeList>,
    risk: Option<CodeList>,
    change_type: Option<CodeList>,
    agent: Option<Ref>,
    group: Option<Ref>,
    requester: Option<u64>,
    updated_since: Option<String>,
    query: Option<String>,
    view: Option<String>,
    workspace: Option<u64>,
    limit: Option<u64>,
    page: Option<u64>,
}

impl Find {
    /// Whether the input filters by a field (a filter query).
    fn filters(&self) -> bool {
        self.status.is_some()
            || self.priority.is_some()
            || self.impact.is_some()
            || self.risk.is_some()
            || self.change_type.is_some()
            || self.agent.is_some()
            || self.group.is_some()
            || self.requester.is_some()
            || self.query.is_some()
    }
}

/// Finds changes or problems, or reads one.
///
/// # Errors
///
/// [`Failure`] when the input is refused or a step fails.
pub(crate) fn find(api: &mut Api<'_>, input: &Find, today: i64) -> Result<ToolResponse, Failure> {
    let problems = match input.kind.as_deref().map(str::trim) {
        None | Some("change") => false,
        Some("problem") => true,
        Some(other) => {
            return Err(invalid(format!(
                "kind {other:?} is not one of change, problem"
            )));
        }
    };
    if let Some(id) = input.id {
        if input.filters() || input.view.is_some() || input.updated_since.is_some() {
            return Err(invalid("id reads one record: leave out the filters"));
        }
        return read(api, id, problems);
    }
    if problems {
        if input.filters() || input.view.is_some() || input.updated_since.is_some() {
            return Err(invalid(
                "Freshservice lists problems without filters: give kind problem with id, \
                 workspace, limit and page only (each problem shows its status and priority)",
            ));
        }
        let (limit, page) = paging(input.limit, input.page, 30, 100)?;
        let path = Query::default()
            .number("workspace_id", input.workspace)
            .number("per_page", Some(limit))
            .number("page", Some(page))
            .on("/problems");
        let (answer, next) = api.get_page(&path)?;
        return records(api, &answer, "problems", true, next, limit, page);
    }
    if input.filters() && input.view.is_some() {
        return Err(invalid(
            "view cannot go with field filters: Freshservice takes one or the other",
        ));
    }
    if input.filters() {
        let page = filter_page("changes", input.limit, input.page, None)?;
        let terms = change_terms(api, input, today)?;
        let path = Query::default()
            .raw("query", Some(filter_query("changes", &terms)?))
            .number("workspace_id", input.workspace)
            .number("page", Some(page))
            .on("/changes");
        let (answer, next) = api.get_page(&path)?;
        return records(api, &answer, "changes", false, next, FILTER_PAGE, page);
    }
    let (limit, page) = paging(input.limit, input.page, 30, 100)?;
    let since = match &input.updated_since {
        Some(value) => Some(day("updatedSince", value, today)?),
        None => None,
    };
    let path = Query::default()
        .text("view", input.view.as_deref())
        .raw("updated_since", since)
        .number("workspace_id", input.workspace)
        .number("per_page", Some(limit))
        .number("page", Some(page))
        .on("/changes");
    let (answer, next) = api.get_page(&path)?;
    records(api, &answer, "changes", false, next, limit, page)
}

/// The filter conditions of a change search.
fn change_terms(api: &mut Api<'_>, input: &Find, today: i64) -> Result<Vec<String>, Failure> {
    let mut terms = Vec::new();
    for (field, value, table) in [
        ("status", &input.status, &CHANGE_STATUSES[..]),
        ("priority", &input.priority, &PRIORITIES[..]),
        ("impact", &input.impact, &LEVELS[..]),
        ("risk", &input.risk, &RISKS[..]),
        ("change_type", &input.change_type, &CHANGE_TYPES[..]),
    ] {
        if let Some(value) = value {
            terms.push(any_of(field, &value.numbers(field, table, None)?));
        }
    }
    if let Some(requester) = input.requester {
        terms.push(format!("requester_id:{requester}"));
    }
    if let Some(value) = &input.updated_since {
        terms.push(format!(
            "updated_at:>'{}'",
            day("updatedSince", value, today)?
        ));
    }
    if let Some(query) = &input.query {
        terms.push(format!("({})", query.trim()));
    }
    if let Some(who) = &input.agent {
        terms.insert(0, format!("agent_id:{}", agent(api, who)?));
    }
    if let Some(team) = &input.group {
        terms.insert(0, format!("group_id:{}", group(api, team)?));
    }
    Ok(terms)
}

/// The records of a list answer, and the next page.
fn records(
    api: &Api<'_>,
    answer: &Value,
    key: &str,
    problems: bool,
    next: bool,
    limit: u64,
    page: u64,
) -> Result<ToolResponse, Failure> {
    let found = list(answer.get(key));
    let more = next || u64::try_from(found.len()).unwrap_or_default() >= limit;
    let records: Vec<Value> = found
        .iter()
        .map(|record| Value::Object(record_of(api, record, problems)))
        .collect();
    structured(&json!({ "records": records, "nextPage": next_page(more, page) }))
}

/// A change or problem as tools show it.
fn record_of(api: &Api<'_>, record: &Value, problem: bool) -> Map<String, Value> {
    let mut out = Map::new();
    out.insert("id".into(), record["id"].clone());
    out.insert(
        "kind".into(),
        if problem { "problem" } else { "change" }.into(),
    );
    out.insert("subject".into(), record["subject"].clone());
    let statuses: &[(u64, &str)] = if problem {
        &PROBLEM_STATUSES
    } else {
        &CHANGE_STATUSES
    };
    out.insert("status".into(), named(statuses, &record["status"]));
    out.insert("priority".into(), named(&PRIORITIES, &record["priority"]));
    out.insert("impact".into(), named(&LEVELS, &record["impact"]));
    if problem {
        out.extend(pick(record, &["known_error", "due_by"]));
    } else {
        out.insert("risk".into(), named(&RISKS, &record["risk"]));
        out.insert(
            "changeType".into(),
            named(&CHANGE_TYPES, &record["change_type"]),
        );
        out.extend(pick(record, &["planned_start_date", "planned_end_date"]));
    }
    out.extend(pick(
        record,
        &[
            "agent_id",
            "group_id",
            "requester_id",
            "department_id",
            "category",
            "sub_category",
            "item_category",
            "workspace_id",
            "created_at",
            "updated_at",
        ],
    ));
    let path = if problem {
        "itil/problems"
    } else {
        "itil/changes"
    };
    out.insert("url".into(), api.web_url(path, &record["id"]));
    out
}

/// Reads change or problem `id` with its description and custom fields.
fn read(api: &mut Api<'_>, id: u64, problem: bool) -> Result<ToolResponse, Failure> {
    let (path, key) = if problem {
        ("problems", "problem")
    } else {
        ("changes", "change")
    };
    let answer = api.get(&format!("/{path}/{id}"))?;
    let record = &answer[key];
    let mut out = record_of(api, record, problem);
    out.insert(
        "description".into(),
        plain(record, "description_text", "description"),
    );
    out.insert("customFields".into(), record["custom_fields"].clone());
    if problem {
        out.insert("analysis".into(), record["analysis_fields"].clone());
    }
    structured(&json!({ "records": [out], "nextPage": null }))
}
