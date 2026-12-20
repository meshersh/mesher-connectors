// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use super::*;

/// The address the first request of a `listCatalog` call goes to, with
/// `pairs` as the inputs.
fn first_url(pairs: &[(&str, &str)]) -> Result<String, ConnectorError> {
    let mut transport = FakeTransport::answering([(401, "HTTP Basic: Access denied.")]);
    let settings = FakeSettings::new(pairs.iter().copied());
    call_with("listCatalog", &json!({}), &mut transport, &settings)?;
    Ok(transport.sent[0].url.clone())
}

#[test]
fn the_site_address_follows_subdomain_region_and_base_url() {
    let cases = [
        (
            vec![("subdomain", "acme")],
            "https://acme.chargify.com/site.json",
        ),
        (
            vec![("subdomain", "https://Acme.chargify.com/dashboard")],
            "https://acme.chargify.com/site.json",
        ),
        (
            vec![("subdomain", "acme"), ("region", "EU")],
            "https://acme.ebilling.maxio.com/site.json",
        ),
        (
            vec![("subdomain", "acme.ebilling.maxio.com")],
            "https://acme.ebilling.maxio.com/site.json",
        ),
        (
            vec![("subdomain", "acme"), ("region", "us")],
            "https://acme.chargify.com/site.json",
        ),
        (
            vec![
                ("subdomain", "acme"),
                ("region", "eu"),
                ("base_url", "https://billing.example.com/"),
            ],
            "https://billing.example.com/site.json",
        ),
        (
            vec![
                ("subdomain", "acme"),
                ("base_url", "https://{subdomain}.chargify.example"),
            ],
            "https://acme.chargify.example/site.json",
        ),
    ];
    for (pairs, url) in cases {
        assert_eq!(first_url(&pairs).unwrap(), url, "{pairs:?}");
    }
    let refusals = [
        (vec![], "the subdomain input is not set"),
        (
            vec![("subdomain", "-acme")],
            "is not a Maxio site subdomain",
        ),
        (
            vec![("subdomain", "ac me")],
            "is not a Maxio site subdomain",
        ),
        (
            vec![("subdomain", "acme"), ("region", "au")],
            "the region input must be us or eu, not \"au\"",
        ),
    ];
    for (pairs, part) in refusals {
        let message = invalid_of(first_url(&pairs).map(|_| ToolResponse::error(String::new())));
        assert!(message.contains(part), "{pairs:?}: {message}");
    }
}

/// The tool error `findSubscriptions` answers when Maxio answers `status`
/// with `body` (and `headers`).
fn refusal_text(status: u16, body: &str) -> String {
    let mut transport = FakeTransport::answering([(status, body)]);
    error_of(call("findSubscriptions", &json!({}), &mut transport))
}

#[test]
fn refusals_quote_maxio_with_a_hint() {
    let cases = [
        (
            401,
            "HTTP Basic: Access denied.\n",
            "Maxio answered 401: HTTP Basic: Access denied. The API key was refused, or the \
             subdomain has no site (Maxio answers both alike): check the subdomain (and the \
             region, us or eu, in the connector's settings), make a key under Config > \
             Integrations > API Keys (https://developers.maxio.com/http/getting-started/authentication), \
             then run mesher maxio tools auth logout and auth login again",
        ),
        (
            404,
            "",
            "Maxio answered 404: not found. Check the id or reference",
        ),
        (
            404,
            r#"{"errors": ["Not Found."]}"#,
            "Maxio answered 404: Not Found",
        ),
        (
            422,
            r#"{"errors": {"email": ["is taken", "is invalid"], "reference": "has been taken.", "count": 3}}"#,
            "Maxio answered 422: email: is taken, is invalid; reference: has been taken; count: 3",
        ),
        (
            422,
            r#"{"errors": ["Product must be set.", " "]}"#,
            "Maxio answered 422: Product must be set",
        ),
        (
            403,
            r#"{"error": "Forbidden"}"#,
            "Maxio answered 403: Forbidden",
        ),
        (
            500,
            r#"{"errors": []}"#,
            "Maxio answered 500: {\"errors\": []}",
        ),
        (
            429,
            "Your request was denied due to a usage violation.",
            "Maxio answered 429: Your request was denied due to a usage violation. Maxio runs \
             at most 4 calls at a time per site and queued too many: wait a few minutes, then \
             retry with fewer calls at once",
        ),
    ];
    for (status, body, text) in cases {
        assert_eq!(refusal_text(status, body), text, "{status} {body}");
    }
}

