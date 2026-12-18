// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! Requests and answers every tool shares: sending, the API's errors,
//! GAQL searches that follow pages and `GoogleAdsService.Mutate`.
//!
//! A refusal's top-level message is generic ("Request contains an invalid
//! argument."): what went wrong is in the `GoogleAdsFailure` among its
//! `details`, one entry per error with a message, a code and the field it
//! is about. Tool errors quote those.

use std::fmt::Write as _;

use mesher_connectors_kit::{Failure, MAX_ERROR_CHARS, Transport, cut, refusal as kit_refusal};
use mesher_sdk::http::{Request, Response};
use mesher_sdk::{ConnectorError, ToolResponse};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{Account, Api, PROVIDER};

/// The answer to `request`: its JSON, or, when the API refused, what the
/// refusal says.
fn answer(
    transport: &mut impl Transport,
    request: Request,
) -> Result<Result<Value, String>, Failure> {
    let response = transport.send(request)?;
    if !(200..300).contains(&response.status) {
        return Ok(Err(refusal(&response)));
    }
    serde_json::from_slice(&response.body)
        .map(Ok)
        .map_err(|err| unreadable(&err))
}

/// Sends `request` and decodes a 2xx answer; a refusal stops the tool with
/// a tool error.
pub fn fetch<T: DeserializeOwned>(
    transport: &mut impl Transport,
    request: Request,
) -> Result<T, Failure> {
    let value = answer(transport, request)?.map_err(refused)?;
    decode(value)
}

/// The tool error of a refusal.
pub fn refused(text: String) -> Failure {
    Failure::Api(ToolResponse::error(text))
}

/// The text of a tool error made by [`refused`].
pub fn text_of(response: &ToolResponse) -> String {
    let blocks: Value = serde_json::from_str(&response.content).unwrap_or_default();
    blocks
        .pointer("/0/text")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned()
}

/// `value` as `T`.
fn decode<T: DeserializeOwned>(value: Value) -> Result<T, Failure> {
    serde_json::from_value(value).map_err(|err| unreadable(&err))
}

fn unreadable(err: &serde_json::Error) -> Failure {
    Failure::Connector(ConnectorError::Upstream(format!(
        "{PROVIDER} sent an answer that could not be read: {err}"
    )))
}

/// What a refusal says: each error of its `GoogleAdsFailure` (message,
/// code and field), else the message the kit finds.
fn refusal(response: &Response) -> String {
    let body = serde_json::from_slice::<Value>(&response.body).unwrap_or_default();
    let status = body.get("error").unwrap_or(&body);
    let Some(failure) = failure_of(status) else {
        return kit_refusal(PROVIDER, response);
    };
    let mut text = AdsError::all(failure)
        .iter()
        .map(AdsError::to_string)
        .collect::<Vec<_>>()
        .join("; ");
    if let Some(id) = failure.get("requestId").and_then(Value::as_str) {
        let _ = write!(text, " (request id {id})");
    }
    format!(
        "{PROVIDER} answered {}: {}",
        response.status,
        cut(&text, MAX_ERROR_CHARS)
    )
}

/// The `GoogleAdsFailure` among the `details` of a `google.rpc.Status`,
/// if it lists any error.
fn failure_of(status: &Value) -> Option<&Value> {
    status.get("details")?.as_array()?.iter().find(|detail| {
        detail
            .get("errors")
            .and_then(Value::as_array)
            .is_some_and(|errors| !errors.is_empty())
    })
}

/// One error of a `GoogleAdsFailure`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AdsError {
    /// The operation it is about: the first index of its field path.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub operation_index: Option<u64>,
    pub message: String,
    /// `<kind>.<code>`, such as `queryError.BAD_FIELD_NAME`.
    pub error_code: String,
    /// The field, such as `operations[0].create.name`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub field_path: Option<String>,
}

impl AdsError {
    /// Every error `failure` lists.
    pub fn all(failure: &Value) -> Vec<Self> {
        failure
            .get("errors")
            .and_then(Value::as_array)
            .map_or_default(|errors| errors.iter().map(Self::of).collect())
    }

    fn of(error: &Value) -> Self {
        let error_code = error
            .get("errorCode")
            .and_then(Value::as_object)
            .and_then(|code| code.iter().next())
            .map_or_default(|(kind, code)| format!("{kind}.{}", code.as_str().unwrap_or_default()));
        let elements = error
            .pointer("/location/fieldPathElements")
            .and_then(Value::as_array)
            .map_or_default(Vec::as_slice);
        let path = elements
            .iter()
            .map(|element| {
                let name = element
                    .get("fieldName")
                    .and_then(Value::as_str)
                    .unwrap_or_default();
                match element.get("index").and_then(Value::as_u64) {
                    Some(index) => format!("{name}[{index}]"),
                    None => name.to_owned(),
                }
            })
            .collect::<Vec<_>>()
            .join(".");
        Self {
            operation_index: elements
                .first()
                .and_then(|element| element.get("index"))
                .and_then(Value::as_u64),
            message: error
                .get("message")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned(),
            error_code,
            field_path: (!path.is_empty()).then_some(path),
        }
    }
}

