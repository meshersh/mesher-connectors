// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! `findWorkbooks`: the `.xlsx` workbooks you can open in `OneDrive` and
//! `SharePoint`, through Microsoft Search (`POST /search/query`).

use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::{Client, Failure, Transport, bounded, item_summary, list};

/// What `findWorkbooks` takes.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct FindWorkbooks {
    /// Words in the name or content, or KQL (`author:"Ada"`).
    #[serde(default)]
    query: Option<String>,
    /// How many to answer, 1 to 100 (25).
    #[serde(default)]
    limit: Option<u64>,
    /// How many to skip, for the next page.
    #[serde(default)]
    offset: Option<u64>,
}

/// Searches every drive you can read for `.xlsx` files.
///
/// # Errors
///
/// [`Failure::Connector`] for a limit out of range; as [`Client::post`].
pub(crate) fn find_workbooks<T: Transport>(
    client: &mut Client<'_, T>,
    input: &FindWorkbooks,
) -> Result<Map<String, Value>, Failure> {
    let limit = bounded("limit", input.limit, 25, 1, 100)?;
    let offset = input.offset.unwrap_or_default();
    let words = input.query.as_deref().map_or_default(str::trim);
    let query = if words.is_empty() {
        "filetype:xlsx".to_owned()
    } else {
        format!("{words} filetype:xlsx")
    };
    let body = json!({
        "requests": [{
            "entityTypes": ["driveItem"],
            "query": { "queryString": query },
            "from": offset,
            "size": limit,
        }]
    });
    let answer = client.post("search/query", &body)?;
    let found = &answer["value"][0]["hitsContainers"][0];
    let workbooks: Vec<Value> = list(&found["hits"])
        .iter()
        .map(|hit| {
            let mut out = item_summary(&hit["resource"]);
            let summary = summary(hit["summary"].as_str().unwrap_or_default());
            if !summary.is_empty() {
                out.insert("summary".into(), json!(summary));
            }
            Value::Object(out)
        })
        .collect();
    let more = found["moreResultsAvailable"].as_bool().unwrap_or_default();
    let mut out = Map::new();
    out.insert(
        "total".into(),
        json!(found["total"].as_u64().unwrap_or_default()),
    );
    out.insert("more".into(), json!(more));
    if more {
        out.insert("nextOffset".into(), json!(offset.saturating_add(limit)));
    }
    out.insert("workbooks".into(), Value::Array(workbooks));
    Ok(out)
}

/// A hit's summary without Search's highlight marks.
fn summary(given: &str) -> String {
    given
        .replace("<c0>", "")
        .replace("</c0>", "")
        .replace("<ddd/>", "…")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}
