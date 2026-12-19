// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! Deals through their pipeline: finding a stage by name or category (in
//! the deal's own pipeline unless one is named) and moving a deal there,
//! with a loss reason when the stage is a lost one.

use mesher_connectors_kit::{Failure, Transport, structured};
use mesher_sdk::ToolResponse;
use mesher_sdk::http::Method;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::Api;
use crate::account::{list_all, named, stage};
use crate::sell::{Query, id_of, invalid, list, not_found, one, str_of};

/// `text` as an id when it is all digits.
fn as_id(text: &str) -> Option<u64> {
    let text = text.trim();
    if text.is_empty() || !text.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    text.parse().ok()
}

/// The names of `items`, for an error that lists what there is.
fn names(items: &[Value]) -> String {
    items
        .iter()
        .map(|item| format!("{:?}", str_of(item, "name")))
        .collect::<Vec<_>>()
        .join(", ")
}

/// The id of the pipeline `pipeline` names, by id or name.
fn pipeline_id(api: &Api, transport: &mut impl Transport, pipeline: &str) -> Result<u64, Failure> {
    if let Some(id) = as_id(pipeline) {
        return Ok(id);
    }
    let (pipelines, _) = list_all(api, transport, "/pipelines", &Query::new())?;
    let wanted = pipeline.trim();
    pipelines
        .iter()
        .find(|item| str_of(item, "name").eq_ignore_ascii_case(wanted))
        .map(id_of)
        .ok_or_else(|| {
            not_found(format!(
                "no pipeline is named {wanted:?}; there are {}",
                names(&pipelines)
            ))
        })
}

/// The stages `wanted` names: the stage of that id, or those (in the
/// pipeline `pipeline`, else in every pipeline) whose name, else whose
/// category (`won`, `lost`, `incoming`…), is `wanted`, ignoring case.
///
/// # Errors
///
/// [`Failure::Api`] when no stage has that id, name or category.
fn find_stages(
    api: &Api,
    transport: &mut impl Transport,
    wanted: &str,
    pipeline: Option<u64>,
) -> Result<Vec<Value>, Failure> {
    let wanted = wanted.trim();
    if wanted.is_empty() {
        return Err(invalid(
            "stage is empty: give a stage's name, category or id",
        ));
    }
    if let Some(id) = as_id(wanted) {
        let found = list(
            transport,
            api.get(&Query::new().with("ids", id).on("/stages")),
        )?;
        return if found.items.is_empty() {
            Err(not_found(format!("no stage has the id {id}")))
        } else {
            Ok(found.items)
        };
    }
    let query = Query::new().maybe("pipeline_id", pipeline);
    let (stages, _) = list_all(api, transport, "/stages", &query)?;
    let by = |key: &str| -> Vec<Value> {
        stages
            .iter()
            .filter(|stage| str_of(stage, key).eq_ignore_ascii_case(wanted))
            .cloned()
            .collect()
    };
    let mut found = by("name");
    if found.is_empty() {
        found = by("category");
    }
    if found.is_empty() {
        let scope = pipeline.map_or_else(String::new, |id| format!(" in pipeline {id}"));
        return Err(not_found(format!(
            "no stage{scope} is named {wanted:?}; there are {}",
            names(&stages)
        )));
    }
    Ok(found)
}

/// The ids of the stages `stage` names (see [`find_stages`]), in the
/// pipeline `pipeline` names when given.
pub fn stage_ids(
    api: &Api,
    transport: &mut impl Transport,
    stage: &str,
    pipeline: Option<&str>,
) -> Result<Vec<u64>, Failure> {
    let pipeline = match pipeline {
        Some(pipeline) => Some(pipeline_id(api, transport, pipeline)?),
        None => None,
    };
    Ok(find_stages(api, transport, stage, pipeline)?
        .iter()
        .map(id_of)
        .collect())
}

/// `moveDeal`'s input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct MoveInput {
    deal_id: u64,
    stage: String,
    #[serde(default)]
    pipeline: Option<String>,
    #[serde(default)]
    loss_reason: Option<String>,
}

/// `moveDeal`: moves a deal to the stage `stage` names, in its own pipeline
/// unless `pipeline` names another, with a loss reason for a lost stage.
pub fn move_deal(
    api: &Api,
    transport: &mut impl Transport,
    input: &MoveInput,
) -> Result<ToolResponse, Failure> {
    if input
        .loss_reason
        .as_deref()
        .is_some_and(|reason| reason.trim().is_empty())
    {
        return Err(invalid(
            "lossReason is empty: give a loss reason's name or id",
        ));
    }
    let path = format!("/deals/{}", input.deal_id);
    let deal = one(transport, api.get(&path))?;
    let current = deal.get("stage_id").and_then(Value::as_u64);
    let from = match current {
        Some(id) => list(
            transport,
            api.get(&Query::new().with("ids", id).on("/stages")),
        )?
        .items
        .first()
        .map(stage),
        None => None,
    };
    let pipeline = match &input.pipeline {
        Some(pipeline) => Some(pipeline_id(api, transport, pipeline)?),
        None => from
            .as_ref()
            .and_then(|from| from["pipelineId"].as_u64())
            .filter(|id| *id != 0),
    };
    let found = find_stages(api, transport, &input.stage, pipeline)?;
    let [target] = found.as_slice() else {
        return Err(not_found(format!(
            "{} stages are named {:?} ({}): name the pipeline",
            found.len(),
            input.stage.trim(),
            found
                .iter()
                .map(|stage| format!("{} in pipeline {}", id_of(stage), stage["pipeline_id"]))
                .collect::<Vec<_>>()
                .join(", ")
        )));
    };
    let to = stage(target);
    let mut data = json!({ "stage_id": id_of(target) });
    let mut reason = None;
    if let Some(wanted) = &input.loss_reason {
        if !str_of(target, "category").eq_ignore_ascii_case("lost") {
            return Err(invalid(format!(
                "lossReason is for a lost stage; {:?} is a {} stage",
                str_of(target, "name"),
                str_of(target, "category")
            )));
        }
        let found = loss_reason(api, transport, wanted)?;
        data["loss_reason_id"] = json!(id_of(&found));
        reason = Some(found);
    }
    if current == Some(id_of(target)) && reason.is_none() {
        return structured(&json!({ "moved": false, "deal": deal, "from": from, "to": to }));
    }
    let deal = one(transport, api.send(Method::Put, &path, "deal", data))?;
    let mut out = json!({ "moved": true, "deal": deal, "from": from, "to": to });
    if let Some(reason) = reason {
        out["lossReason"] = reason;
    }
    structured(&out)
}

/// The loss reason `wanted` names, by id or name.
fn loss_reason(api: &Api, transport: &mut impl Transport, wanted: &str) -> Result<Value, Failure> {
    let wanted = wanted.trim();
    if let Some(id) = as_id(wanted) {
        return Ok(json!({ "id": id }));
    }
    let (reasons, _) = list_all(api, transport, "/loss_reasons", &Query::new())?;
    reasons
        .iter()
        .find(|reason| str_of(reason, "name").eq_ignore_ascii_case(wanted))
        .map(named)
        .ok_or_else(|| {
            not_found(format!(
                "no loss reason is named {wanted:?}; there are {}",
                names(&reasons)
            ))
        })
}
