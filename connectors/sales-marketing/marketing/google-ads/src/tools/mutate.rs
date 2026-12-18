// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! `mutate`: any create, update or remove the other tools do not cover,
//! as `GoogleAdsService.Mutate` operations, atomic unless asked
//! otherwise.

use mesher_connectors_kit::{Failure, Transport, structured};
use mesher_sdk::ToolResponse;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::invalid;
use crate::Api;
use crate::wire::{self, AdsError, MutateOptions};

/// The most operations one call sends.
const MAX_OPERATIONS: usize = 5000;

/// What the API returns for each operation that worked.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ContentType {
    ResourceNameOnly,
    MutableResource,
}

/// `mutate`'s input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Mutate {
    customer_id: Option<String>,
    login_customer_id: Option<String>,
    operations: Vec<Value>,
    #[serde(default)]
    validate_only: bool,
    #[serde(default)]
    partial_failure: bool,
    response_content_type: Option<ContentType>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct Answer {
    customer_id: String,
    validate_only: bool,
    results: Vec<Value>,
    resource_names: Vec<Option<String>>,
    errors: Vec<AdsError>,
}

/// Sends `input`'s operations in one mutate.
pub fn mutate(
    api: &Api,
    transport: &mut impl Transport,
    input: &Mutate,
) -> Result<ToolResponse, Failure> {
    if input.operations.is_empty() || input.operations.len() > MAX_OPERATIONS {
        return Err(invalid(format!("give 1 to {MAX_OPERATIONS} operations")));
    }
    for (n, operation) in input.operations.iter().enumerate() {
        let shaped = operation.as_object().is_some_and(|operation| {
            operation.len() == 1 && operation.keys().all(|key| key.ends_with("Operation"))
        });
        if !shaped {
            return Err(invalid(format!(
                "operations[{n}] must be an object with one <resource>Operation key, \
                 such as {{\"campaignOperation\": {{\"update\": {{…}}, \"updateMask\": \"status\"}}}}"
            )));
        }
    }
    let account = api.account(
        input.customer_id.as_deref(),
        input.login_customer_id.as_deref(),
    )?;
    let options = MutateOptions {
        validate_only: input.validate_only,
        partial_failure: input.partial_failure,
        response_content_type: input.response_content_type.map(|kind| match kind {
            ContentType::ResourceNameOnly => "RESOURCE_NAME_ONLY",
            ContentType::MutableResource => "MUTABLE_RESOURCE",
        }),
    };
    let mutated = wire::mutate(api, transport, &account, &input.operations, options)?;
    let resource_names = (0..mutated.results.len())
        .map(|n| mutated.resource_name(n))
        .collect();
    structured(&Answer {
        customer_id: account.id,
        validate_only: input.validate_only,
        resource_names,
        results: mutated.results,
        errors: mutated.errors,
    })
}
