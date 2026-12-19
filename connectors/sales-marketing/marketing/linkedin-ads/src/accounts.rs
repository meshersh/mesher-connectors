// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! Ad accounts: the ones a member reaches with their role
//! (`adAccountUsers?q=authenticatedUser`, `adAccounts?q=search`), finding
//! the one a tool works on, and an account's currency and name.

use std::collections::HashMap;

use mesher_connectors_kit::{Failure, Transport, structured};
use mesher_sdk::ToolResponse;
use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::{Ctx, Id, Kind, elements, last_part, next_page, put, restli, text_of, tool_error};

/// The most pages of accounts one call reads (1,000 accounts each).
const MAX_PAGES: usize = 10;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ListInput {
    #[serde(default)]
    statuses: Vec<String>,
    test: Option<bool>,
}

/// `listAdAccounts`: the accounts the member reaches, with their role.
pub(crate) fn list_ad_accounts(
    ctx: &mut Ctx<impl Transport>,
    input: &ListInput,
) -> Result<ToolResponse, Failure> {
    let roles: HashMap<String, String> = roles(ctx)?
        .into_iter()
        .filter_map(|(account, role)| Some((account, role?)))
        .collect();
    let search = restli::search(&[("status", input.statuses.clone())], input.test)
        .map_or_default(|search| format!("&search={search}"));
    let mut accounts = Vec::new();
    let mut token: Option<String> = None;
    for _ in 0..MAX_PAGES {
        let page = token.take().map_or_default(|token| {
            format!("&pageToken={}", mesher_connectors_kit::encode(&token))
        });
        let answer = ctx.get(&format!("adAccounts?q=search{search}&pageSize=1000{page}"))?;
        accounts.extend(
            elements(&answer)
                .iter()
                .map(|account| summary(account, &roles)),
        );
        token = next_page(&answer);
        if token.is_none() {
            break;
        }
    }
    structured(&json!({ "count": accounts.len(), "accounts": accounts }))
}

/// An account as `listAdAccounts` shows it.
fn summary(account: &Value, roles: &HashMap<String, String>) -> Value {
    let id = text_of(&account["id"]).unwrap_or_default();
    let mut out = Map::new();
    out.insert("id".into(), id.clone().into());
    for key in [
        "name",
        "currency",
        "status",
        "type",
        "test",
        "servingStatuses",
        "reference",
    ] {
        put(&mut out, key, account.get(key).cloned());
    }
    put(&mut out, "role", roles.get(&id).cloned().map(Value::from));
    Value::Object(out)
}

/// The accounts the member has a role on, with the role, in `LinkedIn`'s
/// order.
fn roles(ctx: &mut Ctx<impl Transport>) -> Result<Vec<(String, Option<String>)>, Failure> {
    let answer = ctx.get("adAccountUsers?q=authenticatedUser&count=1000")?;
    let mut roles: Vec<(String, Option<String>)> = Vec::new();
    for user in elements(&answer) {
        let Some(account) = user["account"].as_str().map(last_part) else {
            continue;
        };
        if !roles.iter().any(|(seen, _)| *seen == account) {
            roles.push((account, user["role"].as_str().map(str::to_owned)));
        }
    }
    Ok(roles)
}

/// The account a tool works on: `given`, else the one account the member
/// has a role on; with none or several, a tool error that says what to
/// pass.
pub(crate) fn account_id(
    ctx: &mut Ctx<impl Transport>,
    given: Option<&Id>,
) -> Result<String, Failure> {
    if let Some(id) = given {
        return id.of(Kind::Account, "accountId");
    }
    let mut roles = roles(ctx)?;
    match roles.len() {
        1 => Ok(roles.remove(0).0),
        0 => Err(tool_error(
            "You have no role on any LinkedIn ad account: ask an account manager to add you in Campaign Manager, or pass accountId",
        )),
        _ => {
            let ids: Vec<String> = roles.into_iter().map(|(id, _)| id).collect();
            Err(tool_error(format!(
                "You reach {} ad accounts: pass accountId, one of {} (listAdAccounts gives their names)",
                ids.len(),
                ids.join(", ")
            )))
        }
    }
}

/// What tools need to know of an account.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct AccountInfo {
    pub(crate) name: Option<String>,
    pub(crate) currency: String,
    pub(crate) reference: Option<String>,
}

/// The account's name, currency and reference (`GET adAccounts/{id}`).
pub(crate) fn account_info(
    ctx: &mut Ctx<impl Transport>,
    account: &str,
) -> Result<AccountInfo, Failure> {
    let answer = ctx.get(&format!("adAccounts/{account}"))?;
    let text = |key: &str| answer[key].as_str().map(str::to_owned);
    Ok(AccountInfo {
        name: text("name"),
        currency: text("currency").unwrap_or_else(|| "USD".to_owned()),
        reference: text("reference"),
    })
}
