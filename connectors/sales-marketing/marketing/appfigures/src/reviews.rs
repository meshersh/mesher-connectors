// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! The `/reviews` routes: reviews, their counts, and replies to them.

use mesher_connectors_kit::{Failure, Transport, encode, structured};
use mesher_sdk::ToolResponse;
use mesher_sdk::http::Method;
use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::{
    Client, Query, bounded, countries, invalid, joined, list, number, pick, push, report_day,
    required,
};

/// How reviews are sorted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Sort {
    Newest,
    Oldest,
    Highest,
    Lowest,
    Country,
}

impl Sort {
    /// Appfigures' `sort` for it.
    fn as_param(self) -> &'static str {
        match self {
            Self::Newest => "-date",
            Self::Oldest => "date",
            Self::Highest => "-stars",
            Self::Lowest => "stars",
            Self::Country => "country",
        }
    }
}

/// `listReviews`.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct ListReviewsInput {
    products: Option<Vec<u64>>,
    countries: Option<Vec<String>>,
    stars: Option<Vec<u8>>,
    versions: Option<Vec<String>>,
    query: Option<String>,
    author: Option<String>,
    start: Option<String>,
    end: Option<String>,
    responded: Option<bool>,
    sort: Option<Sort>,
    translate_to: Option<String>,
    page: Option<u32>,
    count: Option<u32>,
    include_counts: Option<bool>,
}

/// The fields agents read about a review.
const REVIEW_FIELDS: [(&str, &str); 12] = [
    ("id", "reviewId"),
    ("product", "productId"),
    ("date", "date"),
    ("stars", "stars"),
    ("title", "title"),
    ("review", "review"),
    ("original_title", "originalTitle"),
    ("original_review", "originalReview"),
    ("author", "author"),
    ("version", "version"),
    ("iso", "country"),
    ("has_response", "hasResponse"),
];

/// Reviews of the account's apps (or of any app, with the Public Data
/// add-on), newest first, filtered by app, country, stars, version, text,
/// author, dates and whether they were answered; with `includeCounts` the
/// matching reviews counted by stars, version, country and app.
pub(crate) fn list_reviews(
    client: &mut Client<'_, impl Transport>,
    input: &ListReviewsInput,
    today: i64,
) -> Result<ToolResponse, Failure> {
    let filters = filters(input, today)?;
    let page = bounded("page", input.page, 1, 1, 500)?;
    let count = bounded("count", input.count, 25, 1, 500)?;
    let mut query = filters.clone();
    if let Some(sort) = input.sort {
        push(&mut query, "sort", sort.as_param());
    }
    if let Some(language) = &input.translate_to {
        push(&mut query, "lang", required("translateTo", language)?);
    }
    push(&mut query, "page", page.to_string());
    push(&mut query, "count", count.to_string());
    let found = client.get("reviews", &query)?;
    let reviews = list(&found["reviews"])
        .iter()
        .map(|review| {
            let mut out = pick(review, &REVIEW_FIELDS);
            if let Some(stars) = out.get("stars") {
                let stars = number(stars);
                out.insert("stars".to_owned(), stars);
            }
            out.extend(pick(review, &[("predicted_langs", "languages")]));
            Value::Object(out)
        })
        .collect::<Vec<_>>();
    let mut out = Map::new();
    out.extend(pick(
        &found,
        &[
            ("total", "total"),
            ("pages", "pages"),
            ("this_page", "page"),
        ],
    ));
    out.insert("count".to_owned(), reviews.len().into());
    out.insert("reviews".to_owned(), reviews.into());
    if input.include_counts == Some(true) {
        let counts = client.get("reviews/count", &filters)?;
        out.insert(
            "counts".to_owned(),
            Value::Object(pick(
                &counts,
                &[
                    ("stars", "stars"),
                    ("versions", "versions"),
                    ("countries", "countries"),
                    ("products", "products"),
                ],
            )),
        );
    }
    structured(&Value::Object(out))
}

/// The filters of a review request, as `/reviews` and `/reviews/count`
/// both take them.
///
/// # Errors
///
/// [`Failure::Connector`] for stars outside 1 to 5, a bad country or
/// date, or blank text.
fn filters(input: &ListReviewsInput, today: i64) -> Result<Query, Failure> {
    let mut query = Query::new();
    if let Some(text) = &input.query {
        push(&mut query, "q", required("query", text)?);
    }
    if let Some(products) = input.products.as_deref().filter(|ids| !ids.is_empty()) {
        push(&mut query, "products", joined(products, ","));
    }
    if let Some(codes) = input.countries.as_deref().filter(|codes| !codes.is_empty()) {
        push(&mut query, "countries", countries(codes, ",")?);
    }
    if let Some(author) = &input.author {
        push(&mut query, "author", required("author", author)?);
    }
    if let Some(versions) = input
        .versions
        .as_deref()
        .filter(|versions| !versions.is_empty())
    {
        push(&mut query, "versions", versions.join(","));
    }
    if let Some(stars) = input.stars.as_deref().filter(|stars| !stars.is_empty()) {
        if let Some(bad) = stars.iter().find(|star| !(1..=5).contains(*star)) {
            return Err(invalid(format!("stars are 1 to 5, not {bad}")));
        }
        let stars = stars.iter().map(u8::to_string).collect::<Vec<_>>();
        push(&mut query, "stars", stars.join(","));
    }
    if let Some(responded) = input.responded {
        push(&mut query, "has_responses", responded.to_string());
    }
    if let Some(start) = &input.start {
        push(&mut query, "start", report_day("start", start, today)?);
    }
    if let Some(end) = &input.end {
        push(&mut query, "end", report_day("end", end, today)?);
    }
    Ok(query)
}

/// `replyToReview`.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct ReplyToReviewInput {
    review_id: String,
    content: Option<String>,
    withdraw: Option<bool>,
}

/// Posts a developer reply to a review on the store (replacing one posted
/// before), or withdraws the reply. Appfigures queues replies and posts
/// them shortly after.
pub(crate) fn reply_to_review(
    client: &mut Client<'_, impl Transport>,
    input: &ReplyToReviewInput,
) -> Result<ToolResponse, Failure> {
    let review = required("reviewId", &input.review_id)?;
    let path = format!("reviews/{}/response", encode(&review));
    match (&input.content, input.withdraw == Some(true)) {
        (Some(content), false) => {
            let content = required("content", content)?;
            let body = json!({ "content": content });
            let (status, _) = client.call(Method::Post, &path, &Query::new(), Some(&body))?;
            structured(&json!({
                "reviewId": review,
                "action": "reply",
                "status": status,
                "queued": status == 202,
                "content": content,
            }))
        }
        (None, true) => {
            let (status, _) = client.call(Method::Delete, &path, &Query::new(), None)?;
            structured(&json!({ "reviewId": review, "action": "withdraw", "status": status }))
        }
        _ => Err(invalid(
            "give content to reply, or withdraw: true to take the reply back",
        )),
    }
}
