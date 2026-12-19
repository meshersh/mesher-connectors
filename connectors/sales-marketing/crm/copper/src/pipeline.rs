// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! Opportunities through pipelines: moving one to a stage, pipeline or
//! status (won, lost with a reason), and converting a lead into a person,
//! with a company and an opportunity in a stage named by its name.

use mesher_connectors_kit::{Failure, Transport, structured};
use mesher_sdk::ToolResponse;
use mesher_sdk::http::Method;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::Api;
use crate::account::pipelines;
use crate::copper::{NameOrId, fetch, id_of, invalid, missing, not_found, one, pick, str_of};

/// An opportunity's status.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
pub enum Status {
    Open,
    Won,
    Lost,
    Abandoned,
}

impl Status {
    /// As Copper writes it.
    const fn name(self) -> &'static str {
        match self {
            Self::Open => "Open",
            Self::Won => "Won",
            Self::Lost => "Lost",
            Self::Abandoned => "Abandoned",
        }
    }
}

/// `moveOpportunity`'s input.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct MoveOpportunity {
    id: u64,
    pipeline: Option<NameOrId>,
    stage: Option<NameOrId>,
    status: Option<Status>,
    loss_reason: Option<NameOrId>,
}

/// Moves an opportunity to a stage (by name, in its pipeline or another),
/// a pipeline (its first stage), or a status, with a loss reason when lost.
///
/// # Errors
///
/// [`Failure`] when the input is refused, a name matches nothing, or
/// Copper refuses or answers unreadably.
pub fn move_opportunity(
    api: &Api,
    transport: &mut impl Transport,
    input: &MoveOpportunity,
) -> Result<ToolResponse, Failure> {
    if input.pipeline.is_none() && input.stage.is_none() && input.status.is_none() {
        return Err(invalid("give a stage, a pipeline or a status to move to"));
    }
    if input.loss_reason.is_some() && input.status != Some(Status::Lost) {
        return Err(invalid("lossReason goes with status Lost"));
    }
    let path = format!("/opportunities/{}", input.id);
    let opportunity = one(transport, api.get(&path))?;
    let from_pipeline = opportunity["pipeline_id"].as_u64().unwrap_or_default();
    let from_stage = opportunity["pipeline_stage_id"]
        .as_u64()
        .unwrap_or_default();
    let from_status = str_of(&opportunity, "status").to_owned();
    let mut to = json!({
        "pipelineId": from_pipeline,
        "stageId": from_stage,
        "status": from_status,
    });
    let mut changes = Map::new();
    if input.pipeline.is_some() || input.stage.is_some() {
        let all = pipelines(api, transport)?;
        let pipeline = match &input.pipeline {
            Some(wanted) => pick(&all, wanted, "pipeline")?,
            None => all
                .iter()
                .find(|p| id_of(p) == from_pipeline)
                .ok_or_else(|| {
                    not_found(format!(
                        "no pipeline {from_pipeline} for this opportunity: name the pipeline"
                    ))
                })?,
        };
        let stages = pipeline["stages"].as_array().map_or(&[][..], Vec::as_slice);
        let stage = match &input.stage {
            Some(wanted) => pick(stages, wanted, "stage")?,
            None if id_of(pipeline) == from_pipeline => stages
                .iter()
                .find(|s| id_of(s) == from_stage)
                .unwrap_or(&Value::Null),
            None => stages.first().ok_or_else(|| {
                not_found(format!(
                    "pipeline {} has no stages",
                    str_of(pipeline, "name")
                ))
            })?,
        };
        to["pipelineId"] = id_of(pipeline).into();
        to["pipeline"] = str_of(pipeline, "name").into();
        if !stage.is_null() {
            to["stageId"] = id_of(stage).into();
            to["stage"] = str_of(stage, "name").into();
        }
        if id_of(pipeline) != from_pipeline {
            changes.insert("pipeline_id".into(), id_of(pipeline).into());
        }
        if !stage.is_null() && id_of(stage) != from_stage {
            changes.insert("pipeline_stage_id".into(), id_of(stage).into());
        }
    }
    if let Some(status) = input.status {
        to["status"] = status.name().into();
        if status.name() != from_status {
            changes.insert("status".into(), status.name().into());
        }
    }
    if let Some(reason) = &input.loss_reason {
        let id = if let Some(id) = reason.id() {
            id
        } else {
            let reasons: Vec<Value> = fetch(transport, api.get("/loss_reasons"))?;
            id_of(pick(&reasons, reason, "loss reason")?)
        };
        to["lossReasonId"] = id.into();
        if opportunity["loss_reason_id"].as_u64() != Some(id) {
            changes.insert("loss_reason_id".into(), id.into());
        }
    }
    let from = json!({ "pipelineId": from_pipeline, "stageId": from_stage, "status": from_status });
    let moved = !changes.is_empty();
    let opportunity = if moved {
        one(
            transport,
            api.send(Method::Put, &path, &Value::Object(changes)),
        )?
    } else {
        opportunity
    };
    structured(&json!({ "moved": moved, "from": from, "to": to, "opportunity": opportunity }))
}

