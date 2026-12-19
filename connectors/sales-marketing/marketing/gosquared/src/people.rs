// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! People CRM (People API) and what GoSquared records about people
//! (Tracking API): searching people and smart groups, a person's profile,
//! events and devices, the fields filters take, setting properties,
//! deleting a person, and tracking events and transactions.

use mesher_connectors_kit::time::parse_time;
use mesher_connectors_kit::{Failure, Transport, encode, structured};
use mesher_sdk::ToolResponse;
use mesher_sdk::http::Method;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::{
    Client, Query, bounded, compact, invalid, items, listish, next_offset, query, required,
    sections, total,
};

/// `searchPeople`' input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct SearchPeople {
    site_token: Option<String>,
    query: Option<String>,
    filters: Option<Value>,
    smart_group: Option<String>,
    fields: Option<Vec<String>>,
    sort: Option<String>,
    limit: Option<u32>,
    offset: Option<u32>,
}

/// People who match a search, filters or a smart group, a page at a time.
pub(crate) fn search_people(
    client: &mut Client<'_, impl Transport>,
    args: &SearchPeople,
) -> Result<ToolResponse, Failure> {
    let (path, params, limit, offset) = search_request(args)?;
    let site = client.site(args.site_token.as_deref())?;
    let body = client.get(&path, Some(&site), &params)?;
    let people: Vec<Value> = items(&body).into_iter().map(compact).collect();
    let total = total(&body);
    let next = next_offset(offset, limit, people.len(), total);
    structured(&compact(json!({
        "siteToken": site,
        "total": total,
        "count": people.len(),
        "people": people,
        "nextOffset": next,
    })))
}

/// The path and query of a search, with its limit and offset.
///
/// # Errors
///
/// [`Failure::Connector`] for filters that are not a list, filters beside a
/// smart group, a blank sort or smart group, or a limit out of range.
fn search_request(args: &SearchPeople) -> Result<(String, Query, u32, u32), Failure> {
    let limit = bounded("limit", args.limit, 20, 1, 250)?;
    let offset = args.offset.unwrap_or(0);
    let mut params = Query::new();
    if let Some(text) = &args.query {
        params.push(("query".to_owned(), text.clone()));
    }
    let path = match &args.smart_group {
        Some(group) => {
            if args.filters.is_some() {
                return Err(invalid(
                    "a smart group has its own filters: give filters or smartGroup, not both",
                ));
            }
            let group = required("smartGroup", group)?;
            format!("people/v1/smartgroups/{}/people", encode(&group))
        }
        None => "people/v1/people".to_owned(),
    };
    if let Some(filters) = &args.filters {
        if !filters.is_array() {
            return Err(invalid(
                "filters must be a list such as [{\"key\":\"property\",\"path\":\"email\",\
                 \"operator\":\"contains\",\"value\":\"example.com\"}]",
            ));
        }
        params.push(("filters".to_owned(), filters.to_string()));
    }
    if let Some(fields) = &args.fields {
        params.push(("fields".to_owned(), fields.join(",")));
    }
    if let Some(sort) = &args.sort {
        params.push(("sort".to_owned(), required("sort", sort)?));
    }
    params.push(("limit".to_owned(), format!("{offset},{limit}")));
    Ok((path, params, limit, offset))
}

/// `getPerson`'s input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct GetPerson {
    site_token: Option<String>,
    person_id: String,
    events: Option<u32>,
    from: Option<String>,
    to: Option<String>,
    devices: Option<bool>,
}

/// A person's profile, with their latest events and their devices.
pub(crate) fn get_person(
    client: &mut Client<'_, impl Transport>,
    args: &GetPerson,
    today: i64,
) -> Result<ToolResponse, Failure> {
    let person = required("personId", &args.person_id)?;
    let events = bounded("events", args.events, 20, 0, 250)?;
    let dates = crate::range(args.from.as_deref(), args.to.as_deref(), today)?;
    let site = client.site(args.site_token.as_deref())?;
    let base = format!("people/v1/people/{}", encode(&person));
    let profile = client.get(&base, Some(&site), &Query::new())?;
    let mut out = Map::from_iter([
        ("siteToken".to_owned(), Value::String(site.clone())),
        ("person".to_owned(), profile),
    ]);
    if events > 0 {
        let mut params = dates;
        params.push(("limit".to_owned(), format!("0,{events}")));
        let feed = client.get(&format!("{base}/feed"), Some(&site), &params)?;
        out.insert("events".to_owned(), Value::Array(items(&feed)));
    }
    if args.devices == Some(true) {
        let devices = client.get(
            &format!("{base}/devices"),
            Some(&site),
            &query([("limit", "0,50".to_owned())]),
        )?;
        out.insert("devices".to_owned(), Value::Array(items(&devices)));
    }
    structured(&compact(Value::Object(out)))
}

