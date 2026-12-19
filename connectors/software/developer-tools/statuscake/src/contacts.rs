// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! Contact groups, which checks alert (emails, mobile numbers, integrations
//! and a webhook): list, create or change, delete; and the monitoring
//! locations checks run from.

use mesher_connectors_kit::{Failure, Transport};
use mesher_sdk::http::Method;
use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::checks::{deleted, trimmed};
use crate::{Client, Form, Id, Query, id_list, invalid, list, object, outcome, required, save};

/// `listContactGroups`' input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct ListGroups {
    search: Option<String>,
}

/// Every contact group, or those whose name holds `search`.
pub(crate) fn list_groups(
    client: &mut Client<'_, impl Transport>,
    args: &ListGroups,
) -> Result<Map<String, Value>, Failure> {
    let search = args
        .search
        .as_deref()
        .map_or_default(|text| text.trim().to_lowercase());
    let (items, truncated) = client.pages("contact-groups", &Query::new())?;
    let groups: Vec<Value> = items
        .iter()
        .map(|item| Value::Object(object(item)))
        .filter(|group| {
            group["name"]
                .as_str()
                .unwrap_or_default()
                .to_lowercase()
                .contains(&search)
        })
        .collect();
    let mut out = Map::new();
    out.insert("total".into(), json!(groups.len()));
    out.insert("groups".into(), Value::Array(groups));
    if truncated {
        out.insert("truncated".into(), json!(true));
    }
    Ok(out)
}

/// `saveContactGroup`'s input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct SaveGroup {
    group_id: Option<Id>,
    name: Option<String>,
    email_addresses: Option<Vec<String>>,
    mobile_numbers: Option<Vec<String>>,
    integrations: Option<Vec<Id>>,
    ping_url: Option<String>,
}

/// Creates a contact group (no `groupId`) or changes what is given of one
/// (a list given replaces the old one), and answers it.
pub(crate) fn save_group(
    client: &mut Client<'_, impl Transport>,
    args: &SaveGroup,
) -> Result<Map<String, Value>, Failure> {
    let id = args
        .group_id
        .as_ref()
        .map(|id| id.digits("groupId"))
        .transpose()?;
    let mut form = Form::default();
    if let Some(name) = &args.name {
        form.text("name", required("name", name)?);
    }
    if let Some(emails) = &args.email_addresses {
        let emails = trimmed(emails);
        if let Some(bad) = emails.iter().find(|email| !email.contains('@')) {
            return Err(invalid(format!(
                "emailAddresses holds {bad:?}, not an address"
            )));
        }
        form.list("email_addresses", &emails);
    }
    if let Some(numbers) = &args.mobile_numbers {
        let numbers: Vec<String> = trimmed(numbers)
            .iter()
            .map(|number| number.trim_start_matches('+').replace([' ', '-'], ""))
            .collect();
        if let Some(bad) = numbers
            .iter()
            .find(|number| !number.bytes().all(|byte| byte.is_ascii_digit()))
        {
            return Err(invalid(format!(
                "mobileNumbers holds {bad:?}: give numbers in international format, such as \
                 447712345678"
            )));
        }
        form.list("mobile_numbers", &numbers);
    }
    if let Some(integrations) = &args.integrations {
        let ids = integrations
            .iter()
            .map(|id| id.digits("integrations"))
            .collect::<Result<Vec<_>, _>>()?;
        form.list("integrations", &ids);
    }
    if let Some(url) = &args.ping_url {
        let url = url.trim();
        if !url.is_empty() && !url.starts_with("https://") && !url.starts_with("http://") {
            return Err(invalid(format!(
                "pingUrl {url:?} must be an http(s) URL (or empty, to remove it)"
            )));
        }
        form.text("ping_url", url);
    }
    if id.is_none() && args.name.is_none() {
        return Err(invalid(
            "a new contact group needs a name (give groupId to change one)",
        ));
    }
    save(
        client,
        "contact-groups",
        id.as_deref(),
        &form,
        "group",
        &|data| Value::Object(object(data)),
    )
}

/// `deleteContactGroups`' input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct DeleteGroups {
    group_ids: Vec<Id>,
}

/// Deletes the contact groups given, reporting each.
pub(crate) fn delete_groups(
    client: &mut Client<'_, impl Transport>,
    args: &DeleteGroups,
) -> Result<Map<String, Value>, Failure> {
    let ids = id_list("groupIds", &args.group_ids)?;
    let mut results = Vec::new();
    for id in ids {
        let result = client.attempt(Method::Delete, &format!("contact-groups/{id}"), None)?;
        let mut item = Map::new();
        item.insert("id".into(), json!(id));
        results.push(outcome(item, result));
    }
    Ok(deleted(results))
}

/// `listLocations`' input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct ListLocations {
    kind: Option<String>,
    region_code: Option<String>,
}

/// The servers uptime or pagespeed checks run from, with their addresses
/// (to allow through a firewall) and the region codes checks take.
pub(crate) fn list_locations(
    client: &mut Client<'_, impl Transport>,
    args: &ListLocations,
) -> Result<Map<String, Value>, Failure> {
    let kind = args.kind.as_deref().map_or("uptime", str::trim);
    let (path, filter) = match kind {
        "uptime" => ("uptime-locations", "region_code"),
        "pagespeed" => ("pagespeed-locations", "location"),
        other => {
            return Err(invalid(format!(
                "kind {other:?} is not one of uptime, pagespeed"
            )));
        }
    };
    let mut query = Query::new();
    if let Some(code) = args
        .region_code
        .as_deref()
        .map(str::trim)
        .filter(|code| !code.is_empty())
    {
        query.push((filter, code.to_owned()));
    }
    let answer = client.get(path, &query)?;
    let locations: Vec<Value> = list(&answer["data"])
        .iter()
        .map(|item| Value::Object(object(item)))
        .collect();
    let mut codes: Vec<String> = locations
        .iter()
        .filter_map(|row| row["regionCode"].as_str().map(str::to_owned))
        .collect();
    codes.sort();
    codes.dedup();
    let mut out = Map::new();
    out.insert("kind".into(), json!(kind));
    out.insert("regionCodes".into(), json!(codes));
    out.insert("total".into(), json!(locations.len()));
    out.insert("locations".into(), Value::Array(locations));
    Ok(out)
}
