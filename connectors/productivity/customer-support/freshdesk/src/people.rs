// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! Contacts and companies (found by id, name, filter or list; contacts
//! created or updated), and the agents, groups, companies and contacts
//! other tools name by id, email or name.

use mesher_connectors_kit::{encode, structured};
use mesher_sdk::ToolResponse;
use mesher_sdk::http::Method;
use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::{
    Api, Failure, Query, Ref, choose, day, filter_search, invalid, list, next_page, paging, pick,
    quoted, search_page, tool_error,
};

/// The contact list's `state` filter values.
const STATES: [&str; 4] = ["verified", "unverified", "blocked", "deleted"];

/// The agent `who` names: an id, `me`, `none` (null), an email or a name.
///
/// # Errors
///
/// [`Failure`] when a lookup fails or finds no single agent.
pub(crate) fn agent(api: &mut Api<'_>, who: &Ref) -> Result<Value, Failure> {
    match who.resolve() {
        Ok(id) => Ok(id.into()),
        Err(text) if text.eq_ignore_ascii_case("none") => Ok(Value::Null),
        Err(text) if text.eq_ignore_ascii_case("me") => Ok(api.get("/agents/me")?["id"].clone()),
        Err(text) if text.contains('@') => {
            let found = api.get(&format!("/agents?email={}", encode(&text)))?;
            list(Some(&found))
                .first()
                .map(|agent| agent["id"].clone())
                .ok_or_else(|| tool_error(format!("no agent has the email {text}")))
        }
        Err(name) => {
            let found = api.get(&format!("/agents/autocomplete?term={}", encode(&name)))?;
            Ok(choose("agent", &name, list(Some(&found)))?.into())
        }
    }
}

/// The group `team` names: an id, `none` (null) or a name.
///
/// # Errors
///
/// [`Failure`] when the lookup fails or finds no single group.
pub(crate) fn group(api: &mut Api<'_>, team: &Ref) -> Result<Value, Failure> {
    match team.resolve() {
        Ok(id) => Ok(id.into()),
        Err(text) if text.eq_ignore_ascii_case("none") => Ok(Value::Null),
        Err(name) => {
            let found = api.get("/groups?per_page=100")?;
            Ok(choose("group", &name, list(Some(&found)))?.into())
        }
    }
}

/// The company `which` names: an id or a name.
///
/// # Errors
///
/// [`Failure`] when the lookup fails or finds no single company.
pub(crate) fn company(api: &mut Api<'_>, which: &Ref) -> Result<u64, Failure> {
    match which.resolve() {
        Ok(id) => Ok(id),
        Err(name) => {
            let found = api.get(&format!("/companies/autocomplete?name={}", encode(&name)))?;
            choose("company", &name, list(found.get("companies")))
        }
    }
}

/// The requester `who` names, as the ticket list filters by it: an id, or
/// an email, or a contact's name looked up.
///
/// # Errors
///
/// [`Failure`] when the lookup fails or finds no single contact.
pub(crate) fn requester(
    api: &mut Api<'_>,
    who: &Ref,
) -> Result<(Option<u64>, Option<String>), Failure> {
    match who.resolve() {
        Ok(id) => Ok((Some(id), None)),
        Err(email) if email.contains('@') => Ok((None, Some(email))),
        Err(name) => {
            let found = api.get(&format!("/contacts/autocomplete?term={}", encode(&name)))?;
            Ok((Some(choose("contact", &name, list(Some(&found)))?), None))
        }
    }
}

/// A contact as tools show it.
fn contact(api: &Api<'_>, record: &Value) -> Value {
    let mut out = pick(
        record,
        &[
            "id",
            "name",
            "email",
            "other_emails",
            "phone",
            "mobile",
            "company_id",
            "job_title",
            "active",
            "tags",
            "custom_fields",
            "created_at",
            "updated_at",
        ],
    );
    out.insert(
        "url".into(),
        api.agent_url("contacts", &record["id"]).into(),
    );
    Value::Object(out)
}

/// A company as tools show it.
fn company_of(api: &Api<'_>, record: &Value) -> Value {
    let mut out = pick(
        record,
        &[
            "id",
            "name",
            "description",
            "note",
            "domains",
            "health_score",
            "account_tier",
            "renewal_date",
            "industry",
            "custom_fields",
            "created_at",
            "updated_at",
        ],
    );
    out.insert(
        "url".into(),
        api.agent_url("companies", &record["id"]).into(),
    );
    Value::Object(out)
}

/// The records `/<kind>/{id}` answers for the first `limit` of `found`
/// (name matches with `id`).
fn read_each(
    api: &mut Api<'_>,
    kind: &str,
    found: &[Value],
    limit: u64,
) -> Result<Vec<Value>, Failure> {
    found
        .iter()
        .take(usize::try_from(limit).unwrap_or(usize::MAX))
        .map(|item| api.get(&format!("/{kind}/{}", item["id"])))
        .collect()
}

