// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! `listFields`: the dimensions and metrics a property can report, its
//! custom ones included; given a report's fields, which others it can
//! still take.

use mesher_connectors_kit::{Failure, Transport, structured};
use mesher_sdk::ToolResponse;
use mesher_sdk::http::Method;
use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::wire::{self, array, pick, text};
use crate::{Api, get, send_json};

/// Which fields to list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    Dimensions,
    Metrics,
}

/// `listFields`' input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct ListFields {
    property: Option<String>,
    search: Option<String>,
    kind: Option<Kind>,
    custom_only: Option<bool>,
    descriptions: Option<bool>,
    #[serde(default)]
    dimensions: Vec<String>,
    #[serde(default)]
    metrics: Vec<String>,
    compatible_only: Option<bool>,
}

/// The fields wanted, from the property's metadata or, given a report's
/// fields, from a compatibility check.
pub fn list_fields(
    api: &Api,
    transport: &mut impl Transport,
    input: &ListFields,
) -> Result<ToolResponse, Failure> {
    let check = !input.dimensions.is_empty() || !input.metrics.is_empty();
    let id = if check || input.property.is_some() || api.property.is_some() {
        wire::property_id(api, transport, input.property.as_deref())?
    } else {
        "0".to_owned()
    };
    let (dimensions, metrics) = if check {
        let named = |names: &[String]| -> Vec<Value> {
            names.iter().map(|name| json!({ "name": name })).collect()
        };
        let mut body = json!({
            "dimensions": named(&input.dimensions),
            "metrics": named(&input.metrics),
        });
        if input.compatible_only.unwrap_or(false) {
            body["compatibilityFilter"] = json!("COMPATIBLE");
        }
        let url = api.data(&format!("properties/{id}:checkCompatibility"));
        let answer = wire::fetch(transport, send_json(Method::Post, url, &body))?;
        (
            compatible(&answer, "dimensionCompatibilities", "dimensionMetadata"),
            compatible(&answer, "metricCompatibilities", "metricMetadata"),
        )
    } else {
        let answer = wire::fetch(
            transport,
            get(api.data(&format!("properties/{id}/metadata"))),
        )?;
        let plain = |key: &str| -> Vec<(Value, Option<bool>)> {
            array(&answer, key)
                .iter()
                .map(|field| (field.clone(), None))
                .collect()
        };
        (plain("dimensions"), plain("metrics"))
    };
    let wanted = input.search.as_deref().unwrap_or_default().to_lowercase();
    let keep = |field: &Value| {
        let custom = field
            .get("customDefinition")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let found = ["/apiName", "/uiName", "/category", "/description"]
            .iter()
            .any(|pointer| text(field, pointer).to_lowercase().contains(&wanted));
        found && (custom || !input.custom_only.unwrap_or(false))
    };
    let describe = input.descriptions.unwrap_or(false);
    let listed = |fields: Vec<(Value, Option<bool>)>, kind: Kind| -> Vec<Value> {
        if input.kind.is_some_and(|wanted| wanted != kind) {
            return Vec::new();
        }
        fields
            .into_iter()
            .filter(|(field, _)| keep(field))
            .map(|(field, compatible)| shown(&field, compatible, describe))
            .collect()
    };
    structured(&json!({
        "propertyId": id,
        "dimensions": listed(dimensions, Kind::Dimensions),
        "metrics": listed(metrics, Kind::Metrics),
    }))
}

/// Each field of a compatibility answer's `key` list, with whether it is
/// compatible.
fn compatible(answer: &Value, key: &str, metadata: &str) -> Vec<(Value, Option<bool>)> {
    array(answer, key)
        .iter()
        .map(|item| {
            (
                item.get(metadata).cloned().unwrap_or_default(),
                Some(text(item, "/compatibility") == "COMPATIBLE"),
            )
        })
        .collect()
}

/// A field as the tool gives it.
fn shown(field: &Value, compatible: Option<bool>, describe: bool) -> Value {
    let mut out: Map<String, Value> = pick(
        field,
        &[
            ("apiName", "/apiName"),
            ("uiName", "/uiName"),
            ("category", "/category"),
            ("type", "/type"),
            ("expression", "/expression"),
            ("customDefinition", "/customDefinition"),
            ("deprecatedApiNames", "/deprecatedApiNames"),
            ("blockedReasons", "/blockedReasons"),
        ],
    );
    if describe {
        out.extend(pick(field, &[("description", "/description")]));
    }
    if let Some(compatible) = compatible {
        out.insert("compatible".into(), Value::Bool(compatible));
    }
    Value::Object(out)
}