/// `listPeopleFields`' input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct ListPeopleFields {
    site_token: Option<String>,
}

/// The smart groups, property types and event types of People CRM, in one
/// request.
pub(crate) fn list_people_fields(
    client: &mut Client<'_, impl Transport>,
    args: &ListPeopleFields,
) -> Result<ToolResponse, Failure> {
    let site = client.site(args.site_token.as_deref())?;
    let names = ["smartgroups", "propertyTypes", "eventTypes"];
    let body = client.get(
        "people/v1/smartgroups,propertyTypes,eventTypes",
        Some(&site),
        &Query::new(),
    )?;
    let found = sections(body, &names);
    structured(&json!({
        "siteToken": site,
        "smartGroups": listish(&found["smartgroups"]),
        "propertyTypes": listish(&found["propertyTypes"]),
        "eventTypes": listish(&found["eventTypes"]),
    }))
}

/// Who a tracked action is about: `personId`, else `email:` and the email.
///
/// # Errors
///
/// [`Failure::Connector`] for a blank id or email.
fn person(person_id: Option<&str>, email: Option<&str>) -> Result<Option<String>, Failure> {
    if let Some(id) = person_id {
        return required("personId", id).map(Some);
    }
    match email {
        Some(email) => Ok(Some(format!("email:{}", required("email", email)?))),
        None => Ok(None),
    }
}

/// `timestamp` when it is an ISO 8601 date or date-time.
///
/// # Errors
///
/// [`Failure::Connector`] for anything else.
fn timestamp(given: Option<&str>) -> Result<Option<String>, Failure> {
    let Some(given) = given else {
        return Ok(None);
    };
    let given = given.trim();
    if given.contains('-') && parse_time(given).is_some() {
        Ok(Some(given.to_owned()))
    } else {
        Err(invalid(format!(
            "timestamp {given:?} is not an ISO 8601 date-time such as 2026-12-01T09:30:00Z"
        )))
    }
}

/// `updatePerson`'s input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct UpdatePerson {
    site_token: Option<String>,
    person_id: Option<String>,
    email: Option<String>,
    properties: Option<Map<String, Value>>,
}

/// Sets a person's properties, creating the person when GoSquared has none
/// with that id.
pub(crate) fn update_person(
    client: &mut Client<'_, impl Transport>,
    args: &UpdatePerson,
) -> Result<ToolResponse, Failure> {
    let who = person(args.person_id.as_deref(), args.email.as_deref())?
        .ok_or_else(|| invalid("name the person with personId or email"))?;
    let mut properties = args.properties.clone().unwrap_or_default();
    if let Some(email) = &args.email {
        properties
            .entry("email")
            .or_insert_with(|| Value::String(email.trim().to_owned()));
    }
    if properties.is_empty() {
        return Err(invalid(
            "properties is empty: give at least one, such as {\"name\": \"Ada Lovelace\"}",
        ));
    }
    let site = client.site(args.site_token.as_deref())?;
    let body = json!({ "person_id": who, "properties": properties });
    client.call(
        Method::Post,
        "tracking/v1/properties",
        Some(&site),
        &Query::new(),
        Some(&body),
    )?;
    let keys: Vec<&String> = properties.keys().collect();
    structured(&json!({ "siteToken": site, "personId": who, "properties": keys }))
}

/// `deletePerson`'s input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct DeletePerson {
    site_token: Option<String>,
    person_id: String,
    blacklist: Option<bool>,
}

