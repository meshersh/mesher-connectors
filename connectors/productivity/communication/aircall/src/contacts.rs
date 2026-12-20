// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! Contacts: `findContacts` and `saveContact` (update by id or phone
//! number, else create).

use mesher_connectors_kit::{Failure, encode, structured};
use mesher_sdk::ToolResponse;
use mesher_sdk::http::Method;
use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::{
    Api, Moment, Ref, after, digits, id_of, invalid, list, lookup, moment, next_page, paging,
    time_of, tool_error,
};

/// A contact's name: first and last name, or null when it has none.
pub(crate) fn name_of(contact: &Value) -> Value {
    let name = [&contact["first_name"], &contact["last_name"]]
        .into_iter()
        .filter_map(Value::as_str)
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    if name.is_empty() {
        Value::Null
    } else {
        Value::from(name)
    }
}

/// A contact as the tools show it.
fn shown(contact: &Value) -> Value {
    let details = |key: &str| -> Vec<Value> {
        list(contact.get(key))
            .iter()
            .map(|detail| json!({ "id": detail["id"], "label": detail["label"], "value": detail["value"] }))
            .collect()
    };
    json!({
        "id": contact["id"],
        "name": name_of(contact),
        "firstName": contact["first_name"],
        "lastName": contact["last_name"],
        "companyName": contact["company_name"],
        "information": contact["information"],
        "phoneNumbers": details("phone_numbers"),
        "emails": details("emails"),
        "createdAt": time_of(&contact["created_at"]),
        "updatedAt": time_of(&contact["updated_at"]),
    })
}

/// Which contacts come first.
#[derive(Debug, Clone, Copy, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
enum Sort {
    #[default]
    RecentlyUpdated,
    RecentlyCreated,
    Oldest,
}

/// `findContacts` input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct Find {
    id: Option<Ref>,
    phone_number: Option<String>,
    email: Option<String>,
    created_since: Option<Moment>,
    #[serde(default)]
    sort: Sort,
    limit: Option<u64>,
    page: Option<u64>,
}

/// `findContacts`: one contact by id, the contacts with a phone number or
/// an email, or a page of the company's shared contacts.
pub(crate) fn find(api: &mut Api<'_>, input: &Find, now: i64) -> Result<ToolResponse, Failure> {
    let (limit, page) = paging("contacts", input.limit, input.page)?;
    if let Some(id) = &input.id {
        let id = id_of("id", id)?;
        if input.phone_number.is_some() || input.email.is_some() || input.created_since.is_some() {
            return Err(invalid(
                "id reads one contact: leave out phoneNumber, email and createdSince",
            ));
        }
        let answer = api.get(&format!("/v1/contacts/{id}"))?;
        return structured(&json!({
            "count": 1,
            "total": 1,
            "page": 1,
            "nextPage": null,
            "contacts": [shown(&answer["contact"])],
        }));
    }
    let mut query = Vec::new();
    for (key, name, value, form) in [
        (
            "phone_number",
            "phoneNumber",
            &input.phone_number,
            lookup as fn(&str) -> String,
        ),
        ("email", "email", &input.email, str::to_owned),
    ] {
        if let Some(value) = value {
            let value = value.trim();
            if value.is_empty() {
                return Err(invalid(format!("{name} is blank")));
            }
            query.push(format!("{key}={}", encode(&form(value))));
        }
    }
    let searched = !query.is_empty();
    if let Some(since) = &input.created_since {
        query.push(format!(
            "from={}",
            moment("createdSince", since, false, now)?
        ));
    }
    let (order_by, order) = match input.sort {
        Sort::RecentlyUpdated => ("updated_at", "desc"),
        Sort::RecentlyCreated => ("created_at", "desc"),
        Sort::Oldest => ("created_at", "asc"),
    };
    query.push(format!(
        "order_by={order_by}&order={order}&page={page}&per_page={limit}"
    ));
    let path = if searched {
        "/v1/contacts/search"
    } else {
        "/v1/contacts"
    };
    let answer = api.get(&format!("{path}?{}", query.join("&")))?;
    let contacts: Vec<Value> = list(answer.get("contacts")).iter().map(shown).collect();
    structured(&json!({
        "count": contacts.len(),
        "total": answer["meta"]["total"],
        "page": page,
        "nextPage": next_page(&answer, page),
        "contacts": contacts,
    }))
}

