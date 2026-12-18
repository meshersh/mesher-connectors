// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! `updateCampaign`: pause, enable or remove a campaign, rename it or
//! change its daily budget, in one atomic mutate after reading what it is
//! now.

use mesher_connectors_kit::{Failure, Transport, structured};
use mesher_sdk::ToolResponse;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{count, id, invalid, micros, number, units};
use crate::Api;
use crate::wire::{self, MutateOptions, SearchSettings};

/// A status a campaign can be set to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum CampaignStatus {
    Enabled,
    Paused,
    Removed,
}

/// `updateCampaign`'s input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct UpdateCampaign {
    customer_id: Option<String>,
    login_customer_id: Option<String>,
    campaign_id: String,
    status: Option<CampaignStatus>,
    name: Option<String>,
    daily_budget: Option<f64>,
    #[serde(default)]
    change_shared_budget: bool,
    #[serde(default)]
    validate_only: bool,
}

/// A campaign's state, before or after.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct State {
    name: String,
    status: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    daily_budget: Option<f64>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct Answer {
    customer_id: String,
    campaign_id: String,
    resource_name: String,
    validate_only: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    currency_code: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    budget_resource_name: Option<String>,
    before: State,
    after: State,
}

/// Applies `input`'s changes to one campaign.
pub fn update(
    api: &Api,
    transport: &mut impl Transport,
    input: &UpdateCampaign,
) -> Result<ToolResponse, Failure> {
    let campaign_id = id(&input.campaign_id, "campaignId")?;
    let name = input
        .name
        .as_deref()
        .map(|name| {
            let name = name.trim();
            if name.is_empty() || name.contains(['\n', '\r']) {
                Err(invalid("name must be one line of text"))
            } else {
                Ok(name.to_owned())
            }
        })
        .transpose()?;
    let amount = input
        .daily_budget
        .map(|amount| micros(amount, "dailyBudget"))
        .transpose()?;
    let removing = input.status == Some(CampaignStatus::Removed);
    if input.status.is_none() && name.is_none() && amount.is_none() {
        return Err(invalid(
            "nothing to change: give status, name or dailyBudget",
        ));
    }
    if removing && (name.is_some() || amount.is_some()) {
        return Err(invalid("a campaign being removed takes no other change"));
    }
    let account = api.account(
        input.customer_id.as_deref(),
        input.login_customer_id.as_deref(),
    )?;
    let query = format!(
        "SELECT campaign.id, campaign.name, campaign.status, campaign.campaign_budget, \
         campaign_budget.amount_micros, campaign_budget.period, campaign_budget.reference_count, \
         customer.currency_code FROM campaign WHERE campaign.id = {campaign_id}"
    );
    let found = wire::search(
        api,
        transport,
        &account,
        &query,
        1,
        SearchSettings::default(),
    )?;
    let Some(row) = found.rows.first() else {
        return Err(wire::refused(format!(
            "Google Ads has no campaign {campaign_id} in account {}",
            account.id
        )));
    };
    let resource_name = format!("customers/{}/campaigns/{campaign_id}", account.id);
    let budget = text(row, "/campaign/campaignBudget");
    let before = State {
        name: text(row, "/campaign/name"),
        status: text(row, "/campaign/status"),
        daily_budget: row
            .pointer("/campaignBudget/amountMicros")
            .map(|amount| units(number(Some(amount)))),
    };
    let mut operations = Vec::new();
    if let Some(amount) = amount {
        check_budget(row, &campaign_id, input.change_shared_budget)?;
        operations.push(json!({ "campaignBudgetOperation": {
            "update": { "resourceName": budget, "amountMicros": amount },
            "updateMask": "amountMicros"
        } }));
    }
    operations.extend(campaign_operation(
        &resource_name,
        name.as_deref(),
        input.status,
    ));
    let options = MutateOptions {
        validate_only: input.validate_only,
        ..MutateOptions::default()
    };
    wire::mutate(api, transport, &account, &operations, options)?;
    let after = State {
        name: name.unwrap_or_else(|| before.name.clone()),
        status: input.status.map_or_else(
            || before.status.clone(),
            |status| status_name(status).to_owned(),
        ),
        daily_budget: input
            .daily_budget
            .map(|amount| units(amount * 1_000_000.0))
            .or(before.daily_budget),
    };
    structured(&Answer {
        customer_id: account.id,
        campaign_id,
        resource_name,
        validate_only: input.validate_only,
        currency_code: row
            .pointer("/customer/currencyCode")
            .and_then(Value::as_str)
            .map(str::to_owned),
        budget_resource_name: (!budget.is_empty()).then_some(budget),
        before,
        after,
    })
}

/// The text at `pointer` in `row`, empty when absent.
fn text(row: &Value, pointer: &str) -> String {
    row.pointer(pointer)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned()
}

/// Refuses a budget change the campaign's budget cannot take: one that is
/// not daily, or one other campaigns share unless `shared_ok`.
fn check_budget(row: &Value, campaign_id: &str, shared_ok: bool) -> Result<(), Failure> {
    let period = text(row, "/campaignBudget/period");
    if !matches!(period.as_str(), "" | "DAILY") {
        return Err(wire::refused(format!(
            "campaign {campaign_id}'s budget is not daily ({period}): change it in Google Ads"
        )));
    }
    let shared_by = count(row.pointer("/campaignBudget/referenceCount"));
    if shared_by > 1 && !shared_ok {
        return Err(wire::refused(format!(
            "campaign {campaign_id}'s budget is shared by {shared_by} campaigns: \
             pass changeSharedBudget: true to change it for all of them"
        )));
    }
    Ok(())
}

/// The campaign operation of a new name or status, if there is one.
fn campaign_operation(
    resource_name: &str,
    name: Option<&str>,
    status: Option<CampaignStatus>,
) -> Option<Value> {
    if status == Some(CampaignStatus::Removed) {
        return Some(json!({ "campaignOperation": { "remove": resource_name } }));
    }
    let mut campaign = json!({ "resourceName": resource_name });
    let mut mask = Vec::new();
    if let Some(name) = name {
        campaign["name"] = json!(name);
        mask.push("name");
    }
    if let Some(status) = status {
        campaign["status"] = json!(status_name(status));
        mask.push("status");
    }
    (!mask.is_empty()).then(
        || json!({ "campaignOperation": { "update": campaign, "updateMask": mask.join(",") } }),
    )
}

fn status_name(status: CampaignStatus) -> &'static str {
    match status {
        CampaignStatus::Enabled => "ENABLED",
        CampaignStatus::Paused => "PAUSED",
        CampaignStatus::Removed => "REMOVED",
    }
}
