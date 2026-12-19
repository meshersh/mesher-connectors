// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! The tools: their inputs, the requests they make and the answers they
//! give. Field names follow the manifest's schemas.

use mesher_connectors_kit::Failure;
use mesher_sdk::ConnectorError;
use serde_json::{Map, Value};

use crate::wire::{pick, text};

pub mod accounts;
pub mod inventory;
pub mod reports;

/// Input the API would refuse, refused before anything is sent.
pub fn invalid(message: impl Into<String>) -> Failure {
    Failure::Connector(ConnectorError::InvalidInput(message.into()))
}

/// The text of an optional input, trimmed, when it says something.
pub fn given(value: Option<&String>) -> Option<&str> {
    value
        .map(|text| text.trim())
        .filter(|text| !text.is_empty())
}

/// Whether `haystack` contains `search` (case ignored), or there is no
/// search.
pub fn found(haystack: &str, search: Option<&str>) -> bool {
    search.is_none_or(|search| haystack.to_lowercase().contains(&search.to_lowercase()))
}

/// An account as the tools give it.
pub fn account(account: &Value) -> Value {
    let mut out = Map::new();
    let name = text(account, "/name");
    out.insert("account".into(), Value::String(name.into()));
    out.insert(
        "publisherId".into(),
        Value::String(name.trim_start_matches("accounts/").into()),
    );
    out.extend(pick(
        account,
        &[
            ("displayName", "/displayName"),
            ("state", "/state"),
            ("timeZone", "/timeZone/id"),
            ("premium", "/premium"),
            ("pendingTasks", "/pendingTasks"),
            ("createTime", "/createTime"),
        ],
    ));
    Value::Object(out)
}

/// A site as the tools give it.
pub fn site(site: &Value) -> Value {
    Value::Object(pick(
        site,
        &[
            ("site", "/name"),
            ("domain", "/domain"),
            ("state", "/state"),
            ("autoAdsEnabled", "/autoAdsEnabled"),
            ("reportingDimensionId", "/reportingDimensionId"),
        ],
    ))
}

/// An ad client as the tools give it.
pub fn ad_client(client: &Value) -> Map<String, Value> {
    pick(
        client,
        &[
            ("adClient", "/name"),
            ("id", "/reportingDimensionId"),
            ("productCode", "/productCode"),
            ("state", "/state"),
        ],
    )
}

/// An ad unit as the tools give it, with the ad client it belongs to.
pub fn ad_unit(unit: &Value, client: &str) -> Value {
    let mut out = pick(
        unit,
        &[
            ("adUnit", "/name"),
            ("displayName", "/displayName"),
            ("state", "/state"),
            ("type", "/contentAdsSettings/type"),
            ("size", "/contentAdsSettings/size"),
            ("reportingDimensionId", "/reportingDimensionId"),
        ],
    );
    out.insert("adClient".into(), Value::String(client.into()));
    Value::Object(out)
}
