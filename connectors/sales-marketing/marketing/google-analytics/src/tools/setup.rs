// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! `createProperty`: a new property, with a web data stream for a site;
//! `updateProperty`: a property's settings, its data retention and a new
//! web data stream.

use mesher_connectors_kit::{Failure, Transport, structured, with_query};
use mesher_sdk::ToolResponse;
use mesher_sdk::http::Method;
use serde::Deserialize;
use serde_json::{Map, Value};

use super::properties::retention;
use super::{invalid, property, sized, stream, web_stream_body, web_url};
use crate::wire;
use crate::{Api, send_json};

/// The longest property name the API takes.
const MAX_NAME: usize = 100;

/// The longest data stream name the API takes.
const MAX_STREAM_NAME: usize = 255;

/// How long Analytics keeps event-level or user-level data.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub enum Retention {
    #[serde(rename = "TWO_MONTHS")]
    Two,
    #[serde(rename = "FOURTEEN_MONTHS")]
    Fourteen,
    #[serde(rename = "TWENTY_SIX_MONTHS")]
    TwentySix,
    #[serde(rename = "THIRTY_EIGHT_MONTHS")]
    ThirtyEight,
    #[serde(rename = "FIFTY_MONTHS")]
    Fifty,
}

impl Retention {
    /// The API's name.
    fn as_str(self) -> &'static str {
        match self {
            Self::Two => "TWO_MONTHS",
            Self::Fourteen => "FOURTEEN_MONTHS",
            Self::TwentySix => "TWENTY_SIX_MONTHS",
            Self::ThirtyEight => "THIRTY_EIGHT_MONTHS",
            Self::Fifty => "FIFTY_MONTHS",
        }
    }
}

/// A web data stream to add.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WebStream {
    url: String,
    name: Option<String>,
}

/// `createProperty`'s input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct CreateProperty {
    account: Option<String>,
    display_name: String,
    time_zone: String,
    currency_code: Option<String>,
    industry_category: Option<String>,
    website_url: Option<String>,
    stream_name: Option<String>,
}

/// `updateProperty`'s input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct UpdateProperty {
    property: Option<String>,
    display_name: Option<String>,
    time_zone: Option<String>,
    currency_code: Option<String>,
    industry_category: Option<String>,
    event_data_retention: Option<Retention>,
    user_data_retention: Option<Retention>,
    reset_user_data_on_new_activity: Option<bool>,
    add_web_stream: Option<WebStream>,
}

/// The settings fields given, as `(camelCase, snake_case, value)`.
fn settings<'a>(
    display_name: Option<&'a str>,
    time_zone: Option<&'a str>,
    currency_code: Option<&'a str>,
    industry_category: Option<&'a str>,
) -> Vec<(&'static str, &'static str, &'a str)> {
    [
        ("displayName", "display_name", display_name),
        ("timeZone", "time_zone", time_zone),
        ("currencyCode", "currency_code", currency_code),
        ("industryCategory", "industry_category", industry_category),
    ]
    .into_iter()
    .filter_map(|(camel, snake, value)| value.map(|value| (camel, snake, value)))
    .collect()
}

/// A checked web stream: its URL and name.
fn checked_stream<'a>(
    url: &'a str,
    name: Option<&'a str>,
) -> Result<(&'a str, Option<&'a str>), Failure> {
    web_url(url, "websiteUrl")?;
    if let Some(name) = name {
        sized(name, "stream name", MAX_STREAM_NAME)?;
    }
    Ok((url, name))
}

/// Adds a web stream to property `id`: the stream, or why it was refused.
fn add_stream(
    api: &Api,
    transport: &mut impl Transport,
    id: &str,
    (url, name): (&str, Option<&str>),
) -> Result<Result<Value, String>, Failure> {
    let request = send_json(
        Method::Post,
        api.admin(&format!("properties/{id}/dataStreams")),
        &web_stream_body(url, name),
    );
    Ok(wire::attempt(transport, request)?.map(|created| stream(&created)))
}

