// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! `manageCustomDefinitions`: creates, changes and archives custom
//! dimensions and metrics, found by parameter name or report API name.

use mesher_connectors_kit::{Failure, Transport, structured, with_query};
use mesher_sdk::ToolResponse;
use mesher_sdk::http::Method;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use super::invalid;
use super::properties::{api_name, dimension, metric};
use crate::wire::{self, text};
use crate::{Api, send_json};

/// The longest parameter name of an event- or item-scoped definition.
const MAX_PARAMETER: usize = 40;

/// The longest parameter name of a user-scoped dimension.
const MAX_USER_PARAMETER: usize = 24;

/// The longest display name.
const MAX_DISPLAY: usize = 82;

/// The longest description.
const MAX_DESCRIPTION: usize = 150;

/// A custom dimension's scope.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum DimensionScope {
    Event,
    User,
    Item,
}

/// A custom metric's unit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Unit {
    Standard,
    Currency,
    Feet,
    Meters,
    Kilometers,
    Miles,
    Milliseconds,
    Seconds,
    Minutes,
    Hours,
}

/// What restricted data a currency metric holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Restricted {
    CostData,
    RevenueData,
}

/// A custom dimension to create.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct NewDimension {
    parameter_name: String,
    display_name: String,
    scope: DimensionScope,
    description: Option<String>,
    disallow_ads_personalization: Option<bool>,
}

/// A custom metric to create.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct NewMetric {
    parameter_name: String,
    display_name: String,
    measurement_unit: Unit,
    #[serde(default)]
    restricted_metric_type: Vec<Restricted>,
    description: Option<String>,
}

/// A custom dimension to change.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct DimensionUpdate {
    name: String,
    display_name: Option<String>,
    description: Option<String>,
    disallow_ads_personalization: Option<bool>,
}

/// A custom metric to change.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct MetricUpdate {
    name: String,
    display_name: Option<String>,
    description: Option<String>,
    measurement_unit: Option<Unit>,
    restricted_metric_type: Option<Vec<Restricted>>,
}

/// The custom dimension changes.
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DimensionChanges {
    #[serde(default)]
    create: Vec<NewDimension>,
    #[serde(default)]
    update: Vec<DimensionUpdate>,
    #[serde(default)]
    archive: Vec<String>,
}

/// The custom metric changes.
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MetricChanges {
    #[serde(default)]
    create: Vec<NewMetric>,
    #[serde(default)]
    update: Vec<MetricUpdate>,
    #[serde(default)]
    archive: Vec<String>,
}

/// `manageCustomDefinitions`' input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ManageCustomDefinitions {
    property: Option<String>,
    #[serde(default)]
    dimensions: DimensionChanges,
    #[serde(default)]
    metrics: MetricChanges,
}

/// Whether a change is about dimensions or metrics.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Dimension,
    Metric,
}

impl Kind {
    fn collection(self) -> &'static str {
        match self {
            Self::Dimension => "customDimensions",
            Self::Metric => "customMetrics",
        }
    }

    fn noun(self) -> &'static str {
        match self {
            Self::Dimension => "custom dimension",
            Self::Metric => "custom metric",
        }
    }

    fn shown(self, definition: &Value) -> Value {
        match self {
            Self::Dimension => dimension(definition),
            Self::Metric => metric(definition),
        }
    }
}

/// What a change does.
#[derive(Debug)]
enum Plan {
    Create(Map<String, Value>),
    Update(Map<String, Value>, Vec<&'static str>),
    Archive,
}

/// One checked change.
#[derive(Debug)]
struct Change {
    action: &'static str,
    kind: Kind,
    name: String,
    plan: Plan,
}

/// `name` when it is a parameter name the API takes.
fn parameter(name: &str, max: usize) -> Result<String, Failure> {
    let mut chars = name.chars();
    let shaped = chars.next().is_some_and(|c| c.is_ascii_alphabetic())
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_');
    if !shaped || name.len() > max {
        return Err(invalid(format!(
            "parameterName {name:?}: a letter, then letters, digits or _, at most {max} characters"
        )));
    }
    Ok(name.to_owned())
}

/// The display name and description given, checked, into `body`; the
/// `updateMask` paths they set.
fn texts(
    body: &mut Map<String, Value>,
    display_name: Option<&str>,
    description: Option<&str>,
) -> Result<Vec<&'static str>, Failure> {
    let mut mask = Vec::new();
    if let Some(name) = display_name {
        let mut chars = name.chars();
        let shaped = chars.next().is_some_and(|c| c.is_ascii_alphabetic())
            && chars.all(|c| c.is_ascii_alphanumeric() || c == '_' || c == ' ');
        if !shaped || name.len() > MAX_DISPLAY {
            return Err(invalid(format!(
                "displayName {name:?}: a letter, then letters, digits, spaces or _, at most {MAX_DISPLAY} characters"
            )));
        }
        body.insert("displayName".into(), json!(name));
        mask.push("display_name");
    }
    if let Some(description) = description {
        if description.chars().count() > MAX_DESCRIPTION {
            return Err(invalid(format!(
                "description: at most {MAX_DESCRIPTION} characters"
            )));
        }
        body.insert("description".into(), json!(description));
        mask.push("description");
    }
    Ok(mask)
}