impl std::fmt::Display for AdsError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let at = self
            .field_path
            .as_ref()
            .map_or_default(|path| format!(" at {path}"));
        write!(f, "{} ({}{at})", self.message, self.error_code)
    }
}

/// `GoogleAdsService.Search`'s request.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct SearchBody<'a> {
    query: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    page_token: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    search_settings: Option<SearchSettings>,
}

/// What a search returns besides its rows.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchSettings {
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub return_total_results_count: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub return_summary_row: bool,
}

/// One page of a search.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SearchPage {
    #[serde(default)]
    results: Vec<Value>,
    next_page_token: Option<String>,
    field_mask: Option<String>,
    total_results_count: Option<String>,
    summary_row: Option<Value>,
}

/// The rows of a search, at most the number asked for.
#[derive(Debug, Default, PartialEq)]
pub struct Searched {
    pub rows: Vec<Value>,
    pub field_mask: Option<String>,
    pub total_results_count: Option<u64>,
    pub summary_row: Option<Value>,
    /// More rows matched than were kept.
    pub truncated: bool,
}

/// Runs the GAQL `query` for `account`, following pages until `max_rows`
/// rows are in.
pub fn search(
    api: &Api,
    transport: &mut impl Transport,
    account: &Account,
    query: &str,
    max_rows: usize,
    settings: SearchSettings,
) -> Result<Searched, Failure> {
    let settings = (settings != SearchSettings::default()).then_some(settings);
    let mut searched = Searched::default();
    let mut page_token = None;
    loop {
        let body = SearchBody {
            query,
            page_token,
            search_settings: settings,
        };
        let page: SearchPage = fetch(transport, api.post(account, "/googleAds:search", &body))?;
        searched.rows.extend(page.results);
        searched.field_mask = page.field_mask.or(searched.field_mask);
        searched.summary_row = page.summary_row.or(searched.summary_row);
        if let Some(total) = page.total_results_count {
            searched.total_results_count = total.parse().ok();
        }
        if searched.rows.len() >= max_rows {
            searched.truncated = searched.rows.len() > max_rows || page.next_page_token.is_some();
            searched.rows.truncate(max_rows);
            return Ok(searched);
        }
        match page.next_page_token {
            Some(token) if !token.is_empty() => page_token = Some(token),
            _ => return Ok(searched),
        }
    }
}

/// `GoogleAdsService.Mutate`'s request.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct MutateBody<'a> {
    mutate_operations: &'a [Value],
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    partial_failure: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    validate_only: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    response_content_type: Option<&'a str>,
}

/// How a mutate runs.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct MutateOptions<'a> {
    /// Check the operations without making a change.
    pub validate_only: bool,
    /// Make the valid operations even when others fail.
    pub partial_failure: bool,
    /// `RESOURCE_NAME_ONLY` or `MUTABLE_RESOURCE`.
    pub response_content_type: Option<&'a str>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct MutateAnswer {
    #[serde(default)]
    mutate_operation_responses: Vec<Value>,
    partial_failure_error: Option<Value>,
}

/// What a mutate did: a result per operation (empty for one that failed
/// or was only validated) and the errors of the operations that failed.
#[derive(Debug, Default, PartialEq)]
pub struct Mutated {
    pub results: Vec<Value>,
    pub errors: Vec<AdsError>,
}

impl Mutated {
    /// The resource name the `n`th operation made or changed, if any.
    pub fn resource_name(&self, n: usize) -> Option<String> {
        self.results
            .get(n)?
            .as_object()?
            .values()
            .find_map(|result| result.get("resourceName")?.as_str())
            .map(str::to_owned)
    }

    /// The errors of the `n`th operation, joined.
    pub fn error(&self, n: usize) -> Option<String> {
        let errors: Vec<String> = self
            .errors
            .iter()
            .filter(|error| error.operation_index == u64::try_from(n).ok())
            .map(ToString::to_string)
            .collect();
        (!errors.is_empty()).then(|| errors.join("; "))
    }
}

/// Runs `operations` for `account` in one `GoogleAdsService.Mutate`.
pub fn mutate(
    api: &Api,
    transport: &mut impl Transport,
    account: &Account,
    operations: &[Value],
    options: MutateOptions<'_>,
) -> Result<Mutated, Failure> {
    let body = MutateBody {
        mutate_operations: operations,
        partial_failure: options.partial_failure,
        validate_only: options.validate_only,
        response_content_type: options.response_content_type,
    };
    let answer: MutateAnswer = fetch(transport, api.post(account, "/googleAds:mutate", &body))?;
    Ok(Mutated {
        results: answer.mutate_operation_responses,
        errors: answer
            .partial_failure_error
            .as_ref()
            .and_then(failure_of)
            .map_or_default(AdsError::all),
    })
}
