// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! The language of a text, found inside the connector: no account, and
//! nothing is sent anywhere (the manifest asks for no permission at all).
//!
//! Every answer ranks the likely languages with a probability each. How those
//! are computed, and how they were fitted, is in [`detect`]'s module.

use std::str::FromStr;

use mesher_connectors_kit::{Failure, finish, structured};
use mesher_sdk::skills::Skills;
use mesher_sdk::{Connector, ConnectorError, ToolRequest, ToolResponse};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use whatlang::Lang;

use crate::detect::{Guess, detect};
use crate::language::{code_and_name, parse_all};

mod detect;
mod language;

mesher_sdk::manifest!("manifest.json");
mesher_sdk::skills!("skills");

/// The most languages an answer ranks.
const MAX_LIMIT: usize = 10;
/// The languages `detectLanguage` ranks unless the call says.
const DEFAULT_LIMIT: usize = 5;
/// The languages `detectBatch` ranks per text unless the call says.
const DEFAULT_BATCH_LIMIT: usize = 1;
/// The most texts `detectBatch` takes.
const MAX_TEXTS: usize = 500;
/// The probability from which the first language is called reliable.
const RELIABLE: f64 = 0.9;

/// The connector.
#[derive(Debug)]
pub struct LanguageDetector;

impl Connector for LanguageDetector {
    fn call_tool(request: ToolRequest) -> Result<ToolResponse, ConnectorError> {
        finish(run(&request))
    }

    fn skills() -> &'static Skills {
        &SKILLS
    }
}

mesher_sdk::export_connector!(LanguageDetector);

/// The tools, by name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tool {
    DetectLanguage,
    DetectBatch,
}

impl FromStr for Tool {
    type Err = ConnectorError;

    fn from_str(name: &str) -> Result<Self, Self::Err> {
        match name {
            "detectLanguage" => Ok(Self::DetectLanguage),
            "detectBatch" => Ok(Self::DetectBatch),
            other => Err(ConnectorError::NotFound(format!("no tool named {other}"))),
        }
    }
}

/// Runs the tool `request` names.
///
/// # Errors
///
/// Bad input and an unknown tool are a [`Failure::Connector`].
pub fn run(request: &ToolRequest) -> Result<ToolResponse, Failure> {
    match request.tool.parse()? {
        Tool::DetectLanguage => detect_language(&input(request)?),
        Tool::DetectBatch => detect_batch(&input(request)?),
    }
}

/// The request's body, read as the tool's input.
fn input<T: DeserializeOwned>(request: &ToolRequest) -> Result<T, ConnectorError> {
    serde_json::from_str(&request.body).map_err(|e| ConnectorError::InvalidInput(e.to_string()))
}

/// `limit`, or `default` when the call names none.
fn limit_of(limit: Option<usize>, default: usize) -> Result<usize, ConnectorError> {
    let limit = limit.unwrap_or(default);
    if (1..=MAX_LIMIT).contains(&limit) {
        return Ok(limit);
    }
    Err(ConnectorError::InvalidInput(format!(
        "limit is {limit}: use 1 to {MAX_LIMIT}"
    )))
}

/// `detectLanguage`'s input.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct DetectLanguage {
    text: String,
    languages: Option<Vec<String>>,
    limit: Option<usize>,
}

/// `detectBatch`'s input.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct DetectBatch {
    texts: Vec<String>,
    languages: Option<Vec<String>>,
    limit: Option<usize>,
}

/// One likely language.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct Ranked {
    code: &'static str,
    iso6393: &'static str,
    name: &'static str,
    probability: f64,
}

/// What one text is written in.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct Detected {
    languages: Vec<Ranked>,
    reliable: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    script: Option<String>,
}

impl Detected {
    /// The answer for `text`: its `limit` likeliest languages, of `allowed`
    /// when the call names some.
    fn of(text: &str, allowed: Option<&[Lang]>, limit: usize) -> Self {
        let Guess { script, languages } = detect(text, allowed);
        let languages: Vec<Ranked> = languages
            .into_iter()
            .take(limit)
            .map(|(lang, probability)| {
                let (code, name) = code_and_name(lang);
                Ranked {
                    code,
                    iso6393: lang.code(),
                    name,
                    probability,
                }
            })
            .collect();
        Self {
            reliable: languages
                .first()
                .is_some_and(|first| first.probability >= RELIABLE),
            languages,
            script,
        }
    }
}

/// One text's place in the call and its answer.
#[derive(Debug, Serialize)]
struct BatchResult {
    index: usize,
    #[serde(flatten)]
    detected: Detected,
}

/// How many texts have a language as their likeliest.
#[derive(Debug, Serialize)]
struct Tally {
    code: &'static str,
    name: &'static str,
    count: usize,
}

/// `detectBatch`'s answer.
#[derive(Debug, Serialize)]
struct Batch {
    results: Vec<BatchResult>,
    counts: Vec<Tally>,
    unreliable: usize,
    undetected: usize,
}

/// The likely languages of one text.
fn detect_language(input: &DetectLanguage) -> Result<ToolResponse, Failure> {
    let limit = limit_of(input.limit, DEFAULT_LIMIT)?;
    let allowed = parse_all(input.languages.as_deref())?;
    structured(&Detected::of(&input.text, allowed.as_deref(), limit))
}

/// The likely languages of each of many texts, and how many texts each
/// language has.
fn detect_batch(input: &DetectBatch) -> Result<ToolResponse, Failure> {
    let limit = limit_of(input.limit, DEFAULT_BATCH_LIMIT)?;
    let allowed = parse_all(input.languages.as_deref())?;
    let given = input.texts.len();
    if !(1..=MAX_TEXTS).contains(&given) {
        return Err(ConnectorError::InvalidInput(format!(
            "texts has {given} texts: give 1 to {MAX_TEXTS}"
        ))
        .into());
    }

    let mut counts: Vec<Tally> = Vec::new();
    let (mut unreliable, mut undetected) = (0, 0);
    let mut results = Vec::with_capacity(given);
    for (index, text) in input.texts.iter().enumerate() {
        let detected = Detected::of(text, allowed.as_deref(), limit);
        if let Some(first) = detected.languages.first() {
            unreliable += usize::from(!detected.reliable);
            if let Some(seen) = counts.iter_mut().find(|seen| seen.code == first.code) {
                seen.count += 1;
            } else {
                counts.push(Tally {
                    code: first.code,
                    name: first.name,
                    count: 1,
                });
            }
        } else {
            undetected += 1;
        }
        results.push(BatchResult { index, detected });
    }
    counts.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.code.cmp(b.code)));
    structured(&Batch {
        results,
        counts,
        unreliable,
        undetected,
    })
}

#[cfg(test)]
mod tests;
