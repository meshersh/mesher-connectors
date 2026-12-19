// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! The account and what its records point at: the key's user, the users,
//! pipelines with their stages, lead statuses, customer sources, loss
//! reasons, contact types, activity types and custom field definitions.

use mesher_connectors_kit::{Failure, Transport, structured};
use mesher_sdk::ToolResponse;
use mesher_sdk::http::Method;
use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::Api;
use crate::copper::{MAX_PAGE_SIZE, fetch, one, search, str_of};

/// A part of the account `getAccount` can give.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Section {
    Account,
    Me,
    Users,
    Pipelines,
    LeadStatuses,
    CustomerSources,
    LossReasons,
    ContactTypes,
    ActivityTypes,
    CustomFields,
}

impl Section {
    /// Every section, in the order they are fetched.
    const ALL: [Self; 10] = [
        Self::Account,
        Self::Me,
        Self::Users,
        Self::Pipelines,
        Self::LeadStatuses,
        Self::CustomerSources,
        Self::LossReasons,
        Self::ContactTypes,
        Self::ActivityTypes,
        Self::CustomFields,
    ];

    /// Its key in the answer.
    const fn key(self) -> &'static str {
        match self {
            Self::Account => "account",
            Self::Me => "me",
            Self::Users => "users",
            Self::Pipelines => "pipelines",
            Self::LeadStatuses => "leadStatuses",
            Self::CustomerSources => "customerSources",
            Self::LossReasons => "lossReasons",
            Self::ContactTypes => "contactTypes",
            Self::ActivityTypes => "activityTypes",
            Self::CustomFields => "customFields",
        }
    }
}

/// `getAccount`'s input.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct GetAccount {
    /// The sections to give; every one when unset.
    #[serde(default)]
    include: Option<Vec<Section>>,
}

/// The account and its lookups, one request per section asked for.
///
/// # Errors
///
/// [`Failure`] when Copper refuses a request or answers unreadably.
pub fn get_account(
    api: &Api,
    transport: &mut impl Transport,
    input: &GetAccount,
) -> Result<ToolResponse, Failure> {
    let wanted = input.include.as_deref().unwrap_or(&Section::ALL);
    let mut out = Map::new();
    for section in Section::ALL {
        if !wanted.contains(&section) {
            continue;
        }
        let value = match section {
            Section::Account => one(transport, api.get("/account"))?,
            Section::Me => one(transport, api.get("/users/me"))?,
            Section::Users => {
                let body = json!({ "page_size": MAX_PAGE_SIZE, "page_number": 1 });
                let page = search(transport, api.send(Method::Post, "/users/search", &body))?;
                Value::Array(page.records)
            }
            Section::Pipelines => Value::Array(pipelines(api, transport)?),
            Section::LeadStatuses => list(api, transport, "/lead_statuses")?,
            Section::CustomerSources => list(api, transport, "/customer_sources")?,
            Section::LossReasons => list(api, transport, "/loss_reasons")?,
            Section::ContactTypes => list(api, transport, "/contact_types")?,
            Section::ActivityTypes => Value::Array(activity_types(api, transport)?),
            Section::CustomFields => Value::Array(custom_fields(api, transport)?),
        };
        out.insert(section.key().to_owned(), value);
    }
    structured(&out)
}

/// A GET of `path` that answers a JSON array.
fn list(api: &Api, transport: &mut impl Transport, path: &str) -> Result<Value, Failure> {
    Ok(Value::Array(fetch(transport, api.get(path))?))
}

/// The pipelines, each with `stages` (`id`, `name`, `win_probability`) in
/// order.
///
/// # Errors
///
/// [`Failure`] when Copper refuses or answers unreadably.
pub fn pipelines(api: &Api, transport: &mut impl Transport) -> Result<Vec<Value>, Failure> {
    fetch(transport, api.get("/pipelines"))
}

/// The activity types, user ones (notes, calls, meetings…) then system
/// ones, each with its `category`.
///
/// # Errors
///
/// [`Failure`] when Copper refuses or answers unreadably.
pub fn activity_types(api: &Api, transport: &mut impl Transport) -> Result<Vec<Value>, Failure> {
    #[derive(Deserialize)]
    struct Types {
        #[serde(default)]
        user: Vec<Value>,
        #[serde(default)]
        system: Vec<Value>,
    }
    let types: Types = fetch(transport, api.get("/activity_types"))?;
    Ok(types.user.into_iter().chain(types.system).collect())
}

/// The custom field definitions.
///
/// # Errors
///
/// [`Failure`] when Copper refuses or answers unreadably.
pub fn custom_fields(api: &Api, transport: &mut impl Transport) -> Result<Vec<Value>, Failure> {
    fetch(transport, api.get("/custom_field_definitions"))
}

/// The name of the activity type `kind` (`{id, category}`) among `types`,
/// empty when unknown.
pub fn type_name<'a>(types: &'a [Value], kind: &Value) -> &'a str {
    types
        .iter()
        .find(|t| t.get("id") == kind.get("id") && t.get("category") == kind.get("category"))
        .map_or("", |t| str_of(t, "name"))
}
