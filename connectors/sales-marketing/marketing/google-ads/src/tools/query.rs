// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! `query`: any GAQL query for one account, its rows as the API returns
//! them.

use mesher_connectors_kit::{Failure, Transport, structured};
use mesher_sdk::ToolResponse;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::invalid;
use crate::Api;
use crate::wire::{self, SearchSettings};

/// The rows a query returns unless it says.
const DEFAULT_ROWS: usize = 1000;

/// The most rows a query may return.
const MAX_ROWS: usize = 50_000;

/// `query`'s input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct RunQuery {
    query: String,
    customer_id: Option<String>,
    login_customer_id: Option<String>,
    max_rows: Option<usize>,
    #[serde(default)]
    return_total_results_count: bool,
    #[serde(default)]
    return_summary_row: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct Answer {
    customer_id: String,
    rows: Vec<Value>,
    row_count: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    field_mask: Option<String>,
    truncated: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    total_results_count: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    summary_row: Option<Value>,
}

/// Runs `input`'s GAQL query, following pages up to `maxRows` rows.
pub fn query(
    api: &Api,
    transport: &mut impl Transport,
    input: &RunQuery,
) -> Result<ToolResponse, Failure> {
    let text = input.query.trim();
    if text.is_empty() {
        return Err(invalid(
            "query is empty: give a GAQL query, such as SELECT campaign.id, campaign.name FROM campaign",
        ));
    }
    let max_rows = input.max_rows.unwrap_or(DEFAULT_ROWS);
    if !(1..=MAX_ROWS).contains(&max_rows) {
        return Err(invalid(format!("maxRows must be 1 to {MAX_ROWS}")));
    }
    let account = api.account(
        input.customer_id.as_deref(),
        input.login_customer_id.as_deref(),
    )?;
    let settings = SearchSettings {
        return_total_results_count: input.return_total_results_count,
        return_summary_row: input.return_summary_row,
    };
    let searched = wire::search(api, transport, &account, text, max_rows, settings)?;
    structured(&Answer {
        customer_id: account.id,
        row_count: searched.rows.len(),
        rows: searched.rows,
        field_mask: searched.field_mask,
        truncated: searched.truncated,
        total_results_count: searched.total_results_count,
        summary_row: searched.summary_row,
    })
}
