// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! Marketing Campaigns contacts: what an account has to target and send
//! from, contacts saved (an async upsert) into lists by name, found by
//! email or SGQL, removed from a list or deleted, and the async jobs those
//! start.

use mesher_connectors_kit::{Failure, Transport, encode, structured};
use mesher_sdk::ToolResponse;
use mesher_sdk::http::Method;
use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::Api;
use crate::sendgrid::{
    Lookup, NameOrId, error_text, fetch, found, id_text, invalid, items, joined, not_found, plain,
    str_of,
};

/// The most contacts one upsert takes.
const MAX_CONTACTS: usize = 30_000;

/// The most emails one lookup by email takes.
const MAX_EMAILS: usize = 100;

/// The keys of which a contact needs at least one.
const IDENTIFIERS: [&str; 4] = ["email", "phone_number_id", "external_id", "anonymous_id"];

/// A section of `getMarketingSetup`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Section {
    /// Contact lists.
    Lists,
    /// Segments.
    Segments,
    /// Verified senders.
    Senders,
    /// Unsubscribe groups.
    UnsubscribeGroups,
    /// Custom field definitions.
    CustomFields,
}

impl Section {
    /// Every section, in the order the answer gives them.
    const ALL: [Self; 5] = [
        Self::Lists,
        Self::Segments,
        Self::Senders,
        Self::UnsubscribeGroups,
        Self::CustomFields,
    ];

    /// Its key in the answer.
    const fn key(self) -> &'static str {
        match self {
            Self::Lists => "lists",
            Self::Segments => "segments",
            Self::Senders => "senders",
            Self::UnsubscribeGroups => "unsubscribeGroups",
            Self::CustomFields => "customFields",
        }
    }
}

/// The input of `getMarketingSetup`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GetMarketingSetup {
    #[serde(default)]
    include: Vec<Section>,
}

/// `getMarketingSetup`: lists, segments, verified senders, unsubscribe
/// groups and custom fields, one request each; a section the key may not
/// read is named in `unavailable` instead of failing the rest.
pub fn get_marketing_setup(
    api: &Api,
    transport: &mut impl Transport,
    input: &GetMarketingSetup,
) -> Result<ToolResponse, Failure> {
    let wanted: Vec<Section> = if input.include.is_empty() {
        Section::ALL.to_vec()
    } else {
        Section::ALL
            .into_iter()
            .filter(|s| input.include.contains(s))
            .collect()
    };
    let mut out = Map::new();
    let mut unavailable = Map::new();
    for section in wanted {
        let result = match section {
            Section::Lists => Lookup::Lists.all(api, transport),
            Section::Segments => Lookup::Segments.all(api, transport),
            Section::Senders => Lookup::Senders.all(api, transport),
            Section::UnsubscribeGroups => Lookup::Groups.all(api, transport),
            Section::CustomFields => custom_fields(api, transport),
        };
        match result {
            Ok(found) => {
                out.insert(section.key().into(), Value::Array(found));
            }
            Err(Failure::Api(refused)) if refused_for_scope(&refused) => {
                unavailable.insert(section.key().into(), json!(error_text(&refused)));
            }
            Err(other) => return Err(other),
        }
    }
    if !unavailable.is_empty() {
        out.insert("unavailable".into(), Value::Object(unavailable));
    }
    structured(&Value::Object(out))
}

/// Whether a refusal is a 403: the key lacks that section's scope.
fn refused_for_scope(refused: &ToolResponse) -> bool {
    error_text(refused).starts_with("SendGrid answered 403")
}

/// The custom field definitions: `[{id, name, field_type}]`.
fn custom_fields(api: &Api, transport: &mut impl Transport) -> Result<Vec<Value>, Failure> {
    items(
        fetch(transport, api.get("/v3/marketing/field_definitions"))?,
        "custom_fields",
    )
}

/// The input of `saveContacts`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SaveContacts {
    contacts: Vec<Map<String, Value>>,
    #[serde(default)]
    lists: Vec<NameOrId>,
}