/// Which way a find tool reads: one record, name matches, a filter search
/// or the list. Refuses a mix.
fn mode(modes: [bool; 4]) -> Result<u8, Failure> {
    if modes.iter().filter(|on| **on).count() > 1 {
        return Err(invalid(
            "give one way to find: an id, a name, a filter (query, domain), or list filters",
        ));
    }
    Ok(match modes {
        [true, ..] => 0,
        [_, true, ..] => 1,
        [_, _, true, _] => 2,
        _ => 3,
    })
}

/// The page and limit of a name lookup, which reads each match: at most
/// 10, 5 when left out, and no pages.
fn name_limit(limit: Option<u64>, page: Option<u64>) -> Result<u64, Failure> {
    if page.is_some() {
        return Err(invalid(
            "a name lookup has no pages: raise limit (up to 10) instead",
        ));
    }
    Ok(paging(limit, None, 5, 10)?.0)
}

/// findContacts' input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct FindContacts {
    id: Option<u64>,
    name: Option<String>,
    email: Option<String>,
    phone: Option<String>,
    mobile: Option<String>,
    company: Option<Ref>,
    state: Option<String>,
    query: Option<String>,
    updated_since: Option<String>,
    limit: Option<u64>,
    page: Option<u64>,
}

/// Finds contacts by id, name, filter query or the list's filters.
///
/// # Errors
///
/// [`Failure`] when the input is refused or a step fails.
pub(crate) fn find_contacts(
    api: &mut Api<'_>,
    input: &FindContacts,
    today: i64,
) -> Result<ToolResponse, Failure> {
    let listed = input.email.is_some()
        || input.phone.is_some()
        || input.mobile.is_some()
        || input.company.is_some()
        || input.state.is_some()
        || input.updated_since.is_some();
    let (total, records, next) = match mode([
        input.id.is_some(),
        input.name.is_some(),
        input.query.is_some(),
        listed,
    ])? {
        0 => {
            let id = input.id.unwrap_or_default();
            if input.limit.is_some() || input.page.is_some() {
                return Err(invalid("an id finds one contact: leave out limit and page"));
            }
            let record = api.get(&format!("/contacts/{id}"))?;
            (Value::from(1), vec![record], Value::Null)
        }
        1 => {
            let name = input.name.as_deref().unwrap_or_default();
            let limit = name_limit(input.limit, input.page)?;
            let found = api.get(&format!("/contacts/autocomplete?term={}", encode(name)))?;
            let matches = list(Some(&found));
            let records = read_each(api, "contacts", matches, limit)?;
            (Value::from(matches.len()), records, Value::Null)
        }
        2 => {
            let page = search_page("contacts", input.limit, input.page)?;
            let query = input.query.as_deref().unwrap_or_default().trim();
            let (answer, next) = filter_search(api, "contacts", &[format!("({query})")], page)?;
            (
                answer["total"].clone(),
                list(answer.get("results")).to_vec(),
                next,
            )
        }
        _ => {
            let (limit, page) = paging(input.limit, input.page, 30, 100)?;
            if let Some(state) = &input.state
                && !STATES.contains(&state.as_str())
            {
                return Err(invalid(format!(
                    "state {state:?} is not one of {}",
                    STATES.join(", ")
                )));
            }
            let since = match &input.updated_since {
                Some(value) => Some(day("updatedSince", value, today)?),
                None => None,
            };
            let company_id = match &input.company {
                Some(which) => Some(company(api, which)?),
                None => None,
            };
            let path = Query::default()
                .text("email", input.email.as_deref())
                .text("phone", input.phone.as_deref())
                .text("mobile", input.mobile.as_deref())
                .raw("company_id", company_id.map(|id| id.to_string()))
                .raw("state", input.state.clone())
                .raw("updated_since", since)
                .raw("per_page", Some(limit.to_string()))
                .raw("page", Some(page.to_string()))
                .on("/contacts");
            let (answer, more) = api.get_page(&path)?;
            (
                Value::Null,
                list(Some(&answer)).to_vec(),
                next_page(more, page),
            )
        }
    };
    let contacts: Vec<Value> = records.iter().map(|record| contact(api, record)).collect();
    structured(&json!({ "total": total, "contacts": contacts, "nextPage": next }))
}

/// saveContact's input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct SaveContact {
    id: Option<u64>,
    name: Option<String>,
    email: Option<String>,
    other_emails: Option<Vec<String>>,
    phone: Option<String>,
    mobile: Option<String>,
    company: Option<Ref>,
    job_title: Option<String>,
    description: Option<String>,
    address: Option<String>,
    tags: Option<Vec<String>>,
    custom_fields: Option<Map<String, Value>>,
    language: Option<String>,
    time_zone: Option<String>,
    twitter_id: Option<String>,
    unique_external_id: Option<String>,
}