/// A new property in an account, with a web data stream when a website is
/// given.
pub fn create_property(
    api: &Api,
    transport: &mut impl Transport,
    input: &CreateProperty,
) -> Result<ToolResponse, Failure> {
    sized(&input.display_name, "displayName", MAX_NAME)?;
    sized(&input.time_zone, "timeZone", 64)?;
    let fields = settings(
        None,
        None,
        input.currency_code.as_deref(),
        input.industry_category.as_deref(),
    );
    let site = input
        .website_url
        .as_deref()
        .map(|url| checked_stream(url, input.stream_name.as_deref()))
        .transpose()?;
    if site.is_none() && input.stream_name.is_some() {
        return Err(invalid("streamName needs websiteUrl"));
    }
    let account = wire::account_id(api, transport, input.account.as_deref())?;
    let mut body = Map::new();
    body.insert(
        "parent".into(),
        Value::String(format!("accounts/{account}")),
    );
    body.insert(
        "displayName".into(),
        Value::String(input.display_name.clone()),
    );
    body.insert("timeZone".into(), Value::String(input.time_zone.clone()));
    for (camel, _, value) in fields {
        body.insert(camel.into(), Value::String(value.to_owned()));
    }
    let created = wire::fetch(
        transport,
        send_json(Method::Post, api.admin("properties"), &Value::Object(body)),
    )?;
    let mut out = property(&created);
    if let Some(site) = site {
        let id = wire::last(wire::text(&created, "/name"));
        match add_stream(api, transport, &id, site)? {
            Ok(added) => out.insert("dataStream".into(), added),
            Err(refusal) => out.insert("streamError".into(), Value::String(refusal)),
        };
    }
    structured(&Value::Object(out))
}

/// A property's settings, retention and streams, changed.
pub fn update_property(
    api: &Api,
    transport: &mut impl Transport,
    input: &UpdateProperty,
) -> Result<ToolResponse, Failure> {
    if let Some(name) = &input.display_name {
        sized(name, "displayName", MAX_NAME)?;
    }
    let fields = settings(
        input.display_name.as_deref(),
        input.time_zone.as_deref(),
        input.currency_code.as_deref(),
        input.industry_category.as_deref(),
    );
    let retained: Vec<(&str, &str, Value)> = [
        (
            "eventDataRetention",
            "event_data_retention",
            input
                .event_data_retention
                .map(|r| Value::String(r.as_str().into())),
        ),
        (
            "userDataRetention",
            "user_data_retention",
            input
                .user_data_retention
                .map(|r| Value::String(r.as_str().into())),
        ),
        (
            "resetUserDataOnNewActivity",
            "reset_user_data_on_new_activity",
            input.reset_user_data_on_new_activity.map(Value::Bool),
        ),
    ]
    .into_iter()
    .filter_map(|(camel, snake, value)| value.map(|value| (camel, snake, value)))
    .collect();
    let site = input
        .add_web_stream
        .as_ref()
        .map(|site| checked_stream(&site.url, site.name.as_deref()))
        .transpose()?;
    if fields.is_empty() && retained.is_empty() && site.is_none() {
        return Err(invalid(
            "nothing to change: give a setting, a data retention or addWebStream",
        ));
    }
    let id = wire::property_id(api, transport, input.property.as_deref())?;
    let mut out = Map::new();
    out.insert("propertyId".into(), Value::String(id.clone()));
    if !fields.is_empty() {
        let mask: Vec<&str> = fields.iter().map(|(_, snake, _)| *snake).collect();
        let body: Map<String, Value> = fields
            .iter()
            .map(|(camel, _, value)| ((*camel).to_owned(), Value::String((*value).to_owned())))
            .collect();
        let url = masked(&api.admin(&format!("properties/{id}")), &mask);
        let changed = wire::fetch(
            transport,
            send_json(Method::Patch, url, &Value::Object(body)),
        )?;
        out.insert("property".into(), Value::Object(property(&changed)));
    }
    if !retained.is_empty() {
        let mask: Vec<&str> = retained.iter().map(|(_, snake, _)| *snake).collect();
        let body: Map<String, Value> = retained
            .into_iter()
            .map(|(camel, _, value)| (camel.to_owned(), value))
            .collect();
        let url = masked(
            &api.admin(&format!("properties/{id}/dataRetentionSettings")),
            &mask,
        );
        let changed = wire::fetch(
            transport,
            send_json(Method::Patch, url, &Value::Object(body)),
        )?;
        out.insert("dataRetention".into(), retention(&changed));
    }
    if let Some(site) = site {
        match add_stream(api, transport, &id, site)? {
            Ok(added) => out.insert("dataStream".into(), added),
            Err(refusal) => out.insert("streamError".into(), Value::String(refusal)),
        };
    }
    structured(&Value::Object(out))
}

/// `url` with an `updateMask` of `fields`.
fn masked(url: &str, fields: &[&str]) -> String {
    with_query(url, [("updateMask", Some(fields.join(",")))])
}
