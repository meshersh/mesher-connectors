// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! Help Center articles, found by words, locale, category, section or
//! labels.

use mesher_connectors_kit::structured;
use mesher_sdk::ToolResponse;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::{Api, Failure, Query, invalid, list, next_page, paging};

/// How many search results the Help Center shows at most, over all pages.
const SEARCH_WINDOW: u64 = 1000;

/// searchArticles' input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct Search {
    query: Option<String>,
    locale: Option<String>,
    category_id: Option<u64>,
    section_id: Option<u64>,
    labels: Option<Vec<String>>,
    #[serde(default)]
    with_body: bool,
    limit: Option<u64>,
    page: Option<u64>,
}

/// Searches the help center's articles.
///
/// # Errors
///
/// [`Failure`] when the input is refused or the request fails.
pub(crate) fn search(api: &mut Api<'_>, input: &Search) -> Result<ToolResponse, Failure> {
    let (limit, page) = paging(input.limit, input.page, 25, 100)?;
    if input.query.is_none()
        && input.category_id.is_none()
        && input.section_id.is_none()
        && input.labels.is_none()
    {
        return Err(invalid(
            "give a query, categoryId, sectionId or labels: the help center searches by at \
             least one",
        ));
    }
    if (page - 1).saturating_mul(limit) >= SEARCH_WINDOW {
        return Err(invalid(
            "the help center shows the first 1,000 articles only: narrow the search",
        ));
    }
    let labels = input.labels.as_ref().map(|labels| labels.join(","));
    let path = Query::default()
        .text("query", input.query.as_deref())
        .text("locale", input.locale.as_deref())
        .raw("category", input.category_id.map(|id| id.to_string()))
        .raw("section", input.section_id.map(|id| id.to_string()))
        .text("label_names", labels.as_deref())
        .raw("per_page", Some(limit.to_string()))
        .raw("page", Some(page.to_string()))
        .on("/help_center/articles/search");
    let answer = api.get(&path)?;
    let articles: Vec<Value> = list(answer.get("results"))
        .iter()
        .map(|found| {
            let mut article = json!({
                "id": found["id"],
                "title": found["title"],
                "snippet": found["snippet"],
                "url": found["html_url"],
                "sectionId": found["section_id"],
                "locale": found["locale"],
                "labels": found["label_names"],
                "promoted": found["promoted"],
                "draft": found["draft"],
                "voteSum": found["vote_sum"],
                "updatedAt": found["updated_at"],
            });
            if input.with_body {
                article["body"] = found["body"].clone();
            }
            article
        })
        .collect();
    structured(&json!({
        "count": answer["count"],
        "articles": articles,
        "nextPage": next_page(&answer, page),
    }))
}