/// A phone number or an email: the value alone, or with a label.
#[derive(Debug, Deserialize)]
#[serde(untagged)]
pub(crate) enum Detail {
    Value(String),
    Labeled(Labeled),
}

/// A phone number or an email with its label.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Labeled {
    value: String,
    label: Option<String>,
}

/// The label a phone number or email gets when none is given.
const LABEL: &str = "Work";

/// The most phone numbers, or emails, a contact holds.
const MAX_DETAILS: usize = 20;

impl Detail {
    /// `{label, value}` as Aircall takes it, checked.
    fn checked(&self, field: &str) -> Result<Value, Failure> {
        let (value, label) = match self {
            Self::Value(value) => (value.as_str(), None),
            Self::Labeled(labeled) => (labeled.value.as_str(), labeled.label.as_deref()),
        };
        let value = value.trim();
        let label = label.map_or(LABEL, str::trim);
        if value.is_empty() || label.is_empty() {
            return Err(invalid(format!("{field} has a blank value or label")));
        }
        Ok(json!({ "label": label, "value": value }))
    }
}

/// `saveContact` input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct Save {
    id: Option<Ref>,
    first_name: Option<String>,
    last_name: Option<String>,
    company_name: Option<String>,
    information: Option<String>,
    #[serde(default)]
    phone_numbers: Vec<Detail>,
    #[serde(default)]
    emails: Vec<Detail>,
    #[serde(default)]
    remove_phone_numbers: Vec<String>,
    #[serde(default)]
    remove_emails: Vec<String>,
}

/// A checked `saveContact` input.
struct Plan {
    fields: Map<String, Value>,
    phones: Vec<Value>,
    emails: Vec<Value>,
}

/// Checks `input` before anything is sent.
fn plan(input: &Save) -> Result<Plan, Failure> {
    let mut fields = Map::new();
    for (key, value, max) in [
        ("first_name", &input.first_name, Some(255)),
        ("last_name", &input.last_name, Some(255)),
        ("company_name", &input.company_name, Some(255)),
        ("information", &input.information, None),
    ] {
        if let Some(value) = value {
            let value = value.trim();
            let name = crate::camel(key);
            if value.is_empty() {
                return Err(invalid(format!("{name} is blank: Aircall cannot clear it")));
            }
            if max.is_some_and(|max| value.chars().count() > max) {
                return Err(invalid(format!("{name} is longer than 255 characters")));
            }
            fields.insert(key.into(), Value::from(value));
        }
    }
    let phones = input
        .phone_numbers
        .iter()
        .map(|detail| detail.checked("phoneNumbers"))
        .collect::<Result<Vec<_>, _>>()?;
    let emails = input
        .emails
        .iter()
        .map(|detail| detail.checked("emails"))
        .collect::<Result<Vec<_>, _>>()?;
    if phones.len() > MAX_DETAILS || emails.len() > MAX_DETAILS {
        return Err(invalid(
            "a contact holds at most 20 phone numbers and 20 emails",
        ));
    }
    let removing = !input.remove_phone_numbers.is_empty() || !input.remove_emails.is_empty();
    if input.id.is_none() {
        if phones.is_empty() {
            return Err(invalid(
                "give the contact's id to update it, or phoneNumbers to find it by its first \
                 number or create it",
            ));
        }
        if removing {
            return Err(invalid(
                "removePhoneNumbers and removeEmails need the contact's id",
            ));
        }
    } else if fields.is_empty() && phones.is_empty() && emails.is_empty() && !removing {
        return Err(invalid(
            "nothing to change: give a field, phone numbers or emails",
        ));
    }
    Ok(Plan {
        fields,
        phones,
        emails,
    })
}