/// The contact fields saveContact writes, but the company.
fn contact_fields(input: &SaveContact) -> Map<String, Value> {
    let texts = [
        ("name", &input.name),
        ("email", &input.email),
        ("phone", &input.phone),
        ("mobile", &input.mobile),
        ("job_title", &input.job_title),
        ("description", &input.description),
        ("address", &input.address),
        ("language", &input.language),
        ("time_zone", &input.time_zone),
        ("twitter_id", &input.twitter_id),
        ("unique_external_id", &input.unique_external_id),
    ];
    let mut fields: Map<String, Value> = texts
        .into_iter()
        .filter_map(|(key, value)| Some((key.to_owned(), Value::from(value.clone()?))))
        .collect();
    for (key, value) in [("other_emails", &input.other_emails), ("tags", &input.tags)] {
        if let Some(items) = value {
            fields.insert(key.into(), json!(items));
        }
    }
    if let Some(custom) = &input.custom_fields {
        fields.insert("custom_fields".into(), Value::Object(custom.clone()));
    }
    fields
}

/// Updates the contact an id or email names, else creates one.
///
/// # Errors
///
/// [`Failure`] when the input is refused or a step fails.
pub(crate) fn save_contact(
    api: &mut Api<'_>,
    input: &SaveContact,
) -> Result<ToolResponse, Failure> {
    let mut fields = contact_fields(input);
    if fields.is_empty() && input.company.is_none() {
        return Err(invalid("nothing to save: give the contact's fields"));
    }
    let reachable = input.email.is_some()
        || input.phone.is_some()
        || input.mobile.is_some()
        || input.twitter_id.is_some()
        || input.unique_external_id.is_some();
    if input.id.is_none() && !reachable {
        return Err(invalid(
            "give the contact's id or email to change one; a new contact needs a name and an \
             email, phone, mobile, twitterId or uniqueExternalId",
        ));
    }
    if let Some(which) = &input.company {
        fields.insert("company_id".into(), company(api, which)?.into());
    }
    let target = match (input.id, &input.email) {
        (Some(id), _) => Some(id),
        (None, Some(email)) => {
            let found = api.get(&format!("/contacts?email={}", encode(email)))?;
            list(Some(&found))
                .first()
                .and_then(|record| record["id"].as_u64())
        }
        (None, None) => None,
    };
    let body = Value::Object(fields);
    let (created, record) = match target {
        Some(id) => (
            false,
            api.write(Method::Put, &format!("/contacts/{id}"), &body)?,
        ),
        None if input.name.is_none() => {
            return Err(invalid(
                "no contact has that email yet, and a new contact needs a name",
            ));
        }
        None => (true, api.write(Method::Post, "/contacts", &body)?),
    };
    structured(&json!({ "created": created, "contact": contact(api, &record) }))
}

/// findCompanies' input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct FindCompanies {
    id: Option<u64>,
    name: Option<String>,
    domain: Option<String>,
    query: Option<String>,
    updated_since: Option<String>,
    limit: Option<u64>,
    page: Option<u64>,
}

/// Finds companies by id, name, domain or filter query, or lists them.
///
/// # Errors
///
/// [`Failure`] when the input is refused or a step fails.
pub(crate) fn find_companies(
    api: &mut Api<'_>,
    input: &FindCompanies,
    today: i64,
) -> Result<ToolResponse, Failure> {
    let (total, records, next) = match mode([
        input.id.is_some(),
        input.name.is_some(),
        input.domain.is_some() || input.query.is_some(),
        input.updated_since.is_some(),
    ])? {
        0 => {
            let id = input.id.unwrap_or_default();
            if input.limit.is_some() || input.page.is_some() {
                return Err(invalid("an id finds one company: leave out limit and page"));
            }
            let record = api.get(&format!("/companies/{id}"))?;
            (Value::from(1), vec![record], Value::Null)
        }
        1 => {
            let name = input.name.as_deref().unwrap_or_default();
            let limit = name_limit(input.limit, input.page)?;
            let found = api.get(&format!("/companies/autocomplete?name={}", encode(name)))?;
            let matches = list(found.get("companies"));
            let records = read_each(api, "companies", matches, limit)?;
            (Value::from(matches.len()), records, Value::Null)
        }
        2 => {
            let page = search_page("companies", input.limit, input.page)?;
            let mut terms = Vec::new();
            if let Some(domain) = &input.domain {
                terms.push(format!("domain:{}", quoted(domain)));
            }
            if let Some(query) = &input.query {
                terms.push(format!("({})", query.trim()));
            }
            let (answer, next) = filter_search(api, "companies", &terms, page)?;
            (
                answer["total"].clone(),
                list(answer.get("results")).to_vec(),
                next,
            )
        }
        _ => {
            let (limit, page) = paging(input.limit, input.page, 30, 100)?;
            let since = match &input.updated_since {
                Some(value) => Some(day("updatedSince", value, today)?),
                None => None,
            };
            let path = Query::default()
                .raw("updated_since", since)
                .raw("per_page", Some(limit.to_string()))
                .raw("page", Some(page.to_string()))
                .on("/companies");
            let (answer, more) = api.get_page(&path)?;
            (
                Value::Null,
                list(Some(&answer)).to_vec(),
                next_page(more, page),
            )
        }
    };
    let companies: Vec<Value> = records
        .iter()
        .map(|record| company_of(api, record))
        .collect();
    structured(&json!({ "total": total, "companies": companies, "nextPage": next }))
}
