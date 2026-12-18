// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! `manageKeywords`: add keywords to ad groups, pause, enable, rebid or
//! remove existing ones and add negative keywords, in one mutate.

use mesher_connectors_kit::{Failure, Transport, structured};
use mesher_sdk::ToolResponse;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{MatchType, id, invalid, keyword_text, last_id, micros};
use crate::Api;
use crate::wire::{self, MutateOptions};

/// The most changes one call makes.
const MAX_OPERATIONS: usize = 5000;

/// A status a keyword can be set to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum KeywordStatus {
    Enabled,
    Paused,
}

impl KeywordStatus {
    fn as_str(self) -> &'static str {
        match self {
            Self::Enabled => "ENABLED",
            Self::Paused => "PAUSED",
        }
    }
}

/// A keyword to add.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Add {
    text: String,
    match_type: MatchType,
    ad_group_id: Option<String>,
    cpc_bid: Option<f64>,
    status: Option<KeywordStatus>,
}

/// A change to a keyword.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Update {
    criterion_id: String,
    ad_group_id: Option<String>,
    status: Option<KeywordStatus>,
    cpc_bid: Option<f64>,
}

/// A keyword to remove.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Remove {
    criterion_id: String,
    ad_group_id: Option<String>,
}

/// A negative keyword: for an ad group when it names one, else for a
/// campaign.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Negative {
    text: String,
    match_type: MatchType,
    campaign_id: Option<String>,
    ad_group_id: Option<String>,
}

/// `manageKeywords`' input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct ManageKeywords {
    customer_id: Option<String>,
    login_customer_id: Option<String>,
    ad_group_id: Option<String>,
    campaign_id: Option<String>,
    #[serde(default)]
    add: Vec<Add>,
    #[serde(default)]
    update: Vec<Update>,
    #[serde(default)]
    remove: Vec<Remove>,
    #[serde(default)]
    add_negatives: Vec<Negative>,
    #[serde(default)]
    validate_only: bool,
    #[serde(default)]
    partial_failure: bool,
}