#[test]
fn a_reference_that_matches_nothing_is_said_or_answered_empty() {
    let mut transport = FakeTransport::answering([(404, "")]);
    let got = ok(
        "findSubscriptions",
        &json!({ "reference": "nope" }),
        &mut transport,
    );
    assert_eq!(got, json!({ "subscriptions": [], "nextPage": null }));
    let mut transport = FakeTransport::answering([(404, r#"{"errors": ["Not Found"]}"#)]);
    let got = ok(
        "findCustomers",
        &json!({ "reference": "nope" }),
        &mut transport,
    );
    assert_eq!(got, json!({ "customers": [], "nextPage": null }));
    let mut transport = FakeTransport::answering([(404, "")]);
    let text = error_of(call(
        "getSubscription",
        &json!({ "reference": "nope" }),
        &mut transport,
    ));
    assert_eq!(
        text,
        "no subscription has the reference \"nope\": check it, or find the subscription by search"
    );
    let mut transport = FakeTransport::answering([(404, "")]);
    let text = error_of(call(
        "getCustomer",
        &json!({ "reference": "nope" }),
        &mut transport,
    ));
    assert!(text.starts_with("no customer has the reference"), "{text}");
}

#[test]
fn refused_parts_of_a_read_are_answered_under_errors() {
    let refusal = r#"{"errors": ["Renewal preview is not available."]}"#;
    let mut answers: Vec<Result<Response, HttpError>> = example_answers("getSubscription", 0)
        .into_iter()
        .take(1)
        .map(Ok)
        .collect();
    answers.push(Ok(response(403, r#"{"error": "Forbidden"}"#)));
    answers.push(Ok(response(422, refusal)));
    let mut transport = FakeTransport::new(answers);
    let got = ok(
        "getSubscription",
        &json!({ "id": 61803398 }),
        &mut transport,
    );
    assert_eq!(got["components"], json!([]));
    assert_eq!(got["nextRenewal"], Value::Null);
    assert_eq!(
        got["errors"],
        json!({
            "components": "Maxio answered 403: Forbidden",
            "nextRenewal": "Maxio answered 422: Renewal preview is not available"
        })
    );
    let mut answers: Vec<Result<Response, HttpError>> = example_answers("getSubscription", 0)
        .into_iter()
        .take(2)
        .map(Ok)
        .collect();
    answers.truncate(2);
    let mut transport = FakeTransport::new(answers);
    let got = ok(
        "getSubscription",
        &json!({ "id": 61803398, "renewal": false }),
        &mut transport,
    );
    assert_eq!(got["nextRenewal"], Value::Null);
    assert_eq!(transport.sent.len(), 2);
    let mut answers: Vec<Result<Response, HttpError>> = example_answers("getCustomer", 0)
        .into_iter()
        .take(1)
        .map(Ok)
        .collect();
    answers.push(Ok(response(403, r#"{"error": "Forbidden"}"#)));
    answers.push(Ok(response(
        403,
        r#"{"error": "No access to payment profiles"}"#,
    )));
    let mut transport = FakeTransport::new(answers);
    let got = ok("getCustomer", &json!({ "id": 41022871 }), &mut transport);
    assert_eq!(
        got["errors"],
        json!({
            "subscriptions": "Maxio answered 403: Forbidden",
            "paymentProfiles": "Maxio answered 403: No access to payment profiles"
        })
    );
}

#[test]
fn a_refused_read_back_still_answers_what_was_done() {
    let mut answers: Vec<Result<Response, HttpError>> = example_answers("changeSubscription", 2)
        .into_iter()
        .take(1)
        .map(Ok)
        .collect();
    answers.push(Ok(response(500, "Internal Server Error")));
    let mut transport = FakeTransport::new(answers);
    let got = ok(
        "changeSubscription",
        &json!({ "id": 61803398, "paymentProfileId": 10293999 }),
        &mut transport,
    );
    assert_eq!(
        got,
        json!({
            "subscription": { "id": 61803398 },
            "readError": "Maxio answered 500: Internal Server Error",
            "done": ["the default payment profile"],
            "allocations": null
        })
    );
}

#[test]
fn a_refusal_after_a_write_names_what_not_to_repeat() {
    let mut answers: Vec<Result<Response, HttpError>> = example_answers("changeSubscription", 0)
        .into_iter()
        .take(1)
        .map(Ok)
        .collect();
    answers.push(Ok(response(
        422,
        r#"{"errors": ["Quantity is too high."]}"#,
    )));
    let mut transport = FakeTransport::new(answers);
    let text = error_of(call(
        "changeSubscription",
        &examples("changeSubscription")[0].input,
        &mut transport,
    ));
    assert_eq!(
        text,
        "Maxio answered 422: Quantity is too high. Already done, do not repeat it: the product \
         change now"
    );
    let mut transport = FakeTransport::answering([
        (
            200,
            r#"{"message": "This subscription will no longer be canceled"}"#,
        ),
        (503, ""),
    ]);
    let text = error_of(call(
        "setSubscriptionState",
        &json!({ "id": 5, "action": "stopCancellation" }),
        &mut transport,
    ));
    assert_eq!(
        text,
        "Maxio answered 503. Already done, do not repeat it: stopCancellation"
    );
}

#[test]
fn a_full_page_names_the_next_one() {
    let page: Vec<Value> = (0..3).map(|n| json!({ "customer": { "id": n } })).collect();
    let body = Value::from(page).to_string();
    let mut transport = FakeTransport::answering([(200, body.as_str())]);
    let got = ok(
        "findCustomers",
        &json!({ "limit": 3, "page": 4 }),
        &mut transport,
    );
    assert_eq!(got["nextPage"], 5);
    assert_eq!(
        line_of(&transport, 0),
        "GET /customers.json?page=4&per_page=3"
    );
}

#[test]
fn a_catalog_past_five_pages_says_it_was_cut() {
    let products: Vec<Value> = (0..200)
        .map(|n| json!({ "product": { "id": n, "name": format!("P{n}") } }))
        .collect();
    let products = Value::from(products).to_string();
    let prices: Vec<Value> = (0..200)
        .map(|n| json!({ "id": 1000 + n, "product_id": n }))
        .collect();
    let prices = json!({ "price_points": prices }).to_string();
    let site = json!({ "site": { "id": 1 } }).to_string();
    let mut answers = vec![(200, site.as_str())];
    answers.extend(std::iter::repeat_n((200, products.as_str()), 5));
    answers.extend(std::iter::repeat_n((200, prices.as_str()), 5));
    let mut transport = FakeTransport::answering(answers);
    let got = ok(
        "listCatalog",
        &json!({ "include": ["products"] }),
        &mut transport,
    );
    assert_eq!(got["truncated"], true);
    assert_eq!(got["products"].as_array().unwrap().len(), 1000);
    assert_eq!(
        got["products"][7]["pricePoints"].as_array().unwrap().len(),
        5
    );
    assert_eq!(transport.sent.len(), 11);
    assert_eq!(
        line_of(&transport, 5),
        "GET /products.json?per_page=200&page=5"
    );
}