/// `saveContact`: updates the contact `id` names, or the one with the
/// first phone number given; else creates one.
pub(crate) fn save(api: &mut Api<'_>, input: &Save) -> Result<ToolResponse, Failure> {
    let plan = plan(input)?;
    let current = if let Some(id) = &input.id {
        let id = id_of("id", id)?;
        api.get(&format!("/v1/contacts/{id}"))?["contact"].take()
    } else {
        let first = plan.phones[0]["value"].as_str().unwrap_or_default();
        let found = api.get(&format!(
            "/v1/contacts/search?phone_number={}",
            encode(&lookup(first))
        ))?;
        if let Some(contact) = list(found.get("contacts")).first() {
            contact.clone()
        } else {
            let mut body = plan.fields;
            body.insert("phone_numbers".into(), Value::Array(plan.phones));
            if !plan.emails.is_empty() {
                body.insert("emails".into(), Value::Array(plan.emails));
            }
            let created = api.send(Method::Post, "/v1/contacts", Some(&Value::Object(body)))??;
            return structured(&json!({ "created": true, "contact": shown(&created["contact"]) }));
        }
    };
    update(api, input, plan, &current)
}

/// Writes `plan` to the contact `current`, then reads it back.
fn update(
    api: &mut Api<'_>,
    input: &Save,
    plan: Plan,
    current: &Value,
) -> Result<ToolResponse, Failure> {
    let id = current["id"].as_u64().unwrap_or_default();
    let phones = list(current.get("phone_numbers"));
    let emails = list(current.get("emails"));
    let mut removals = Vec::new();
    for (wanted, held, kind, same) in [
        (
            &input.remove_phone_numbers,
            phones,
            "phone_details",
            same_phone as fn(&str, &str) -> bool,
        ),
        (&input.remove_emails, emails, "email_details", same_email),
    ] {
        for value in wanted {
            let found = held
                .iter()
                .find(|detail| same(detail["value"].as_str().unwrap_or_default(), value));
            let Some(found) = found else {
                let values: Vec<&str> = held
                    .iter()
                    .filter_map(|detail| detail["value"].as_str())
                    .collect();
                return Err(tool_error(format!(
                    "contact {id} has no {value:?} to remove; it has: {}",
                    if values.is_empty() {
                        "none".to_owned()
                    } else {
                        values.join(", ")
                    }
                )));
            };
            removals.push(format!("/v1/contacts/{id}/{kind}/{}", found["id"]));
        }
    }
    let mut done = Vec::new();
    let mut writes: Vec<(Method, String, Option<Value>, String)> = Vec::new();
    if !plan.fields.is_empty() {
        writes.push((
            Method::Post,
            format!("/v1/contacts/{id}"),
            Some(Value::Object(plan.fields)),
            "updated the fields".to_owned(),
        ));
    }
    for (details, held, kind, same) in [
        (
            plan.phones,
            phones,
            "phone_details",
            same_phone as fn(&str, &str) -> bool,
        ),
        (plan.emails, emails, "email_details", same_email),
    ] {
        let mut added: Vec<String> = Vec::new();
        for detail in details {
            let value = detail["value"].as_str().unwrap_or_default().to_owned();
            let known = held
                .iter()
                .filter_map(|known| known["value"].as_str())
                .chain(added.iter().map(String::as_str))
                .any(|known| same(known, &value));
            if known {
                continue;
            }
            added.push(value.clone());
            writes.push((
                Method::Post,
                format!("/v1/contacts/{id}/{kind}"),
                Some(detail),
                format!("added {value}"),
            ));
        }
    }
    for path in removals {
        writes.push((Method::Delete, path, None, "removed a detail".to_owned()));
    }
    if writes.is_empty() {
        return structured(&json!({ "created": false, "contact": shown(current) }));
    }
    for (method, path, body, what) in writes {
        if let Err(refused) = api.send(method, &path, body.as_ref())? {
            return Err(after(&done, &refused.text));
        }
        done.push(what);
    }
    match api.try_get(&format!("/v1/contacts/{id}"))? {
        Ok(read) => structured(&json!({ "created": false, "contact": shown(&read["contact"]) })),
        Err(refused) => Err(after(
            &done,
            &format!("reading the contact back was refused: {}", refused.text),
        )),
    }
}

/// Whether two phone numbers are the same, however they are written.
fn same_phone(held: &str, given: &str) -> bool {
    let given = digits(given);
    !given.is_empty() && digits(held) == given
}

/// Whether two emails are the same, case ignored.
fn same_email(held: &str, given: &str) -> bool {
    held.trim().eq_ignore_ascii_case(given.trim())
}
