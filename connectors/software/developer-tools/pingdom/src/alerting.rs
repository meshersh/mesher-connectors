// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! Who gets alerts: contacts (`/alerting/contacts`) with their email and
//! SMS targets, and teams of contacts (`/alerting/teams`). Pingdom's PUT
//! replaces a contact's or team's every field, so changes read the current
//! one first and write back what they do not change.

use mesher_connectors_kit::{Failure, Transport, structured};
use mesher_sdk::ToolResponse;
use mesher_sdk::http::Method;
use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::{Client, Query, int, invalid, list, put, required, upstream};

/// `listContacts`' input: nothing.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Nothing {}

/// Every contact with their targets and teams, and every team with its
/// members.
pub(crate) fn list_contacts(
    client: &mut Client<'_, impl Transport>,
    _args: &Nothing,
) -> Result<ToolResponse, Failure> {
    let contacts = client.get("alerting/contacts", &Query::new())?;
    let teams = client.get("alerting/teams", &Query::new())?;
    let contacts: Vec<Value> = list(&contacts["contacts"]).iter().map(contact_of).collect();
    let teams: Vec<Value> = list(&teams["teams"]).iter().map(team_of).collect();
    structured(&json!({ "contacts": contacts, "teams": teams }))
}

/// A contact as answers show it: targets by medium, severities in lower
/// case.
fn contact_of(contact: &Value) -> Value {
    let mut out = Map::new();
    put(&mut out, "id", int(&contact["id"]).map(|id| json!(id)));
    for key in ["name", "type", "owner", "paused"] {
        put(&mut out, key, contact.get(key).cloned());
    }
    let targets = &contact["notification_targets"];
    let severity = |target: &Value| {
        json!(
            target["severity"]
                .as_str()
                .unwrap_or_default()
                .to_lowercase()
        )
    };
    let emails: Vec<Value> = list(&targets["email"])
        .iter()
        .map(|t| json!({ "address": t["address"], "severity": severity(t) }))
        .collect();
    let phones: Vec<Value> = list(&targets["sms"])
        .iter()
        .map(|t| {
            json!({
                "countryCode": t["country_code"],
                "number": t["number"],
                "provider": t["provider"],
                "severity": severity(t),
            })
        })
        .collect();
    let devices: Vec<Value> = list(&targets["apns"])
        .iter()
        .map(|t| json!({ "platform": "ios", "name": t["device_name"], "severity": severity(t) }))
        .chain(
            list(&targets["agcm"])
                .iter()
                .map(|t| json!({ "platform": "android", "severity": severity(t) })),
        )
        .collect();
    out.insert("emails".into(), Value::Array(emails));
    out.insert("phones".into(), Value::Array(phones));
    out.insert("devices".into(), Value::Array(devices));
    put(&mut out, "teams", contact.get("teams").cloned());
    Value::Object(out)
}

/// A team as answers show it.
fn team_of(team: &Value) -> Value {
    let mut out = Map::new();
    put(&mut out, "id", int(&team["id"]).map(|id| json!(id)));
    put(&mut out, "name", team.get("name").cloned());
    out.insert(
        "members".into(),
        Value::Array(list(&team["members"]).to_vec()),
    );
    Value::Object(out)
}

/// An email target agents give.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct Email {
    address: String,
    severity: Option<String>,
}

/// A phone (SMS) target agents give.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct Phone {
    number: String,
    country_code: String,
    provider: Option<String>,
    severity: Option<String>,
}

/// The SMS providers Pingdom sends through.
const PROVIDERS: [&str; 4] = ["nexmo", "bulksms", "esendex", "cellsynt"];

/// `saveContact`'s input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct SaveContact {
    contact_id: Option<u64>,
    name: Option<String>,
    paused: Option<bool>,
    emails: Option<Vec<Email>>,
    phones: Option<Vec<Phone>>,
}

/// Pingdom's severities for one target: `high`, `low` or `both` (the
/// default, two targets).
fn severities(given: Option<&str>) -> Result<&'static [&'static str], Failure> {
    match given.unwrap_or("both") {
        "both" => Ok(&["HIGH", "LOW"]),
        "high" => Ok(&["HIGH"]),
        "low" => Ok(&["LOW"]),
        other => Err(invalid(format!(
            "severity {other:?} is not one of high, low, both"
        ))),
    }
}

