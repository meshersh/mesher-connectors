// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! Requesters and agents: found by email, name, phone, department or a
//! filter query, read by id, and the lookups other tools use to turn an
//! email or a name into an agent's, a group's or a user's id.

use mesher_connectors_kit::{encode, structured};
use mesher_sdk::ToolResponse;
use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::{
    Api, FILTER_PAGE, Failure, Query, Ref, choose, filter_page, filter_query, invalid, list,
    next_page, paging, pick, quoted, tool_error,
};

/// People filters answer at most 40 pages.
const PEOPLE_PAGES: u64 = 40;

/// The two kinds of people.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Requester,
    Agent,
}

impl Kind {
    /// The name answers give the kind.
    fn as_str(self) -> &'static str {
        match self {
            Self::Requester => "requester",
            Self::Agent => "agent",
        }
    }

    /// The collection's path and the key its answers hold the list under.
    fn plural(self) -> &'static str {
        match self {
            Self::Requester => "requesters",
            Self::Agent => "agents",
        }
    }

    /// The field that holds the primary email.
    fn email_field(self) -> &'static str {
        match self {
            Self::Requester => "primary_email",
            Self::Agent => "email",
        }
    }
}

/// The filter condition that finds names starting with `name`: the
/// whole name when it has a space, else the first or last name.
fn name_term(name: &str) -> String {
    let name = name.trim();
    if name.contains(' ') {
        format!("~[name]:{}", quoted(name))
    } else {
        format!("~[first_name|last_name]:{}", quoted(name))
    }
}

/// A person's full name: first and last, joined.
fn full_name(record: &Value) -> String {
    [&record["first_name"], &record["last_name"]]
        .into_iter()
        .filter_map(Value::as_str)
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// A person as tools show them.
fn person(record: &Value, kind: Kind) -> Value {
    let mut out = Map::new();
    out.insert("id".into(), record["id"].clone());
    out.insert("kind".into(), kind.as_str().into());
    out.insert("name".into(), full_name(record).into());
    out.insert("email".into(), record[kind.email_field()].clone());
    out.insert(
        "otherEmails".into(),
        record
            .get("secondary_emails")
            .cloned()
            .unwrap_or_else(|| json!([])),
    );
    out.extend(pick(record, &["job_title"]));
    out.insert("workPhone".into(), record["work_phone_number"].clone());
    out.insert("mobilePhone".into(), record["mobile_phone_number"].clone());
    out.extend(pick(
        record,
        &[
            "department_ids",
            "location_id",
            "reporting_manager_id",
            "active",
            "time_zone",
            "language",
        ],
    ));
    if kind == Kind::Agent {
        out.insert("occasional".into(), record["occasional"].clone());
        out.insert(
            "groupIds".into(),
            record
                .get("member_of")
                .cloned()
                .unwrap_or_else(|| json!([])),
        );
    }
    out.extend(pick(record, &["created_at", "updated_at", "custom_fields"]));
    Value::Object(out)
}

/// findPeople's input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct Find {
    id: Option<u64>,
    email: Option<String>,
    name: Option<String>,
    phone: Option<String>,
    kind: Option<String>,
    department: Option<u64>,
    query: Option<String>,
    limit: Option<u64>,
    page: Option<u64>,
}

/// The kinds `kind` names: `requester`, `agent`, or both when left out.
fn kinds(kind: Option<&str>) -> Result<&'static [Kind], Failure> {
    match kind.map(str::trim) {
        None | Some("any") => Ok(&[Kind::Requester, Kind::Agent]),
        Some("requester") => Ok(&[Kind::Requester]),
        Some("agent") => Ok(&[Kind::Agent]),
        Some(other) => Err(invalid(format!(
            "kind {other:?} is not one of requester, agent, any"
        ))),
    }
}

/// The filter conditions findPeople's input asks of `kind`.
fn terms(input: &Find, kind: Kind) -> Vec<String> {
    let mut terms = Vec::new();
    if let Some(email) = &input.email {
        terms.push(format!("{}:{}", kind.email_field(), quoted(email)));
    }
    if let Some(name) = &input.name {
        terms.push(name_term(name));
    }
    if let Some(phone) = &input.phone {
        let phone = quoted(phone);
        terms.push(format!(
            "(work_phone_number:{phone} OR mobile_phone_number:{phone})"
        ));
    }
    if let Some(department) = input.department {
        terms.push(format!("department_id:{department}"));
    }
    if let Some(query) = &input.query {
        terms.push(format!("({})", query.trim()));
    }
    terms
}

