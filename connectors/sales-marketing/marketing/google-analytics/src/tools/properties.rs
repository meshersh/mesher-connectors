// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! `listProperties`: the accounts and properties the user reaches;
//! `getProperty`: one property's setup in one call.

use mesher_connectors_kit::{Failure, Transport, structured};
use mesher_sdk::ToolResponse;
use serde::Deserialize;
use serde_json::{Map, Value, json};

use super::{property, stream};
use crate::wire::{self, array, last, pick, text};
use crate::{Api, get};

/// The most properties `details` describes, one request each.
const MAX_DETAILED: usize = 25;

/// `listProperties`' input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ListProperties {
    /// Only accounts or properties whose name or id contains this.
    search: Option<String>,
    /// Add each property's time zone, currency and service level.
    details: Option<bool>,
}

/// The accounts the user reaches, each with its properties.
pub fn list(
    api: &Api,
    transport: &mut impl Transport,
    input: &ListProperties,
) -> Result<ToolResponse, Failure> {
    let wanted = input
        .search
        .as_deref()
        .map_or_default(str::trim)
        .to_lowercase();
    let matches = |name: &str, id: &str| name.to_lowercase().contains(&wanted) || id == wanted;
    let mut detailed = 0;
    let mut accounts = Vec::new();
    for account in wire::summaries(api, transport)? {
        let account_id = last(text(&account, "/account"));
        let account_name = text(&account, "/displayName");
        let whole = matches(account_name, &account_id);
        let mut properties = Vec::new();
        for summary in array(&account, "propertySummaries") {
            let id = last(text(summary, "/property"));
            if !whole && !matches(text(summary, "/displayName"), &id) {
                continue;
            }
            let mut out = Map::new();
            out.insert("propertyId".into(), Value::String(id.clone()));
            out.extend(pick(
                summary,
                &[
                    ("displayName", "/displayName"),
                    ("propertyType", "/propertyType"),
                    ("parent", "/parent"),
                    ("canEdit", "/canEdit"),
                ],
            ));
            if input.details.unwrap_or(false) && detailed < MAX_DETAILED {
                detailed += 1;
                let found = wire::fetch(transport, get(api.admin(&format!("properties/{id}"))))?;
                out.extend(pick(
                    &found,
                    &[
                        ("timeZone", "/timeZone"),
                        ("currencyCode", "/currencyCode"),
                        ("serviceLevel", "/serviceLevel"),
                        ("industryCategory", "/industryCategory"),
                        ("createTime", "/createTime"),
                    ],
                ));
            }
            properties.push(Value::Object(out));
        }
        if whole || !properties.is_empty() {
            accounts.push(json!({
                "accountId": account_id,
                "displayName": account_name,
                "properties": properties,
            }));
        }
    }
    structured(&json!({ "accounts": accounts }))
}

/// A part of a property's setup `getProperty` can read.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Section {
    DataStreams,
    KeyEvents,
    CustomDimensions,
    CustomMetrics,
    DataRetention,
    GoogleAdsLinks,
}

/// Every section, in the order the answer lists them.
const SECTIONS: [Section; 6] = [
    Section::DataStreams,
    Section::KeyEvents,
    Section::CustomDimensions,
    Section::CustomMetrics,
    Section::DataRetention,
    Section::GoogleAdsLinks,
];

/// `getProperty`'s input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GetProperty {
    property: Option<String>,
    /// The sections to read; all by default.
    include: Option<Vec<Section>>,
}