/// The email targets, in Pingdom's shape.
fn email_targets(emails: &[Email]) -> Result<Vec<Value>, Failure> {
    let mut out = Vec::new();
    for email in emails {
        let address = required("emails[].address", &email.address)?;
        if !address.contains('@') {
            return Err(invalid(format!("{address:?} is not an email address")));
        }
        for severity in severities(email.severity.as_deref())? {
            out.push(json!({ "severity": severity, "address": address }));
        }
    }
    Ok(out)
}

/// The SMS targets, in Pingdom's shape.
fn phone_targets(phones: &[Phone]) -> Result<Vec<Value>, Failure> {
    let mut out = Vec::new();
    for phone in phones {
        let number: String = phone.number.chars().filter(char::is_ascii_digit).collect();
        let country = phone.country_code.trim().trim_start_matches('+');
        if number.is_empty() || country.is_empty() || !country.bytes().all(|b| b.is_ascii_digit()) {
            return Err(invalid(format!(
                "phone {:?} with countryCode {:?}: give the number's digits and the \
                 country's calling code (46, 1)",
                phone.number, phone.country_code
            )));
        }
        let provider = phone.provider.as_deref().unwrap_or("nexmo");
        if !PROVIDERS.contains(&provider) {
            return Err(invalid(format!(
                "provider {provider:?} is not one of {}",
                PROVIDERS.join(", ")
            )));
        }
        for severity in severities(phone.severity.as_deref())? {
            out.push(json!({
                "severity": severity,
                "country_code": country,
                "number": number,
                "provider": provider,
            }));
        }
    }
    Ok(out)
}

/// A new contact, or changes to one (the fields given; targets given
/// replace those of that medium), answered as `listContacts` shows it.
pub(crate) fn save_contact(
    client: &mut Client<'_, impl Transport>,
    args: &SaveContact,
) -> Result<ToolResponse, Failure> {
    let name = args
        .name
        .as_deref()
        .map(|n| required("name", n))
        .transpose()?;
    let emails = args.emails.as_deref().map(email_targets).transpose()?;
    let phones = args.phones.as_deref().map(phone_targets).transpose()?;
    let Some(id) = args.contact_id else {
        let Some(name) = name else {
            return Err(invalid("name is missing: a new contact needs one"));
        };
        let mut targets = Map::new();
        put(&mut targets, "email", emails.map(Value::Array));
        put(&mut targets, "sms", phones.map(Value::Array));
        if targets.values().all(|t| list(t).is_empty()) {
            return Err(invalid(
                "a new contact needs at least one target: emails or phones",
            ));
        }
        let body = json!({
            "name": name,
            "paused": args.paused.unwrap_or(false),
            "notification_targets": targets,
        });
        let created = client.call(
            Method::Post,
            "alerting/contacts",
            &Query::new(),
            Some(&body),
        )?;
        let id =
            int(&created["contact"]["id"]).ok_or_else(|| upstream("no id for the new contact"))?;
        let contact = client.get(&format!("alerting/contacts/{id}"), &Query::new())?;
        return structured(&json!({ "contact": contact_of(&contact["contact"]) }));
    };
    if name.is_none() && args.paused.is_none() && emails.is_none() && phones.is_none() {
        return Err(invalid(
            "nothing to change: give name, paused, emails or phones",
        ));
    }
    let path = format!("alerting/contacts/{id}");
    let current = client.get(&path, &Query::new())?;
    let current = &current["contact"];
    let mut targets = current["notification_targets"]
        .as_object()
        .cloned()
        .unwrap_or_default();
    put(&mut targets, "email", emails.map(Value::Array));
    put(&mut targets, "sms", phones.map(Value::Array));
    let body = json!({
        "name": name.map_or_else(|| current["name"].clone(), Value::String),
        "paused": args.paused.map_or_else(|| current["paused"].clone(), Value::Bool),
        "notification_targets": targets,
    });
    let saved = client.call(Method::Put, &path, &Query::new(), Some(&body))?;
    structured(&json!({ "contact": contact_of(&saved["contact"]) }))
}