/// A metric's unit and restricted types, checked into `body`: a currency
/// metric names what it holds, no other metric does.
fn unit(
    body: &mut Map<String, Value>,
    unit: Unit,
    restricted: &[Restricted],
) -> Result<(), Failure> {
    if (unit == Unit::Currency) == restricted.is_empty() {
        return Err(invalid(
            "restrictedMetricType: give COST_DATA and/or REVENUE_DATA for a CURRENCY metric, and none for any other unit",
        ));
    }
    body.insert("measurementUnit".into(), json!(unit));
    if !restricted.is_empty() {
        body.insert("restrictedMetricType".into(), json!(restricted));
    }
    Ok(())
}

/// The custom dimension changes asked for, checked.
fn plan_dimensions(changes: &mut Vec<Change>, input: &DimensionChanges) -> Result<(), Failure> {
    for new in &input.create {
        let max = if new.scope == DimensionScope::User {
            MAX_USER_PARAMETER
        } else {
            MAX_PARAMETER
        };
        let mut body = Map::new();
        body.insert(
            "parameterName".into(),
            json!(parameter(&new.parameter_name, max)?),
        );
        texts(
            &mut body,
            Some(&new.display_name),
            new.description.as_deref(),
        )?;
        body.insert("scope".into(), json!(new.scope));
        if let Some(disallow) = new.disallow_ads_personalization {
            body.insert("disallowAdsPersonalization".into(), json!(disallow));
        }
        changes.push(Change {
            action: "create",
            kind: Kind::Dimension,
            name: new.parameter_name.clone(),
            plan: Plan::Create(body),
        });
    }
    for change in &input.update {
        let mut body = Map::new();
        let mut mask = texts(
            &mut body,
            change.display_name.as_deref(),
            change.description.as_deref(),
        )?;
        if let Some(disallow) = change.disallow_ads_personalization {
            body.insert("disallowAdsPersonalization".into(), json!(disallow));
            mask.push("disallow_ads_personalization");
        }
        changes.push(Change {
            action: "update",
            kind: Kind::Dimension,
            name: change.name.clone(),
            plan: Plan::Update(body, mask),
        });
    }
    Ok(())
}

/// The custom metric changes asked for, checked.
fn plan_metrics(changes: &mut Vec<Change>, input: &MetricChanges) -> Result<(), Failure> {
    for new in &input.create {
        let mut body = Map::new();
        body.insert(
            "parameterName".into(),
            json!(parameter(&new.parameter_name, MAX_PARAMETER)?),
        );
        texts(
            &mut body,
            Some(&new.display_name),
            new.description.as_deref(),
        )?;
        unit(&mut body, new.measurement_unit, &new.restricted_metric_type)?;
        body.insert("scope".into(), json!("EVENT"));
        changes.push(Change {
            action: "create",
            kind: Kind::Metric,
            name: new.parameter_name.clone(),
            plan: Plan::Create(body),
        });
    }
    for change in &input.update {
        let mut body = Map::new();
        let mut mask = texts(
            &mut body,
            change.display_name.as_deref(),
            change.description.as_deref(),
        )?;
        if let Some(measurement) = change.measurement_unit {
            unit(
                &mut body,
                measurement,
                change.restricted_metric_type.as_deref().unwrap_or_default(),
            )?;
            mask.extend(["measurement_unit", "restricted_metric_type"]);
        }
        changes.push(Change {
            action: "update",
            kind: Kind::Metric,
            name: change.name.clone(),
            plan: Plan::Update(body, mask),
        });
    }
    Ok(())
}

