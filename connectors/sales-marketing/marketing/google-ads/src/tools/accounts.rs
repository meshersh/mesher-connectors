// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! `listAccounts`: the accounts the user reaches, directly or through a
//! manager account, with their names, currencies and time zones.

use mesher_connectors_kit::{Failure, Transport, structured};
use mesher_sdk::ToolResponse;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::wire::{self, SearchSettings};
use crate::{Account, Api};

/// The most accounts with direct access that are described, one search
/// each; the rest are listed by id.
const MAX_DESCRIBED: usize = 50;

/// The deepest level of a manager's hierarchy a call may list.
const MAX_DEPTH: u8 = 10;

/// The most rows one account's hierarchy may give.
const MAX_ROWS: usize = 10_000;

/// `listAccounts`' input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ListAccounts {
    /// How many levels below a manager to list: 0 lists only the accounts
    /// the user reaches directly.
    depth: Option<u8>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Accessible {
    #[serde(default)]
    resource_names: Vec<String>,
}

/// One account.
#[derive(Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
struct AccountInfo {
    customer_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    descriptive_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    currency_code: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    time_zone: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    manager: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    test_account: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    status: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    hidden: Option<bool>,
    /// 0 for an account the user reaches directly, else how far below the
    /// manager it is.
    #[serde(skip_serializing_if = "Option::is_none")]
    level: Option<u64>,
    /// The manager to sign in through (`loginCustomerId`), for an account
    /// reached through one.
    #[serde(skip_serializing_if = "Option::is_none")]
    login_customer_id: Option<String>,
    /// Why the account could not be described, such as a cancelled one.
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct Accounts {
    accounts: Vec<AccountInfo>,
}

/// Every account the user reaches: each one with direct access, described
/// by its own `customer_client` row, then the accounts below each manager
/// down to `depth` levels.
pub fn list_accounts(
    api: &Api,
    transport: &mut impl Transport,
    input: &ListAccounts,
) -> Result<ToolResponse, Failure> {
    let depth = input.depth.unwrap_or(1).min(MAX_DEPTH);
    let listed: Accessible = wire::fetch(transport, api.get("/customers:listAccessibleCustomers"))?;
    let roots: Vec<String> = listed
        .resource_names
        .iter()
        .map(|name| name.trim_start_matches("customers/").to_owned())
        .collect();
    let query = format!(
        "SELECT customer_client.id, customer_client.descriptive_name, customer_client.currency_code, \
         customer_client.time_zone, customer_client.manager, customer_client.test_account, \
         customer_client.status, customer_client.hidden, customer_client.level \
         FROM customer_client WHERE customer_client.level <= {depth}"
    );
    let mut accounts: Vec<AccountInfo> = Vec::new();
    let mut below: Vec<AccountInfo> = Vec::new();
    for (n, root) in roots.iter().enumerate() {
        if n >= MAX_DESCRIBED {
            accounts.push(AccountInfo {
                customer_id: root.clone(),
                ..AccountInfo::default()
            });
            continue;
        }
        let account = Account {
            id: root.clone(),
            login: Some(root.clone()),
        };
        let rows = match wire::search(
            api,
            transport,
            &account,
            &query,
            MAX_ROWS,
            SearchSettings::default(),
        ) {
            Ok(searched) => searched.rows,
            Err(Failure::Api(refusal)) => {
                accounts.push(AccountInfo {
                    customer_id: root.clone(),
                    error: Some(wire::text_of(&refusal)),
                    ..AccountInfo::default()
                });
                continue;
            }
            Err(other) => return Err(other),
        };
        let mut rows: Vec<AccountInfo> = rows.iter().map(info).collect();
        rows.sort_by_key(|info| info.level);
        for mut info in rows {
            if info.level.unwrap_or_default() == 0 {
                info.customer_id.clone_from(root);
                accounts.push(info);
            } else {
                info.login_customer_id = Some(root.clone());
                below.push(info);
            }
        }
    }
    for info in below {
        if !accounts
            .iter()
            .any(|known| known.customer_id == info.customer_id)
        {
            accounts.push(info);
        }
    }
    structured(&Accounts { accounts })
}

/// The account a `customer_client` row describes.
fn info(row: &Value) -> AccountInfo {
    let client = row.get("customerClient").cloned().unwrap_or_default();
    let text = |key: &str| client.get(key).and_then(Value::as_str).map(str::to_owned);
    let flag = |key: &str| Some(client.get(key).and_then(Value::as_bool).unwrap_or(false));
    AccountInfo {
        customer_id: text("id").unwrap_or_default(),
        descriptive_name: text("descriptiveName"),
        currency_code: text("currencyCode"),
        time_zone: text("timeZone"),
        manager: flag("manager"),
        test_account: flag("testAccount"),
        status: text("status"),
        hidden: client.get("hidden").and_then(Value::as_bool),
        level: Some(super::count(client.get("level"))),
        login_customer_id: None,
        error: None,
    }
}