/// `saveContacts`: adds or updates contacts (matched by email or another
/// identifier), into lists named or by id (a name that is not a list yet
/// becomes one), with custom fields by name.
pub fn save_contacts(
    api: &Api,
    transport: &mut impl Transport,
    input: SaveContacts,
) -> Result<ToolResponse, Failure> {
    let SaveContacts {
        mut contacts,
        lists,
    } = input;
    if contacts.is_empty() || contacts.len() > MAX_CONTACTS {
        return Err(invalid(format!(
            "contacts takes 1 to {MAX_CONTACTS} contacts, not {}",
            contacts.len()
        )));
    }
    for (at, contact) in contacts.iter().enumerate() {
        let identified = IDENTIFIERS.iter().any(|key| {
            contact
                .get(*key)
                .and_then(Value::as_str)
                .is_some_and(|v| !v.trim().is_empty())
        });
        if !identified {
            return Err(invalid(format!(
                "contacts[{at}] needs one of {}",
                IDENTIFIERS.join(", ")
            )));
        }
    }
    let named_fields = contacts.iter().any(|contact| {
        contact
            .get("custom_fields")
            .and_then(Value::as_object)
            .is_some_and(|fields| !fields.is_empty())
    });
    if named_fields {
        let definitions = custom_fields(api, transport)?;
        for contact in &mut contacts {
            if let Some(Value::Object(fields)) = contact.get_mut("custom_fields") {
                *fields = by_field_id(&definitions, std::mem::take(fields))?;
            }
        }
    }
    let lists = list_ids(api, transport, &lists)?;
    let ids: Vec<&str> = lists.iter().map(|list| str_of(list, "id")).collect();
    let body = if ids.is_empty() {
        json!({ "contacts": contacts })
    } else {
        json!({ "list_ids": ids, "contacts": contacts })
    };
    let job: Value = fetch(
        transport,
        api.send(Method::Put, "/v3/marketing/contacts", &body),
    )?;
    structured(&json!({
        "jobId": job.get("job_id"),
        "contacts": contacts.len(),
        "lists": lists,
    }))
}

/// `fields` keyed by custom field id: a key that is a field's id stays, a
/// field's name becomes its id.
fn by_field_id(
    definitions: &[Value],
    fields: Map<String, Value>,
) -> Result<Map<String, Value>, Failure> {
    fields
        .into_iter()
        .map(|(key, value)| {
            let wanted = NameOrId::Name(key.clone());
            if let Some(field) = definitions.iter().find(|d| wanted.matches(d, &["name"])) {
                return Ok((id_text(field), value));
            }
            let names = definitions
                .iter()
                .map(|d| format!("{} ({})", str_of(d, "name"), id_text(d)))
                .collect::<Vec<_>>()
                .join(", ");
            Err(not_found(format!(
                "no custom field {key:?}: create it in SendGrid first; there is: {names}"
            )))
        })
        .collect()
}

/// The lists `wanted` names, each `{id, name, created}`: ids as they
/// are, names looked up, and a name no list has created as a list.
fn list_ids(
    api: &Api,
    transport: &mut impl Transport,
    wanted: &[NameOrId],
) -> Result<Vec<Value>, Failure> {
    if wanted.is_empty() {
        return Ok(Vec::new());
    }
    let existing = if wanted.iter().all(NameOrId::is_uuid) {
        Vec::new()
    } else {
        Lookup::Lists.all(api, transport)?
    };
    let mut out = Vec::new();
    for item in wanted {
        if let Some(list) = existing.iter().find(|l| item.matches(l, &["name"])) {
            out.push(
                json!({ "id": id_text(list), "name": str_of(list, "name"), "created": false }),
            );
        } else if item.is_uuid() {
            out.push(json!({ "id": item.shown(), "name": null, "created": false }));
        } else {
            let name = item.shown();
            if name.is_empty() || name.chars().count() > 100 {
                return Err(invalid("a list's name is 1 to 100 characters"));
            }
            let list: Value = fetch(
                transport,
                api.send(
                    Method::Post,
                    "/v3/marketing/lists",
                    &json!({ "name": name }),
                ),
            )?;
            out.push(
                json!({ "id": id_text(&list), "name": str_of(&list, "name"), "created": true }),
            );
        }
    }
    Ok(out)
}

/// The input of `findContacts`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FindContacts {
    emails: Option<Vec<String>>,
    query: Option<String>,
}

/// `findContacts`: contacts by email (primary or alternate), or the
/// first 50 an SGQL query matches.
pub fn find_contacts(
    api: &Api,
    transport: &mut impl Transport,
    input: FindContacts,
) -> Result<ToolResponse, Failure> {
    match (input.emails, input.query) {
        (Some(emails), None) => {
            let (contacts, missing) = by_email(api, transport, &emails)?;
            structured(&json!({
                "contacts": contacts,
                "total": contacts.len(),
                "notFound": missing,
            }))
        }
        (None, Some(query)) if !query.trim().is_empty() => {
            let page: Value = fetch(
                transport,
                api.send(
                    Method::Post,
                    "/v3/marketing/contacts/search",
                    &json!({ "query": query.trim() }),
                ),
            )?;
            let total = page.get("contact_count").cloned().unwrap_or(json!(0));
            structured(&json!({
                "contacts": items(page, "result")?,
                "total": total,
                "notFound": [],
            }))
        }
        _ => Err(invalid(
            "give emails (up to 100) or an SGQL query, such as \
             \"email LIKE '%@example.com' AND CONTAINS(list_ids, '<list id>')\"",
        )),
    }
}

