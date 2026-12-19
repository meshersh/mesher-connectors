// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use mesher_connectors_kit::fake::FakeTransport;
use mesher_sdk::http::Method;
use serde_json::{Value, json};

use super::{answering, call, fails_at_every_step, invalid_of, ok, path_of, query_text, refused};

fn page() -> Value {
    json!({
        "total": 140, "pages": 70, "this_page": 1,
        "reviews": [
            {
                "author": "keyless", "title": "Crashes on launch", "review": "It closes right away.",
                "original_title": null, "original_review": null, "stars": "1.00", "iso": "US",
                "version": "4.2", "date": "2026-12-18T17:05:00", "product": 280402920612_u64,
                "weight": 0, "id": "5561747L7xnbsMRu8UbPvy7A71Dv6A==", "has_response": false,
                "predicted_langs": ["en"]
            },
            { "id": "no-stars", "title": "?", "product": 1 }
        ]
    })
}

fn counts() -> Value {
    json!({ "stars": { "1": 98, "2": 42 }, "versions": { "4.2": 140 }, "countries": { "US": 140 }, "products": { "280402920612": 140 } })
}

#[test]
fn list_reviews_filters_pages_and_counts() {
    let mut transport = answering(&[page(), counts()]);
    let body = json!({
        "products": [280402920612_u64, 41259149022_u64], "countries": ["us"], "stars": [1, 2],
        "versions": ["4.2", "4.1"], "query": " crash ", "author": "keyless", "start": "-7",
        "end": "today", "responded": false, "sort": "lowest", "translateTo": "en", "page": 1,
        "count": 50, "includeCounts": true
    });
    let answer = ok("listReviews", &body, &mut transport);
    assert_eq!(path_of(&transport, 0), "reviews");
    let filters = "q=crash&products=280402920612,41259149022&countries=US&author=keyless\
                   &versions=4.2,4.1&stars=1,2&has_responses=false&start=2026-12-12&end=2026-12-19";
    assert_eq!(
        query_text(&transport, 0),
        format!("{filters}&sort=stars&lang=en&page=1&count=50")
    );
    assert_eq!(path_of(&transport, 1), "reviews/count");
    assert_eq!(query_text(&transport, 1), filters);
    assert_eq!(answer["total"], 140);
    assert_eq!(answer["pages"], 70);
    assert_eq!(answer["page"], 1);
    assert_eq!(answer["count"], 2);
    assert_eq!(
        answer["reviews"][0],
        json!({
            "reviewId": "5561747L7xnbsMRu8UbPvy7A71Dv6A==", "productId": 280402920612_u64,
            "date": "2026-12-18T17:05:00", "stars": 1.0, "title": "Crashes on launch",
            "review": "It closes right away.", "author": "keyless", "version": "4.2",
            "country": "US", "hasResponse": false, "languages": ["en"]
        })
    );
    assert_eq!(
        answer["reviews"][1],
        json!({ "reviewId": "no-stars", "productId": 1, "title": "?" })
    );
    assert_eq!(answer["counts"], counts());
    fails_at_every_step(
        "listReviews",
        &json!({ "includeCounts": true }),
        &[page(), counts()],
    );
}

#[test]
fn list_reviews_sorts_and_defaults() {
    for (sort, param) in [
        ("newest", "-date"),
        ("oldest", "date"),
        ("highest", "-stars"),
        ("lowest", "stars"),
        ("country", "country"),
    ] {
        let mut transport = answering(&[json!({})]);
        let answer = ok(
            "listReviews",
            &json!({ "sort": sort, "start": "-2w" }),
            &mut transport,
        );
        assert_eq!(
            query_text(&transport, 0),
            format!("start=-2w&sort={param}&page=1&count=25")
        );
        assert_eq!(answer, json!({ "count": 0, "reviews": [] }));
    }
    let mut transport = answering(&[json!({})]);
    let body = json!({ "products": [], "countries": [], "versions": [], "stars": [], "responded": true, "includeCounts": false });
    ok("listReviews", &body, &mut transport);
    assert_eq!(
        query_text(&transport, 0),
        "has_responses=true&page=1&count=25"
    );
    assert_eq!(transport.sent.len(), 1);

    refused(
        "listReviews",
        &json!({ "stars": [0] }),
        "stars are 1 to 5, not 0",
    );
    refused("listReviews", &json!({ "stars": [6] }), "not 6");
    refused("listReviews", &json!({ "query": " " }), "query is empty");
    refused("listReviews", &json!({ "author": "" }), "author is empty");
    refused(
        "listReviews",
        &json!({ "translateTo": " " }),
        "translateTo is empty",
    );
    refused(
        "listReviews",
        &json!({ "countries": ["USA"] }),
        "two-letter",
    );
    refused("listReviews", &json!({ "start": "soon" }), "start \"soon\"");
    refused("listReviews", &json!({ "end": "soon" }), "end \"soon\"");
    refused("listReviews", &json!({ "page": 501 }), "page must be");
    refused("listReviews", &json!({ "count": 0 }), "count must be");
}

#[test]
fn reply_to_review_posts_or_withdraws_the_reply() {
    let mut transport = FakeTransport::answering([(202, "")]);
    let body =
        json!({ "reviewId": "5561747L7xnb/sMRu8==", "content": " Thanks! Fixed in 4.2.1 😄 " });
    let answer = ok("replyToReview", &body, &mut transport);
    assert_eq!(transport.sent[0].method, Method::Post);
    assert_eq!(
        path_of(&transport, 0),
        "reviews/5561747L7xnb%2FsMRu8%3D%3D/response"
    );
    assert_eq!(
        transport.body(0),
        json!({ "content": "Thanks! Fixed in 4.2.1 😄" })
    );
    assert_eq!(
        answer,
        json!({
            "reviewId": "5561747L7xnb/sMRu8==", "action": "reply", "status": 202,
            "queued": true, "content": "Thanks! Fixed in 4.2.1 😄"
        })
    );

    let mut transport = FakeTransport::answering([(200, r#"{"content":"x"}"#)]);
    let answer = ok(
        "replyToReview",
        &json!({ "reviewId": "r1", "content": "x", "withdraw": false }),
        &mut transport,
    );
    assert_eq!(answer["queued"], false);

    let mut transport = FakeTransport::answering([(204, "")]);
    let answer = ok(
        "replyToReview",
        &json!({ "reviewId": "r1", "withdraw": true }),
        &mut transport,
    );
    assert_eq!(transport.sent[0].method, Method::Delete);
    assert_eq!(
        answer,
        json!({ "reviewId": "r1", "action": "withdraw", "status": 204 })
    );

    for body in [
        json!({ "reviewId": "r1" }),
        json!({ "reviewId": "r1", "withdraw": false }),
        json!({ "reviewId": "r1", "content": "x", "withdraw": true }),
    ] {
        refused("replyToReview", &body, "give content to reply");
    }
    refused(
        "replyToReview",
        &json!({ "reviewId": " ", "content": "x" }),
        "reviewId is empty",
    );
    refused(
        "replyToReview",
        &json!({ "reviewId": "r1", "content": " " }),
        "content is empty",
    );
    let message = invalid_of(call(
        "replyToReview",
        &json!({ "content": "x" }),
        &mut FakeTransport::default(),
    ));
    assert!(message.contains("reviewId"), "{message}");
    fails_at_every_step(
        "replyToReview",
        &json!({ "reviewId": "r1", "withdraw": true }),
        &[json!({})],
    );
    fails_at_every_step(
        "replyToReview",
        &json!({ "reviewId": "r1", "content": "x" }),
        &[json!({})],
    );
}