/// The person a conversion makes.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewPerson {
    name: Option<String>,
    contact_type_id: Option<u64>,
    assignee_id: Option<u64>,
}

/// The company a converted person belongs to.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewCompany {
    id: Option<u64>,
    name: Option<String>,
    exact_match: Option<bool>,
}

/// The opportunity a conversion makes.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewOpportunity {
    name: String,
    pipeline: Option<NameOrId>,
    stage: Option<NameOrId>,
    monetary_value: Option<f64>,
    assignee_id: Option<u64>,
}

/// `convertLead`'s input.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ConvertLead {
    id: u64,
    person: Option<NewPerson>,
    company: Option<NewCompany>,
    opportunity: Option<NewOpportunity>,
}

/// Converts a lead into a person, optionally with a company and an
/// opportunity whose pipeline and stage may be named.
///
/// # Errors
///
/// [`Failure`] when the input is refused, a name matches nothing, or
/// Copper refuses or answers unreadably.
pub fn convert_lead(
    api: &Api,
    transport: &mut impl Transport,
    input: &ConvertLead,
) -> Result<ToolResponse, Failure> {
    let mut details = Map::new();
    if let Some(person) = &input.person {
        details.insert(
            "person".into(),
            compact(json!({
                "name": person.name,
                "contact_type_id": person.contact_type_id,
                "assignee_id": person.assignee_id,
            })),
        );
    }
    if let Some(company) = &input.company {
        let chosen = match (company.id, &company.name) {
            (Some(id), None) => json!({ "id": id }),
            (None, Some(name)) => {
                compact(json!({ "name": name, "exact_match": company.exact_match }))
            }
            _ => return Err(invalid("company: give its id or its name (\"\" for none)")),
        };
        details.insert("company".into(), chosen);
    }
    if let Some(opportunity) = &input.opportunity {
        let (pipeline_id, stage_id) = placement(api, transport, opportunity)?;
        details.insert(
            "opportunity".into(),
            compact(json!({
                "name": opportunity.name,
                "pipeline_id": pipeline_id,
                "pipeline_stage_id": stage_id,
                "monetary_value": opportunity.monetary_value,
                "assignee_id": opportunity.assignee_id,
            })),
        );
    }
    let path = format!("/leads/{}/convert", input.id);
    let body = json!({ "details": details });
    let mut answer = one(transport, api.send(Method::Post, &path, &body))?;
    answer["leadId"] = input.id.into();
    structured(&answer)
}

/// The pipeline and stage ids of a new opportunity: ids as given, names
/// looked up (a stage named without a pipeline in whichever pipeline has
/// it, refused when several do).
fn placement(
    api: &Api,
    transport: &mut impl Transport,
    opportunity: &NewOpportunity,
) -> Result<(Option<u64>, Option<u64>), Failure> {
    let pipeline_id = opportunity.pipeline.as_ref().and_then(NameOrId::id);
    let stage_id = opportunity.stage.as_ref().and_then(NameOrId::id);
    let named = |wanted: &Option<NameOrId>, id: Option<u64>| wanted.is_some() && id.is_none();
    if !named(&opportunity.pipeline, pipeline_id) && !named(&opportunity.stage, stage_id) {
        return Ok((pipeline_id, stage_id));
    }
    let all = pipelines(api, transport)?;
    let pipeline = match &opportunity.pipeline {
        Some(wanted) => Some(pick(&all, wanted, "pipeline")?),
        None => None,
    };
    let Some(wanted) = &opportunity.stage else {
        return Ok((pipeline.map(id_of), None));
    };
    let candidates: Vec<&Value> = all
        .iter()
        .filter(|p| pipeline.is_none_or(|chosen| id_of(chosen) == id_of(p)))
        .collect();
    let holding: Vec<(&Value, &Value)> = candidates
        .iter()
        .filter_map(|p| {
            let stages = p["stages"].as_array()?;
            stages.iter().find(|s| wanted.matches(s)).map(|s| (*p, s))
        })
        .collect();
    match holding.as_slice() {
        [(pipeline, stage)] => Ok((Some(id_of(pipeline)), Some(id_of(stage)))),
        [] => {
            let stages: Vec<Value> = candidates
                .iter()
                .flat_map(|p| p["stages"].as_array().cloned().unwrap_or_default())
                .collect();
            Err(missing(&stages, wanted, "stage"))
        }
        several => Err(not_found(format!(
            "stage {:?} is in several pipelines ({}): name the pipeline",
            wanted.shown(),
            several
                .iter()
                .map(|(p, _)| str_of(p, "name"))
                .collect::<Vec<_>>()
                .join(", ")
        ))),
    }
}

/// The object `value` without its null keys; anything else as it is.
fn compact(value: Value) -> Value {
    match value {
        Value::Object(mut map) => {
            map.retain(|_, v| !v.is_null());
            Value::Object(map)
        }
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compact_drops_null_keys_of_objects_only() {
        assert_eq!(compact(json!({ "a": null, "b": 1 })), json!({ "b": 1 }));
        assert_eq!(compact(json!([null])), json!([null]));
    }
}