/// The contacts with these emails, in their order, and the emails no
/// contact has.
fn by_email(
    api: &Api,
    transport: &mut impl Transport,
    emails: &[String],
) -> Result<(Vec<Value>, Vec<String>), Failure> {
    let emails: Vec<String> = emails
        .iter()
        .map(|email| email.trim().to_owned())
        .filter(|email| !email.is_empty())
        .collect();
    if emails.is_empty() || emails.len() > MAX_EMAILS {
        return Err(invalid(format!(
            "emails takes 1 to {MAX_EMAILS} addresses, not {}",
            emails.len()
        )));
    }
    let request = api.send(
        Method::Post,
        "/v3/marketing/contacts/search/emails",
        &json!({ "emails": emails }),
    );
    // SendGrid answers 404 when no address matches.
    let Some(response) = found(transport, request)? else {
        return Ok((Vec::new(), emails));
    };
    let page: Value = crate::sendgrid::decode(&response.body)?;
    let result = page.get("result").and_then(Value::as_object);
    let mut contacts = Vec::new();
    let mut missing = Vec::new();
    for email in emails {
        let contact = result.and_then(|r| {
            r.iter()
                .find(|(key, _)| key.eq_ignore_ascii_case(&email))
                .and_then(|(_, entry)| entry.get("contact"))
        });
        match contact {
            Some(contact) => contacts.push(plain(contact.clone())),
            None => missing.push(email),
        }
    }
    Ok((contacts, missing))
}

/// The input of `removeContacts`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct RemoveContacts {
    #[serde(default)]
    emails: Vec<String>,
    #[serde(default)]
    contact_ids: Vec<String>,
    list: Option<NameOrId>,
}

/// `removeContacts`: takes contacts (by email or id) off a list, or with
/// no list deletes them from Marketing Campaigns.
pub fn remove_contacts(
    api: &Api,
    transport: &mut impl Transport,
    input: &RemoveContacts,
) -> Result<ToolResponse, Failure> {
    if input.emails.is_empty() == input.contact_ids.is_empty() {
        return Err(invalid("give emails or contactIds, one of them"));
    }
    let (ids, missing) = if input.emails.is_empty() {
        let ids: Vec<String> = input
            .contact_ids
            .iter()
            .map(|id| id.trim().to_owned())
            .filter(|id| !id.is_empty())
            .collect();
        if ids.is_empty() {
            return Err(invalid("contactIds are blank"));
        }
        (ids, Vec::new())
    } else {
        let (contacts, missing) = by_email(api, transport, &input.emails)?;
        (contacts.iter().map(id_text).collect(), missing)
    };
    if ids.is_empty() {
        return Err(not_found(format!(
            "no contact has any of these emails: {}",
            missing.join(", ")
        )));
    }
    let (job, list): (Value, Value) = if let Some(wanted) = &input.list {
        let list = Lookup::Lists
            .resolve(api, transport, std::slice::from_ref(wanted))?
            .remove(0);
        let path = format!(
            "/v3/marketing/lists/{}/contacts?contact_ids={}",
            encode(&id_text(&list)),
            joined(&ids)
        );
        let job = fetch(transport, api.delete(&path))?;
        (
            job,
            json!({ "id": id_text(&list), "name": list.get("name") }),
        )
    } else {
        let path = format!("/v3/marketing/contacts?ids={}", joined(&ids));
        (fetch(transport, api.delete(&path))?, Value::Null)
    };
    structured(&json!({
        "jobId": job.get("job_id"),
        "action": if list.is_null() { "deleted" } else { "removedFromList" },
        "list": list,
        "contactIds": ids,
        "notFound": missing,
    }))
}

/// The input of `getContactJob`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct GetContactJob {
    job_id: String,
}

/// `getContactJob`: how a contacts upsert or deletion went.
pub fn get_contact_job(
    api: &Api,
    transport: &mut impl Transport,
    input: &GetContactJob,
) -> Result<ToolResponse, Failure> {
    let id = input.job_id.trim();
    if id.is_empty() {
        return Err(invalid(
            "jobId is the job_id saveContacts or removeContacts gave",
        ));
    }
    let job: Value = fetch(
        transport,
        api.get(&format!("/v3/marketing/contacts/imports/{}", encode(id))),
    )?;
    structured(&plain(job))
}