/// Every change asked for, checked before anything is sent.
fn plan(input: &ManageCustomDefinitions) -> Result<Vec<Change>, Failure> {
    let mut changes = Vec::new();
    plan_dimensions(&mut changes, &input.dimensions)?;
    plan_metrics(&mut changes, &input.metrics)?;
    for (kind, names) in [
        (Kind::Dimension, &input.dimensions.archive),
        (Kind::Metric, &input.metrics.archive),
    ] {
        for name in names {
            changes.push(Change {
                action: "archive",
                kind,
                name: name.clone(),
                plan: Plan::Archive,
            });
        }
    }
    if changes.is_empty() {
        return Err(invalid(
            "nothing to change: give dimensions or metrics to create, update or archive",
        ));
    }
    if let Some(change) = changes
        .iter()
        .find(|c| matches!(&c.plan, Plan::Update(_, mask) if mask.is_empty()))
    {
        return Err(invalid(format!(
            "{}: an update needs a field to change",
            change.name
        )));
    }
    Ok(changes)
}

/// The resource name of the definition `name` (a parameter name or an
/// API name such as `customUser:plan`) among `existing`.
fn find(existing: &[Value], kind: Kind, name: &str) -> Result<String, String> {
    let found: Vec<&Value> = existing
        .iter()
        .filter(|known| api_name(known) == name || text(known, "/parameterName") == name)
        .collect();
    match found.as_slice() {
        [one] => Ok(text(one, "/name").to_owned()),
        [] => Err(format!("no {} {name}", kind.noun())),
        several => Err(format!(
            "{name} names {}: give one of them",
            several
                .iter()
                .map(|known| api_name(known))
                .collect::<Vec<_>>()
                .join(", ")
        )),
    }
}

/// Each change, made one by one; a refused one is reported and the rest
/// go on.
pub fn manage(
    api: &Api,
    transport: &mut impl Transport,
    input: &ManageCustomDefinitions,
) -> Result<ToolResponse, Failure> {
    let changes = plan(input)?;
    let id = wire::property_id(api, transport, input.property.as_deref())?;
    let mut existing: Vec<(Kind, Vec<Value>)> = Vec::new();
    for kind in [Kind::Dimension, Kind::Metric] {
        if changes
            .iter()
            .any(|c| c.kind == kind && !matches!(c.plan, Plan::Create(_)))
        {
            let url = api.admin(&format!("properties/{id}/{}", kind.collection()));
            existing.push((kind, wire::all(transport, &url, kind.collection())?));
        }
    }
    let mut results = Vec::new();
    for change in changes {
        let known = existing
            .iter()
            .find(|(kind, _)| *kind == change.kind)
            .map_or(&[][..], |(_, items)| items.as_slice());
        let request = match change.plan {
            Plan::Create(body) => Ok(send_json(
                Method::Post,
                api.admin(&format!("properties/{id}/{}", change.kind.collection())),
                &Value::Object(body),
            )),
            Plan::Update(body, mask) => find(known, change.kind, &change.name).map(|name| {
                let url = with_query(&api.admin(&name), [("updateMask", Some(mask.join(",")))]);
                send_json(Method::Patch, url, &Value::Object(body))
            }),
            Plan::Archive => find(known, change.kind, &change.name).map(|name| {
                send_json(
                    Method::Post,
                    api.admin(&format!("{name}:archive")),
                    &json!({}),
                )
            }),
        };
        let answer = match request {
            Ok(request) => wire::attempt(transport, request)?,
            Err(error) => Err(error),
        };
        let mut result = Map::new();
        result.insert("action".into(), json!(change.action));
        result.insert("kind".into(), json!(change.kind.noun()));
        result.insert("name".into(), json!(change.name));
        match answer {
            Ok(definition) if change.action != "archive" => {
                result.insert("definition".into(), change.kind.shown(&definition));
            }
            Ok(_) => {}
            Err(error) => {
                result.insert("error".into(), json!(error));
            }
        }
        results.push(Value::Object(result));
    }
    let failed = results.iter().filter(|r| r.get("error").is_some()).count();
    structured(&json!({ "propertyId": id, "results": results, "failed": failed }))
}