/// Deletes a person's profile and data, optionally keeping them out for
/// good.
pub(crate) fn delete_person(
    client: &mut Client<'_, impl Transport>,
    args: &DeletePerson,
) -> Result<ToolResponse, Failure> {
    let who = required("personId", &args.person_id)?;
    let blacklist = args.blacklist.unwrap_or(false);
    let params = if blacklist {
        query([("blacklist", "true".to_owned())])
    } else {
        Query::new()
    };
    let site = client.site(args.site_token.as_deref())?;
    client.call(
        Method::Delete,
        &format!("people/v1/people/{}", encode(&who)),
        Some(&site),
        &params,
        None,
    )?;
    structured(&json!({
        "siteToken": site,
        "personId": who,
        "deleted": true,
        "blacklisted": blacklist,
    }))
}

/// `trackEvent`'s input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct TrackEvent {
    site_token: Option<String>,
    name: String,
    data: Option<Map<String, Value>>,
    person_id: Option<String>,
    email: Option<String>,
    visitor_id: Option<String>,
    timestamp: Option<String>,
}

/// Records an event, for a person or anonymously.
pub(crate) fn track_event(
    client: &mut Client<'_, impl Transport>,
    args: &TrackEvent,
) -> Result<ToolResponse, Failure> {
    let name = required("name", &args.name)?;
    let who = person(args.person_id.as_deref(), args.email.as_deref())?;
    let at = timestamp(args.timestamp.as_deref())?;
    let site = client.site(args.site_token.as_deref())?;
    let body = compact(json!({
        "event": { "name": name, "data": args.data },
        "person_id": who,
        "visitor_id": args.visitor_id,
        "timestamp": at,
    }));
    client.call(
        Method::Post,
        "tracking/v1/event",
        Some(&site),
        &Query::new(),
        Some(&body),
    )?;
    structured(&compact(json!({
        "siteToken": site,
        "event": name,
        "personId": who,
        "visitorId": args.visitor_id,
        "timestamp": at,
    })))
}

/// An item of a transaction.
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Item {
    name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    price: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    quantity: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    revenue: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    categories: Option<Vec<String>>,
}

impl Item {
    /// What the item brought in: its revenue, else price times quantity
    /// (GoSquared's defaults: price 0, quantity 1).
    fn total(&self) -> f64 {
        self.revenue
            .unwrap_or_else(|| self.price.unwrap_or(0.0) * self.quantity.unwrap_or(1.0))
    }
}

/// `trackTransaction`'s input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct TrackTransaction {
    site_token: Option<String>,
    transaction_id: Option<String>,
    items: Option<Vec<Item>>,
    revenue: Option<f64>,
    quantity: Option<f64>,
    person_id: Option<String>,
    email: Option<String>,
    visitor_id: Option<String>,
    timestamp: Option<String>,
}

/// Records a purchase for Ecommerce and People CRM.
pub(crate) fn track_transaction(
    client: &mut Client<'_, impl Transport>,
    args: &TrackTransaction,
) -> Result<ToolResponse, Failure> {
    let items = args.items.clone().unwrap_or_default();
    if items.is_empty() && args.revenue.is_none() {
        return Err(invalid("give the items bought, or the revenue"));
    }
    if let Some(item) = items.iter().find(|item| item.name.trim().is_empty()) {
        return Err(invalid(format!("an item has no name: {item:?}")));
    }
    let who = person(args.person_id.as_deref(), args.email.as_deref())?;
    let at = timestamp(args.timestamp.as_deref())?;
    let site = client.site(args.site_token.as_deref())?;
    let revenue = args
        .revenue
        .unwrap_or_else(|| items.iter().map(Item::total).sum());
    let listed = (!items.is_empty()).then_some(&items);
    let body = compact(json!({
        "transaction": {
            "id": args.transaction_id,
            "revenue": args.revenue,
            "quantity": args.quantity,
            "items": listed,
        },
        "person_id": who,
        "visitor_id": args.visitor_id,
        "timestamp": at,
    }));
    client.call(
        Method::Post,
        "tracking/v1/transaction",
        Some(&site),
        &Query::new(),
        Some(&body),
    )?;
    structured(&compact(json!({
        "siteToken": site,
        "transactionId": args.transaction_id,
        "revenue": revenue,
        "items": items.len(),
        "personId": who,
        "timestamp": at,
    })))
}
