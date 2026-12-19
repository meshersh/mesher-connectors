// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! `listPages`: the Pages a person manages, with their audience and the
//! tasks the person may do on each.

use mesher_connectors_kit::{Failure, Transport, structured};
use mesher_sdk::ToolResponse;
use serde::{Deserialize, Serialize};

use crate::{Api, Token, collect, limit};

/// The Pages `listPages` returns unless a call says, and at most.
const DEFAULT_LIMIT: usize = 100;
const MAX_LIMIT: usize = 500;

/// The Page fields `listPages` reads. The Page token is not among them:
/// each tool fetches the one it needs.
const PAGE_FIELDS: &str = "id,name,category,username,link,followers_count,fan_count,tasks";

/// `listPages`' input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct ListPages {
    limit: Option<usize>,
    after: Option<String>,
}

#[derive(Debug, Deserialize)]
struct RawPage {
    id: String,
    #[serde(default)]
    name: String,
    category: Option<String>,
    username: Option<String>,
    link: Option<String>,
    followers_count: Option<u64>,
    fan_count: Option<u64>,
    #[serde(default)]
    tasks: Vec<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct Page {
    id: String,
    name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    category: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    username: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    link: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    followers: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    fans: Option<u64>,
    tasks: Vec<String>,
}

#[derive(Debug, Serialize)]
struct PageList {
    count: usize,
    pages: Vec<Page>,
    #[serde(skip_serializing_if = "Option::is_none")]
    next: Option<String>,
}

/// The Pages the credential can manage (`/me/accounts`).
pub fn list_pages(
    api: &Api,
    transport: &mut impl Transport,
    input: &ListPages,
) -> Result<ToolResponse, Failure> {
    let limit = limit(input.limit, DEFAULT_LIMIT, MAX_LIMIT, "limit")?;
    let (raw, next) =
        collect::<RawPage>(transport, limit, input.after.as_deref(), |size, after| {
            let query = vec![
                ("fields", Some(PAGE_FIELDS.to_owned())),
                ("limit", Some(size.to_string())),
                ("after", after),
            ];
            api.get("me/accounts", query, &Token::OWN)
        })?;
    let pages: Vec<Page> = raw
        .into_iter()
        .map(|page| Page {
            id: page.id,
            name: page.name,
            category: page.category,
            username: page.username,
            link: page.link,
            followers: page.followers_count,
            fans: page.fan_count,
            tasks: page.tasks,
        })
        .collect();
    structured(&PageList {
        count: pages.len(),
        pages,
        next,
    })
}