/// What became of one change.
#[derive(Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
struct Outcome {
    action: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    text: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    match_type: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    campaign_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    ad_group_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    criterion_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    resource_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct Answer {
    customer_id: String,
    validate_only: bool,
    succeeded: usize,
    failed: usize,
    results: Vec<Outcome>,
}

/// The ad group an entry names, else the call's.
fn ad_group(own: Option<&String>, default: Option<&String>) -> Result<String, Failure> {
    let raw = own
        .or(default)
        .ok_or_else(|| invalid("a keyword change names no ad group: give adGroupId"))?;
    id(raw, "adGroupId")
}

/// Makes every change `input` asks for, in one mutate.
pub fn manage(
    api: &Api,
    transport: &mut impl Transport,
    input: &ManageKeywords,
) -> Result<ToolResponse, Failure> {
    let total =
        input.add.len() + input.update.len() + input.remove.len() + input.add_negatives.len();
    if total == 0 {
        return Err(invalid(
            "nothing to do: give add, update, remove or addNegatives",
        ));
    }
    if total > MAX_OPERATIONS {
        return Err(invalid(format!(
            "at most {MAX_OPERATIONS} changes per call"
        )));
    }
    let account = api.account(
        input.customer_id.as_deref(),
        input.login_customer_id.as_deref(),
    )?;
    let customer = &account.id;
    let default_group = input.ad_group_id.as_ref();
    let mut operations = Vec::with_capacity(total);
    let mut outcomes = Vec::with_capacity(total);
    for add in &input.add {
        let (operation, outcome) = add_keyword(customer, add, default_group)?;
        operations.push(operation);
        outcomes.push(outcome);
    }
    for update in &input.update {
        let (operation, outcome) = update_keyword(customer, update, default_group)?;
        operations.push(operation);
        outcomes.push(outcome);
    }
    for remove in &input.remove {
        let group = ad_group(remove.ad_group_id.as_ref(), default_group)?;
        let criterion_id = id(&remove.criterion_id, "criterionId")?;
        let name = format!("customers/{customer}/adGroupCriteria/{group}~{criterion_id}");
        operations.push(json!({ "adGroupCriterionOperation": { "remove": name } }));
        outcomes.push(Outcome {
            action: "remove",
            ad_group_id: Some(group),
            criterion_id: Some(criterion_id),
            ..Outcome::default()
        });
    }
    for negative in &input.add_negatives {
        let (operation, outcome) = add_negative(customer, negative, input.campaign_id.as_ref())?;
        operations.push(operation);
        outcomes.push(outcome);
    }
    let options = MutateOptions {
        validate_only: input.validate_only,
        partial_failure: input.partial_failure,
        response_content_type: None,
    };
    let mutated = wire::mutate(api, transport, &account, &operations, options)?;
    for (n, outcome) in outcomes.iter_mut().enumerate() {
        outcome.error = mutated.error(n);
        outcome.resource_name = mutated.resource_name(n);
        if outcome.action != "update" && outcome.action != "remove" {
            outcome.criterion_id = outcome.resource_name.as_deref().map(last_id);
        }
    }
    let failed = outcomes
        .iter()
        .filter(|outcome| outcome.error.is_some())
        .count();
    structured(&Answer {
        customer_id: account.id,
        validate_only: input.validate_only,
        succeeded: outcomes.len() - failed,
        failed,
        results: outcomes,
    })
}

/// The operation and outcome of adding `add`.
fn add_keyword(
    customer: &str,
    add: &Add,
    default_group: Option<&String>,
) -> Result<(Value, Outcome), Failure> {
    let group = ad_group(add.ad_group_id.as_ref(), default_group)?;
    let text = keyword_text(&add.text)?;
    let mut criterion = json!({
        "adGroup": format!("customers/{customer}/adGroups/{group}"),
        "status": add.status.unwrap_or(KeywordStatus::Enabled).as_str(),
        "keyword": { "text": text, "matchType": add.match_type.as_str() }
    });
    if let Some(bid) = add.cpc_bid {
        criterion["cpcBidMicros"] = json!(micros(bid, "cpcBid")?);
    }
    let outcome = Outcome {
        action: "add",
        text: Some(text),
        match_type: Some(add.match_type.as_str()),
        ad_group_id: Some(group),
        ..Outcome::default()
    };
    Ok((
        json!({ "adGroupCriterionOperation": { "create": criterion } }),
        outcome,
    ))
}

/// The operation and outcome of `update`.
fn update_keyword(
    customer: &str,
    update: &Update,
    default_group: Option<&String>,
) -> Result<(Value, Outcome), Failure> {
    let group = ad_group(update.ad_group_id.as_ref(), default_group)?;
    let criterion_id = id(&update.criterion_id, "criterionId")?;
    let name = format!("customers/{customer}/adGroupCriteria/{group}~{criterion_id}");
    let mut criterion = json!({ "resourceName": name });
    let mut mask = Vec::new();
    if let Some(status) = update.status {
        criterion["status"] = json!(status.as_str());
        mask.push("status");
    }
    if let Some(bid) = update.cpc_bid {
        criterion["cpcBidMicros"] = json!(micros(bid, "cpcBid")?);
        mask.push("cpcBidMicros");
    }
    if mask.is_empty() {
        return Err(invalid(format!(
            "update of keyword {criterion_id} changes nothing: give status or cpcBid"
        )));
    }
    let outcome = Outcome {
        action: "update",
        ad_group_id: Some(group),
        criterion_id: Some(criterion_id),
        ..Outcome::default()
    };
    Ok((
        json!({ "adGroupCriterionOperation": { "update": criterion, "updateMask": mask.join(",") } }),
        outcome,
    ))
}

/// The operation and outcome of adding `negative`, to its ad group if it
/// names one, else to its campaign or `default_campaign`.
fn add_negative(
    customer: &str,
    negative: &Negative,
    default_campaign: Option<&String>,
) -> Result<(Value, Outcome), Failure> {
    let text = keyword_text(&negative.text)?;
    let keyword = json!({ "text": text, "matchType": negative.match_type.as_str() });
    let mut outcome = Outcome {
        action: "addNegative",
        text: Some(text),
        match_type: Some(negative.match_type.as_str()),
        ..Outcome::default()
    };
    if let Some(group) = &negative.ad_group_id {
        let group = id(group, "adGroupId")?;
        let operation = json!({ "adGroupCriterionOperation": { "create": {
            "adGroup": format!("customers/{customer}/adGroups/{group}"),
            "negative": true,
            "keyword": keyword
        } } });
        outcome.ad_group_id = Some(group);
        return Ok((operation, outcome));
    }
    let campaign = negative
        .campaign_id
        .as_ref()
        .or(default_campaign)
        .ok_or_else(|| {
            invalid("a negative keyword names no campaign: give campaignId (or adGroupId)")
        })?;
    let campaign = id(campaign, "campaignId")?;
    let operation = json!({ "campaignCriterionOperation": { "create": {
        "campaign": format!("customers/{customer}/campaigns/{campaign}"),
        "negative": true,
        "keyword": keyword
    } } });
    outcome.campaign_id = Some(campaign);
    Ok((operation, outcome))
}
