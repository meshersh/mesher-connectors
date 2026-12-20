// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! `findCustomers`: one customer by id, the customers whose name or email
//! holds a text, or the newest customers. Nicereply's API cannot create or
//! change customers (`POST /customers` answers 405): its integrations add
//! them as people answer surveys.

use mesher_connectors_kit::{Failure, structured};
use mesher_sdk::ToolResponse;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::{Api, MAX_PAGE, fold, invalid, list, pick, uuid};

/// The most pages of 100 customers a search reads.
const MAX_SEARCH_PAGES: u64 = 20;

/// `findCustomers` input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Find {
    id: Option<String>,
    query: Option<String>,
    limit: Option<u64>,
}

/// A customer.
pub(crate) fn shape(customer: &Value) -> Value {
    Value::Object(pick(
        customer,
        &["id", "full_name", "email", "created_at", "updated_at"],
    ))
}

/// `findCustomers`: the customer with `id`; else those whose name or
/// email holds `query` (case ignored), newest first, read until `limit`
/// match or 2,000 were read; else the `limit` newest.
pub(crate) fn find(api: &mut Api<'_>, input: &Find) -> Result<ToolResponse, Failure> {
    let limit = input.limit.unwrap_or(25);
    if !(1..=MAX_PAGE).contains(&limit) {
        return Err(invalid(format!("limit must be 1 to {MAX_PAGE}")));
    }
    if let Some(id) = &input.id {
        if input.query.is_some() {
            return Err(invalid("give id or query, not both"));
        }
        let id = uuid("id", id)?;
        let customer = api.get(&format!("/customers/{id}"))?;
        return structured(&json!({
            "customers": [shape(&customer["data"])],
            "scanned": 1,
            "truncated": false,
        }));
    }
    let query = input.query.as_deref().map_or_default(fold);
    let size = if query.is_empty() {
        limit.max(10)
    } else {
        MAX_PAGE
    };
    let wanted = usize::try_from(limit).unwrap_or(usize::MAX);
    let mut found = Vec::new();
    let mut scanned = 0_usize;
    let mut truncated = false;
    for page in 1..=MAX_SEARCH_PAGES {
        let answer = api.get(&format!("/customers?page={page}&per_page={size}"))?;
        let items = list(answer.get("data"));
        scanned += items.len();
        found.extend(
            items
                .iter()
                .filter(|item| {
                    ["full_name", "email"].iter().any(|field| {
                        item[*field]
                            .as_str()
                            .is_some_and(|value| fold(value).contains(&query))
                    })
                })
                .map(shape),
        );
        let more = crate::has_next(&answer);
        if found.len() >= wanted || !more {
            truncated = more && found.len() >= wanted;
            break;
        }
        truncated = page == MAX_SEARCH_PAGES;
    }
    found.truncate(wanted);
    structured(&json!({
        "customers": found,
        "scanned": scanned,
        "truncated": truncated,
    }))
}