/// Finds requesters and agents: one by id, by filter, or the lists.
///
/// # Errors
///
/// [`Failure`] when the input is refused, or when every kind asked for
/// is refused or a step fails.
pub(crate) fn find(api: &mut Api<'_>, input: &Find) -> Result<ToolResponse, Failure> {
    let kinds = kinds(input.kind.as_deref())?;
    if let Some(id) = input.id {
        if input.email.is_some()
            || input.name.is_some()
            || input.phone.is_some()
            || input.department.is_some()
            || input.query.is_some()
        {
            return Err(invalid(
                "id reads one person: leave out email, name, phone, department and query",
            ));
        }
        return read(api, id, kinds);
    }
    let filtered = !terms(input, Kind::Requester).is_empty();
    let (limit, page) = if filtered {
        let page = filter_page("people", input.limit, input.page, Some(PEOPLE_PAGES))?;
        (FILTER_PAGE, page)
    } else {
        paging(input.limit, input.page, 30, 100)?
    };
    let mut people = Vec::new();
    let mut more = false;
    let mut errors = Map::new();
    for &kind in kinds {
        let path = if filtered {
            let query = filter_query("people", &terms(input, kind))?;
            format!("/{}?query={query}&page={page}", kind.plural())
        } else {
            format!("/{}?per_page={limit}&page={page}", kind.plural())
        };
        match api.try_get_page(&path)? {
            Ok((answer, next)) => {
                let found = list(answer.get(kind.plural()));
                more |= next || u64::try_from(found.len()).unwrap_or_default() >= limit;
                people.extend(found.iter().map(|record| person(record, kind)));
            }
            Err(refusal) if kinds.len() > 1 => {
                errors.insert(kind.plural().into(), refusal.into());
            }
            Err(refusal) => return Err(tool_error(refusal)),
        }
    }
    if errors.len() == kinds.len() {
        let texts: Vec<&str> = errors.values().filter_map(Value::as_str).collect();
        return Err(tool_error(format!(
            "as requesters: {}; as agents: {}",
            texts[0], texts[1]
        )));
    }
    let mut out = Map::new();
    out.insert("people".into(), Value::Array(people));
    out.insert("nextPage".into(), next_page(more, page));
    if !errors.is_empty() {
        out.insert("errors".into(), Value::Object(errors));
    }
    structured(&Value::Object(out))
}

/// Reads person `id` of the first of `kinds` that has them.
fn read(api: &mut Api<'_>, id: u64, kinds: &[Kind]) -> Result<ToolResponse, Failure> {
    let mut refusals = Vec::new();
    for &kind in kinds {
        let singular = kind.as_str();
        match api.try_get(&format!("/{}/{id}", kind.plural()))? {
            Ok(answer) => {
                return structured(&json!({
                    "people": [person(&answer[singular], kind)],
                    "nextPage": null,
                }));
            }
            Err(refusal) => refusals.push(format!("as a {singular}: {refusal}")),
        }
    }
    Err(tool_error(format!(
        "no person {id} could be read, {}",
        refusals.join("; ")
    )))
}

/// The agent `who` names: an id, `none` (null), an email or a name.
///
/// # Errors
///
/// A tool error when no agent or several match; else as [`Api::get`].
pub(crate) fn agent(api: &mut Api<'_>, who: &Ref) -> Result<Value, Failure> {
    let text = match who.resolve() {
        Ok(id) => return Ok(id.into()),
        Err(text) => text,
    };
    if text.eq_ignore_ascii_case("none") {
        return Ok(Value::Null);
    }
    let path = if text.contains('@') {
        format!("/agents?email={}", encode(&text))
    } else {
        format!(
            "/agents?query={}",
            filter_query("agent", &[name_term(&text)])?
        )
    };
    let answer = api.get(&path)?;
    let named: Vec<Value> = list(answer.get("agents"))
        .iter()
        .map(|record| json!({ "id": record["id"], "name": full_name(record) }))
        .collect();
    let kind = if text.contains('@') {
        "agent with that email"
    } else {
        "agent"
    };
    Ok(choose(kind, &text, &named, "name", "id")?["id"].clone())
}

/// The group `team` names: an id, `none` (null) or a name.
///
/// # Errors
///
/// A tool error when no group or several match; else as [`Api::get`].
pub(crate) fn group(api: &mut Api<'_>, team: &Ref) -> Result<Value, Failure> {
    let text = match team.resolve() {
        Ok(id) => return Ok(id.into()),
        Err(text) => text,
    };
    if text.eq_ignore_ascii_case("none") {
        return Ok(Value::Null);
    }
    let answer = api.get("/groups?per_page=100")?;
    let groups = list(answer.get("groups"));
    let matching: Vec<Value> = groups
        .iter()
        .filter(|group| {
            group["name"]
                .as_str()
                .unwrap_or_default()
                .to_ascii_lowercase()
                .contains(&text.to_ascii_lowercase())
        })
        .cloned()
        .collect();
    Ok(choose("group", &text, &matching, "name", "id")?["id"].clone())
}

/// The user `who` names (a requester or an agent): an id, or an email.
///
/// # Errors
///
/// A tool error when no one has the email; else as [`Api::get`].
pub(crate) fn user(api: &mut Api<'_>, who: &Ref) -> Result<u64, Failure> {
    let email = match who.resolve() {
        Ok(id) => return Ok(id),
        Err(text) => text,
    };
    if !email.contains('@') {
        return Err(invalid(format!(
            "user {email:?} is neither an id nor an email: findPeople finds people by name"
        )));
    }
    for kind in [Kind::Requester, Kind::Agent] {
        let answer = api.get(
            &Query::default()
                .text("email", Some(&email))
                .on(&format!("/{}", kind.plural())),
        )?;
        if let Some(id) = list(answer.get(kind.plural()))
            .first()
            .and_then(|record| record["id"].as_u64())
        {
            return Ok(id);
        }
    }
    Err(tool_error(format!(
        "no requester or agent has the email {email:?}: check it, or find them with findPeople"
    )))
}