/// A property with the sections asked for.
pub fn get_property(
    api: &Api,
    transport: &mut impl Transport,
    input: &GetProperty,
) -> Result<ToolResponse, Failure> {
    let id = wire::property_id(api, transport, input.property.as_deref())?;
    let path = format!("properties/{id}");
    let found = wire::fetch(transport, get(api.admin(&path)))?;
    let mut out = property(&found);
    let include = input.include.as_deref().unwrap_or(&SECTIONS);
    for section in SECTIONS.into_iter().filter(|s| include.contains(s)) {
        let (key, value) = match section {
            Section::DataStreams => {
                let items = wire::all(
                    transport,
                    &api.admin(&format!("{path}/dataStreams")),
                    "dataStreams",
                )?;
                ("dataStreams", items.iter().map(stream).collect())
            }
            Section::KeyEvents => {
                let items = wire::all(
                    transport,
                    &api.admin(&format!("{path}/keyEvents")),
                    "keyEvents",
                )?;
                ("keyEvents", items.iter().map(key_event).collect())
            }
            Section::CustomDimensions => {
                let url = api.admin(&format!("{path}/customDimensions"));
                let items = wire::all(transport, &url, "customDimensions")?;
                ("customDimensions", items.iter().map(dimension).collect())
            }
            Section::CustomMetrics => {
                let url = api.admin(&format!("{path}/customMetrics"));
                let items = wire::all(transport, &url, "customMetrics")?;
                ("customMetrics", items.iter().map(metric).collect())
            }
            Section::DataRetention => {
                let url = api.admin(&format!("{path}/dataRetentionSettings"));
                (
                    "dataRetention",
                    retention(&wire::fetch(transport, get(url))?),
                )
            }
            Section::GoogleAdsLinks => {
                let url = api.admin(&format!("{path}/googleAdsLinks"));
                let items = wire::all(transport, &url, "googleAdsLinks")?;
                ("googleAdsLinks", items.iter().map(ads_link).collect())
            }
        };
        out.insert(key.into(), value);
    }
    structured(&Value::Object(out))
}

/// A key event as the tools give it.
pub fn key_event(event: &Value) -> Value {
    Value::Object(pick(
        event,
        &[
            ("eventName", "/eventName"),
            ("countingMethod", "/countingMethod"),
            ("defaultValue", "/defaultValue/numericValue"),
            ("currencyCode", "/defaultValue/currencyCode"),
            ("custom", "/custom"),
            ("deletable", "/deletable"),
            ("createTime", "/createTime"),
        ],
    ))
}

/// The prefix of a custom definition's API name in reports.
fn api_prefix(scope: &str) -> &'static str {
    match scope {
        "USER" => "customUser",
        "ITEM" => "customItem",
        _ => "customEvent",
    }
}

/// The name a report gives a custom definition, such as
/// `customEvent:plan`.
pub fn api_name(definition: &Value) -> String {
    format!(
        "{}:{}",
        api_prefix(text(definition, "/scope")),
        text(definition, "/parameterName")
    )
}

/// A custom dimension as the tools give it.
pub fn dimension(definition: &Value) -> Value {
    let mut out = pick(
        definition,
        &[
            ("parameterName", "/parameterName"),
            ("displayName", "/displayName"),
            ("scope", "/scope"),
            ("description", "/description"),
            ("disallowAdsPersonalization", "/disallowAdsPersonalization"),
        ],
    );
    out.insert("apiName".into(), Value::String(api_name(definition)));
    out.insert("id".into(), Value::String(last(text(definition, "/name"))));
    Value::Object(out)
}

/// A custom metric as the tools give it.
pub fn metric(definition: &Value) -> Value {
    let mut out = pick(
        definition,
        &[
            ("parameterName", "/parameterName"),
            ("displayName", "/displayName"),
            ("scope", "/scope"),
            ("measurementUnit", "/measurementUnit"),
            ("restrictedMetricType", "/restrictedMetricType"),
            ("description", "/description"),
        ],
    );
    out.insert("apiName".into(), Value::String(api_name(definition)));
    out.insert("id".into(), Value::String(last(text(definition, "/name"))));
    Value::Object(out)
}

/// Data retention settings as the tools give them.
pub fn retention(settings: &Value) -> Value {
    Value::Object(pick(
        settings,
        &[
            ("eventDataRetention", "/eventDataRetention"),
            ("userDataRetention", "/userDataRetention"),
            ("resetUserDataOnNewActivity", "/resetUserDataOnNewActivity"),
        ],
    ))
}

/// A Google Ads link as the tools give it.
fn ads_link(link: &Value) -> Value {
    Value::Object(pick(
        link,
        &[
            ("customerId", "/customerId"),
            ("adsPersonalizationEnabled", "/adsPersonalizationEnabled"),
            ("canManageClients", "/canManageClients"),
            ("createTime", "/createTime"),
        ],
    ))
}