/// `saveTeam`'s input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct SaveTeam {
    team_id: Option<u64>,
    name: Option<String>,
    member_ids: Option<Vec<u64>>,
    add_member_ids: Option<Vec<u64>>,
    remove_member_ids: Option<Vec<u64>>,
}

/// A new team, or changes to one (its name, or its members: all of them,
/// or some added and removed), answered as `listContacts` shows it.
pub(crate) fn save_team(
    client: &mut Client<'_, impl Transport>,
    args: &SaveTeam,
) -> Result<ToolResponse, Failure> {
    let name = args
        .name
        .as_deref()
        .map(|n| required("name", n))
        .transpose()?;
    let add = args.add_member_ids.clone().unwrap_or_default();
    let remove = args.remove_member_ids.clone().unwrap_or_default();
    let Some(id) = args.team_id else {
        let Some(name) = name else {
            return Err(invalid("name is missing: a new team needs one"));
        };
        if !remove.is_empty() {
            return Err(invalid("a new team has no members to remove"));
        }
        let members = merged(args.member_ids.clone().unwrap_or_default(), &add, &[]);
        let body = json!({ "name": name, "member_ids": members });
        let created = client.call(Method::Post, "alerting/teams", &Query::new(), Some(&body))?;
        let id = int(&created["team"]["id"]).ok_or_else(|| upstream("no id for the new team"))?;
        let team = client.get(&format!("alerting/teams/{id}"), &Query::new())?;
        return structured(&json!({ "team": team_of(&team["team"]) }));
    };
    if name.is_none() && args.member_ids.is_none() && add.is_empty() && remove.is_empty() {
        return Err(invalid(
            "nothing to change: give name, memberIds, addMemberIds or removeMemberIds",
        ));
    }
    let path = format!("alerting/teams/{id}");
    let current = client.get(&path, &Query::new())?;
    let current = &current["team"];
    let members = args.member_ids.clone().unwrap_or_else(|| {
        list(&current["members"])
            .iter()
            .filter_map(|member| int(&member["id"]).and_then(|id| u64::try_from(id).ok()))
            .collect()
    });
    let body = json!({
        "name": name.map_or_else(|| current["name"].clone(), Value::String),
        "member_ids": merged(members, &add, &remove),
    });
    let saved = client.call(Method::Put, &path, &Query::new(), Some(&body))?;
    structured(&json!({ "team": team_of(&saved["team"]) }))
}

/// `members` with `add` (once each) and without `remove`.
fn merged(mut members: Vec<u64>, add: &[u64], remove: &[u64]) -> Vec<u64> {
    for id in add {
        if !members.contains(id) {
            members.push(*id);
        }
    }
    members.retain(|id| !remove.contains(id));
    members
}

/// `deleteContacts`' input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct DeleteContacts {
    contact_ids: Option<Vec<u64>>,
    team_ids: Option<Vec<u64>>,
}

/// Deletes contacts and teams, saying for each whether it worked.
pub(crate) fn delete_contacts(
    client: &mut Client<'_, impl Transport>,
    args: &DeleteContacts,
) -> Result<ToolResponse, Failure> {
    let contacts = args.contact_ids.clone().unwrap_or_default();
    let teams = args.team_ids.clone().unwrap_or_default();
    if contacts.is_empty() && teams.is_empty() {
        return Err(invalid("name what to delete: contactIds or teamIds"));
    }
    let mut results = Vec::new();
    for (kind, path, ids) in [
        ("contact", "alerting/contacts", contacts),
        ("team", "alerting/teams", teams),
    ] {
        for id in ids {
            let outcome =
                client.attempt(Method::Delete, &format!("{path}/{id}"), &Query::new(), None)?;
            let mut out = Map::new();
            out.insert("id".into(), json!(id));
            out.insert("kind".into(), json!(kind));
            match outcome {
                Ok(_) => {
                    out.insert("deleted".into(), json!(true));
                }
                Err(refusal) => {
                    out.insert("error".into(), json!(refusal));
                }
            }
            results.push(Value::Object(out));
        }
    }
    let deleted = results.iter().filter(|r| r.get("error").is_none()).count();
    structured(&json!({ "deleted": deleted, "results": results }))
}
