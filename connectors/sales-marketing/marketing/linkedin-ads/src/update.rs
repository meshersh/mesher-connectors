// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! Changing campaigns, and the status of groups, campaigns and creatives:
//! Rest.li partial updates (`POST` with `X-RestLi-Method: PARTIAL_UPDATE`
//! and a `{"patch": {"$set": …, "$delete": […]}}` body).

use mesher_connectors_kit::{Failure, Transport, encode, structured};
use mesher_sdk::ToolResponse;
use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::accounts::{account_id, account_info};
use crate::targeting::Targeting;
use crate::{
    Ctx, Id, Kind, Money, Time, amounts, ids_of, invalid, locale, money, nullable, tool_error,
};

/// The most objects one `setStatus` changes.
const MAX_ITEMS: usize = 50;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct CampaignInput {
    account_id: Option<Id>,
    campaign_id: Id,
    name: Option<String>,
    daily_budget: Option<Money>,
    #[expect(clippy::option_option, reason = "left out, null and a value differ")]
    #[serde(default, deserialize_with = "nullable")]
    total_budget: Option<Option<Money>>,
    bid: Option<Money>,
    #[expect(clippy::option_option, reason = "left out, null and a value differ")]
    #[serde(default, deserialize_with = "nullable")]
    end: Option<Option<Time>>,
    targeting: Option<Targeting>,
    locale: Option<String>,
}

/// `updateCampaign`: one partial update of the fields given. It reads the
/// account's currency for amounts, and the campaign's start for a new end
/// (`LinkedIn` takes the whole run schedule).
pub(crate) fn update_campaign(
    ctx: &mut Ctx<impl Transport>,
    input: &CampaignInput,
) -> Result<ToolResponse, Failure> {
    let campaign = input.campaign_id.of(Kind::Campaign, "campaignId")?;
    let mut set = Map::new();
    let mut delete = Vec::new();
    if let Some(name) = &input.name {
        let name = name.trim();
        if name.is_empty() {
            return Err(invalid("name must not be blank"));
        }
        set.insert("name".into(), name.into());
    }
    if let Some(targeting) = &input.targeting {
        let locale = locale(input.locale.as_deref())?;
        let criteria = targeting.criteria()?.with_interface_locale(&locale);
        set.insert("targetingCriteria".into(), criteria.to_json());
    }
    let budgets = amounts(&[
        ("dailyBudget", input.daily_budget.as_ref()),
        (
            "totalBudget",
            input.total_budget.as_ref().and_then(Option::as_ref),
        ),
        ("unitCost", input.bid.as_ref()),
    ])?;
    if matches!(input.total_budget, Some(None)) {
        delete.push(Value::from("totalBudget"));
    }
    let end = match &input.end {
        Some(Some(end)) => Some(Some(end.millis("end")?)),
        Some(None) => Some(None),
        None => None,
    };
    if set.is_empty() && delete.is_empty() && budgets.is_empty() && end.is_none() {
        return Err(invalid(
            "nothing to change: give name, dailyBudget, totalBudget, bid, end or targeting",
        ));
    }
    let account = account_id(ctx, input.account_id.as_ref())?;
    let path = format!("adAccounts/{account}/adCampaigns/{campaign}");
    if !budgets.is_empty() {
        let currency = account_info(ctx, &account)?.currency;
        for (field, amount) in &budgets {
            set.insert((*field).into(), money(amount, &currency));
        }
    }
    if let Some(end) = end {
        let current = ctx.get(&path)?;
        let start = current["runSchedule"]["start"].as_i64().ok_or_else(|| {
            tool_error("LinkedIn sent the campaign without a start date to keep: nothing changed")
        })?;
        let mut run = Map::new();
        run.insert("start".into(), start.into());
        if let Some(end) = end {
            if end <= start {
                return Err(invalid("end must be after the campaign's start"));
            }
            run.insert("end".into(), end.into());
        }
        set.insert("runSchedule".into(), Value::Object(run));
    }
    let mut body = Map::new();
    let mut changed: Vec<Value> = set.keys().map(|key| Value::from(key.as_str())).collect();
    changed.extend(delete.iter().cloned());
    if !set.is_empty() {
        body.insert("$set".into(), Value::Object(set));
    }
    if !delete.is_empty() {
        body.insert("$delete".into(), Value::Array(delete));
    }
    let request = ctx.api.patch(&path, &Value::Object(body));
    ctx.send(request)?;
    structured(&json!({ "id": campaign, "accountId": account, "changed": changed }))
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct StatusInput {
    account_id: Option<Id>,
    status: String,
    #[serde(default)]
    campaign_group_ids: Vec<Id>,
    #[serde(default)]
    campaign_ids: Vec<Id>,
    #[serde(default)]
    creative_ids: Vec<Id>,
}

const STATUSES: [&str; 6] = [
    "ACTIVE",
    "PAUSED",
    "ARCHIVED",
    "DRAFT",
    "CANCELED",
    "PENDING_DELETION",
];

/// `setStatus`: one partial update per object; a refusal is reported for
/// its object and the others still change.
pub(crate) fn set_status(
    ctx: &mut Ctx<impl Transport>,
    input: &StatusInput,
) -> Result<ToolResponse, Failure> {
    let status = input.status.trim();
    if !STATUSES.contains(&status) {
        return Err(invalid(format!(
            "status {status:?}: use {}",
            STATUSES.join(", ")
        )));
    }
    let mut items = Vec::new();
    for (ids, kind, field) in [
        (&input.campaign_group_ids, Kind::Group, "campaignGroupIds"),
        (&input.campaign_ids, Kind::Campaign, "campaignIds"),
        (&input.creative_ids, Kind::Creative, "creativeIds"),
    ] {
        items.extend(ids_of(ids, kind, field)?.into_iter().map(|id| (kind, id)));
    }
    if items.is_empty() || items.len() > MAX_ITEMS {
        return Err(invalid(format!(
            "give 1 to {MAX_ITEMS} ids in campaignGroupIds, campaignIds or creativeIds"
        )));
    }
    let account = account_id(ctx, input.account_id.as_ref())?;
    let mut results = Vec::new();
    let mut failed = 0;
    for (kind, id) in items {
        let (label, path, field) = match kind {
            Kind::Group => ("campaignGroup", format!("adCampaignGroups/{id}"), "status"),
            Kind::Campaign => ("campaign", format!("adCampaigns/{id}"), "status"),
            _ => (
                "creative",
                format!("creatives/{}", encode(&kind.urn(&id))),
                "intendedStatus",
            ),
        };
        let request = ctx.api.patch(
            &format!("adAccounts/{account}/{path}"),
            &json!({ "$set": { field: status } }),
        );
        let mut result = Map::new();
        result.insert("kind".into(), label.into());
        result.insert("id".into(), id.into());
        match ctx.attempt(request)? {
            Ok(_) => {
                result.insert("ok".into(), true.into());
            }
            Err(error) => {
                failed += 1;
                result.insert("ok".into(), false.into());
                result.insert("error".into(), error.into());
            }
        }
        results.push(Value::Object(result));
    }
    structured(&json!({
        "accountId": account,
        "status": status,
        "changed": results.len() - failed,
        "failed": failed,
        "results": results,
    }))
}
