// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use mesher_connectors_kit::fake::{FakeTransport, response};
use mesher_sdk::http::{HttpError, Method};
use serde_json::{Value, json};

use super::{
    answering, call, error_of, fails_at_every_step, invalid_of, ok, path_of, query_text, refused,
    upstream_of,
};

fn root() -> Value {
    json!({
        "status": "200", "message": "OK", "version": "2.0",
        "user": { "id": 1980123, "name": "Marshal E.", "email": "marshal@example.com" },
        "usage": { "daily_used": 125, "daily_limit": 1000 }
    })
}

fn user() -> Value {
    json!({
        "active": true, "currency": "USD", "region": "US", "is_owner": true,
        "timezone": "Eastern Standard Time", "role": "admin", "date_format": "MM/dd/yy",
        "account": { "id": 42, "company": "Consolidated Fob", "plan": "premium", "auto_import": "N/A" },
        "products": [1, 2]
    })
}

fn linked() -> Value {
    json!({
        "50956": {
            "id": 50956, "account_id": 100101, "nickname": "Main", "username": "dev@example.com",
            "auto_import": true, "store_id": 1, "store": "apple", "metadata": { "vendor_id": 1 }
        }
    })
}

#[test]
fn get_account_reads_the_user_settings_and_store_accounts() {
    let mut transport = answering(&[root(), user(), linked()]);
    let answer = ok("getAccount", &json!({}), &mut transport);
    assert_eq!(path_of(&transport, 0), "");
    assert_eq!(path_of(&transport, 1), "users/1980123");
    assert_eq!(path_of(&transport, 2), "external_accounts");
    assert_eq!(
        answer,
        json!({
            "user": { "userId": 1980123, "name": "Marshal E.", "email": "marshal@example.com" },
            "usage": { "usedToday": 125, "dailyLimit": 1000 },
            "settings": {
                "role": "admin", "isOwner": true, "currency": "USD",
                "timezone": "Eastern Standard Time", "region": "US", "dateFormat": "MM/dd/yy"
            },
            "account": { "accountId": 42, "company": "Consolidated Fob", "plan": "premium" },
            "storeAccounts": [{
                "storeAccountId": 50956, "nickname": "Main", "username": "dev@example.com",
                "store": "apple", "autoImport": true
            }]
        })
    );
}

#[test]
fn get_account_answers_the_parts_appfigures_does_not_refuse() {
    let scope =
        r#"{"status":403,"message":"Forbidden","additional":"account:read scope required"}"#;
    let mut transport = FakeTransport::new([
        Ok(response(200, &root().to_string())),
        Ok(response(403, scope)),
        Ok(response(403, scope)),
    ]);
    let answer = ok("getAccount", &json!({}), &mut transport);
    let refusal = "Appfigures answered 403: Forbidden: account:read scope required";
    assert_eq!(
        answer["errors"],
        json!({ "settings": refusal, "storeAccounts": refusal })
    );
    assert!(answer.get("settings").is_none());

    let mut transport = answering(&[json!({ "user": {} })]);
    let message = upstream_of(call("getAccount", &json!({}), &mut transport));
    assert!(message.contains("without a user id"), "{message}");

    let mut transport = FakeTransport::new([
        Ok(response(200, &root().to_string())),
        Ok(response(200, "<html>")),
    ]);
    let message = upstream_of(call("getAccount", &json!({}), &mut transport));
    assert!(message.contains("not JSON"), "{message}");

    for step in 0..3 {
        let mut answers = [root(), user()][..step]
            .iter()
            .map(|body| Ok(response(200, &body.to_string())))
            .collect::<Vec<_>>();
        answers.push(Err(HttpError::Transport("reset".into())));
        let mut transport = FakeTransport::new(answers);
        assert!(
            call("getAccount", &json!({}), &mut transport).is_err(),
            "{step}"
        );
    }
    fails_at_every_step("getAccount", &json!({}), &[root()]);
}

fn mine() -> Value {
    json!({
        "42": {
            "id": 42, "name": "Fob Finder Pro", "developer": "Consolidated Fob", "store": "apple",
            "vendor_identifier": "300101010", "type": "unknown", "version": "1.2", "sku": null,
            "source": { "external_account_id": 32, "active": true, "hidden": false, "type": "own" },
            "children": [43], "features": [], "parent_id": null,
            "price": { "currency": "USD", "price": "1.00" }
        },
        "43": {
            "id": 43, "name": "Pro upgrade", "developer": "Consolidated Fob", "store": "apple",
            "vendor_identifier": "fob.pro", "type": "inapp", "parent_id": 42,
            "source": { "active": true, "hidden": false, "type": "own" }
        },
        "44": {
            "id": 44, "name": "Gold coins", "store": "google_play", "type": "subscription"
        },
        "45": { "id": 45, "name": "Key Tracker", "developer": "Shared Co", "store": "google_play",
                "vendor_identifier": "com.shared.keys", "type": "app" }
    })
}

#[test]
fn list_products_lists_apps_and_filters_them() {
    let mut transport = answering(&[mine()]);
    let answer = ok("listProducts", &json!({}), &mut transport);
    assert_eq!(answer["count"], 2);
    assert_eq!(
        answer["products"][0],
        json!({
            "productId": 42, "name": "Fob Finder Pro", "developer": "Consolidated Fob",
            "store": "apple", "type": "unknown", "storeId": "300101010", "version": "1.2",
            "price": { "currency": "USD", "price": "1.00" }, "features": [], "inAppCount": 1,
            "active": true, "hidden": false, "ownership": "own", "storeAccountId": 32
        })
    );
    assert_eq!(answer["products"][1]["productId"], 45);

    let mut transport = answering(&[mine()]);
    let body = json!({ "store": "apple", "includeInactive": true, "includeInapps": true, "query": " PRO " });
    let answer = ok("listProducts", &body, &mut transport);
    assert_eq!(
        query_text(&transport, 0),
        "store=apple&include_inactive=true"
    );
    let names = answer["products"]
        .as_array()
        .unwrap()
        .iter()
        .map(|product| product["productId"].as_u64().unwrap())
        .collect::<Vec<_>>();
    assert_eq!(names, [42, 43]);

    let mut transport = answering(&[mine()]);
    let body = json!({ "includeInactive": false, "query": " ", "includeInapps": false });
    let answer = ok("listProducts", &body, &mut transport);
    assert_eq!(query_text(&transport, 0), "");
    assert_eq!(answer["count"], 2);

    let mut transport = answering(&[json!({ "results": [mine()["45"]] })]);
    let answer = ok(
        "listProducts",
        &json!({ "query": "com.shared" }),
        &mut transport,
    );
    assert_eq!(answer["count"], 1);

    refused(
        "listProducts",
        &json!({ "store": "Apple Store" }),
        "store \"Apple Store\"",
    );
    refused("listProducts", &json!({ "store": "" }), "is not a store");
}

fn competitor() -> Value {
    json!({
        "id": 335060889012_u64, "name": "Key Tracker", "developer": "Tracker Labs",
        "store": "apple", "vendor_identifier": "335060889", "type": "app", "source": null,
        "price": { "currency": "USD", "price": "2.99" },
        "meta": {
            "fr": [{ "key": "description", "value": "Ne perdez plus vos clés" }],
            "en": [
                { "key": "description", "value": "Never lose your keys" },
                { "key": "rating", "value": "4.6" },
                { "value": "no key" }
            ]
        },
        "categories": [{
            "store": "apple", "store_id": 1, "device": "handheld", "device_id": 1,
            "name": "Productivity", "id": 6007, "parent_id": null, "parent": null, "main": true
        }]
    })
}

#[test]
fn find_products_looks_up_one_app_with_its_listing_and_sdks() {
    let sdks = json!([{ "id": "firebase", "found_on": "2021-03-04T07:35:45", "last_updated": "2026-10-01T01:01:54", "active": true }]);
    let mut transport = answering(&[competitor(), sdks.clone()]);
    let body =
        json!({ "store": "apple", "storeId": " 335060889 ", "details": true, "includeSdks": true });
    let answer = ok("findProducts", &body, &mut transport);
    assert_eq!(path_of(&transport, 0), "products/apple/335060889");
    assert_eq!(query_text(&transport, 0), "meta=true");
    assert_eq!(path_of(&transport, 1), "products/335060889012/sdks");
    let found = &answer["products"][0];
    assert_eq!(answer["count"], 1);
    assert_eq!(
        found["details"],
        json!({ "description": "Never lose your keys", "rating": "4.6" })
    );
    assert_eq!(found["languages"], json!(["fr", "en"]));
    assert_eq!(
        found["categories"],
        json!([{ "categoryId": 6007, "name": "Productivity", "store": "apple", "device": "handheld", "main": true }])
    );
    assert_eq!(
        found["sdks"],
        json!([{ "sdkId": "firebase", "active": true, "foundOn": "2021-03-04T07:35:45", "lastUpdated": "2026-10-01T01:01:54" }])
    );

    let mut only_fr = competitor();
    only_fr["meta"] = json!({ "fr": [{ "key": "description", "value": "clés" }] });
    let mut transport = answering(&[only_fr]);
    let answer = ok(
        "findProducts",
        &json!({ "productId": 335060889012_u64 }),
        &mut transport,
    );
    assert_eq!(path_of(&transport, 0), "products/335060889012");
    assert_eq!(query_text(&transport, 0), "");
    assert_eq!(
        answer["products"][0]["details"],
        json!({ "description": "clés" })
    );

    let mut odd = competitor();
    odd["meta"] = json!({ "en": "none" });
    let mut transport = answering(&[odd]);
    let answer = ok("findProducts", &json!({ "productId": 1 }), &mut transport);
    assert_eq!(answer["products"][0]["details"], json!({}));

    let mut transport = answering(&[json!({ "name": "no id" })]);
    let body = json!({ "productId": 1, "includeSdks": true });
    let message = upstream_of(call("findProducts", &body, &mut transport));
    assert!(message.contains("without an id"), "{message}");
    fails_at_every_step("findProducts", &body, &[competitor(), sdks]);
}

#[test]
fn find_products_searches_and_waits_for_a_store_lookup() {
    let mut transport = answering(&[json!([competitor(), competitor()])]);
    let body = json!({ "query": "key tracker", "storefronts": ["apple", "google_play"], "page": 2, "count": 10 });
    let answer = ok("findProducts", &body, &mut transport);
    assert_eq!(path_of(&transport, 0), "products/search/key%20tracker");
    assert_eq!(
        query_text(&transport, 0),
        "storefronts=apple;google_play&page=2&count=10"
    );
    assert_eq!(answer["count"], 2);
    assert!(answer["products"][0].get("details").is_some());

    let mut transport = answering(&[json!([])]);
    ok(
        "findProducts",
        &json!({ "query": "@developer=Tracker Labs" }),
        &mut transport,
    );
    assert_eq!(query_text(&transport, 0), "page=1&count=25");

    let mut transport = FakeTransport::answering([(
        202,
        r#"{"status":"https://api.appfigures.com/v2/products/lookup/1"}"#,
    )]);
    let answer = ok(
        "findProducts",
        &json!({ "store": "google_play", "storeId": "com.new.app" }),
        &mut transport,
    );
    assert_eq!(answer["pending"], true);
    assert_eq!(answer["count"], 0);

    for body in [
        json!({}),
        json!({ "productId": 1, "query": "x" }),
        json!({ "productId": 1, "store": "apple" }),
        json!({ "productId": 1, "page": 2 }),
        json!({ "storeId": "1", "count": 2 }),
        json!({ "query": "x", "store": "apple" }),
        json!({ "query": "x", "includeSdks": true }),
    ] {
        refused("findProducts", &body, "name one of productId");
    }
    refused(
        "findProducts",
        &json!({ "storeId": "1" }),
        "storeId needs store",
    );
    refused(
        "findProducts",
        &json!({ "storeId": " ", "store": "apple" }),
        "storeId is empty",
    );
    refused(
        "findProducts",
        &json!({ "storeId": "1", "store": "App" }),
        "is not a store",
    );
    refused("findProducts", &json!({ "query": " " }), "query is empty");
    refused(
        "findProducts",
        &json!({ "query": "x", "page": 0 }),
        "page must be",
    );
    refused(
        "findProducts",
        &json!({ "query": "x", "count": 101 }),
        "count must be",
    );
}

#[test]
fn update_product_writes_both_settings_reading_the_one_left_out() {
    let updated = json!({ "id": 42, "name": "Fob Finder Pro", "source": { "active": false, "hidden": true, "type": "own" } });
    let mut transport = answering(std::slice::from_ref(&updated));
    let answer = ok(
        "updateProduct",
        &json!({ "productId": 42, "active": false, "hidden": true }),
        &mut transport,
    );
    assert_eq!(transport.sent[0].method, Method::Put);
    assert_eq!(path_of(&transport, 0), "products/42");
    assert_eq!(
        transport.body(0),
        json!({ "id": 42, "source": { "active": false, "hidden": true } })
    );
    assert_eq!(
        transport.header(0, "content-type"),
        Some("application/json")
    );
    assert_eq!(answer["active"], false);
    assert_eq!(answer["hidden"], true);
    assert_eq!(answer["name"], "Fob Finder Pro");

    let current = json!({ "id": 42, "source": { "active": true, "hidden": false } });
    let mut transport = answering(&[current.clone(), json!(null)]);
    let answer = ok(
        "updateProduct",
        &json!({ "productId": 42, "hidden": true }),
        &mut transport,
    );
    assert_eq!(transport.sent[0].method, Method::Get);
    assert_eq!(
        transport.body(1)["source"],
        json!({ "active": true, "hidden": true })
    );
    assert_eq!(
        answer,
        json!({ "productId": 42, "active": true, "hidden": true })
    );

    let mut transport = answering(&[current.clone(), json!({})]);
    ok(
        "updateProduct",
        &json!({ "productId": 42, "active": false }),
        &mut transport,
    );
    assert_eq!(
        transport.body(1)["source"],
        json!({ "active": false, "hidden": false })
    );

    let mut transport = answering(&[json!({ "id": 9, "source": null })]);
    let message = error_of(call(
        "updateProduct",
        &json!({ "productId": 9, "hidden": true }),
        &mut transport,
    ));
    assert!(
        message.contains("product 9 is not one of your account's"),
        "{message}"
    );

    refused(
        "updateProduct",
        &json!({ "productId": 42 }),
        "give active, hidden or both",
    );
    fails_at_every_step(
        "updateProduct",
        &json!({ "productId": 42, "active": true }),
        &[current, updated],
    );
}

fn events() -> Value {
    json!({
        "123456": { "id": 123456, "caption": "v1 Approved", "date": "2026-11-15T14:08:41", "origin": "User", "details": null, "products": ["300400"] },
        "123457": { "id": 123457, "caption": "v2 Approved", "date": "2026-12-15T14:07:28", "origin": "User", "details": "Notes", "products": ["300400"] },
        "123458": { "id": 123458, "caption": "Undated", "origin": "User", "products": ["all"] }
    })
}

#[test]
fn manage_events_lists_them_newest_first_between_days() {
    let mut transport = answering(&[events()]);
    let answer = ok("manageEvents", &json!({ "action": "list" }), &mut transport);
    assert_eq!(path_of(&transport, 0), "events/");
    let ids = answer["events"]
        .as_array()
        .unwrap()
        .iter()
        .map(|event| event["eventId"].as_u64().unwrap())
        .collect::<Vec<_>>();
    assert_eq!(ids, [123457, 123456, 123458]);
    assert_eq!(answer["count"], 3);
    assert_eq!(
        answer["events"][0],
        json!({ "eventId": 123457, "caption": "v2 Approved", "date": "2026-12-15T14:07:28", "details": "Notes", "products": ["300400"], "origin": "User" })
    );

    let mut transport = answering(&[events()]);
    let answer = ok(
        "manageEvents",
        &json!({ "action": "list", "start": "2026-12-01", "end": "today" }),
        &mut transport,
    );
    assert_eq!(answer["count"], 1);
    let mut transport = answering(&[events()]);
    let answer = ok(
        "manageEvents",
        &json!({ "action": "list", "end": "2026-11-30" }),
        &mut transport,
    );
    assert_eq!(answer["count"], 2, "an undated event is before any day");

    refused(
        "manageEvents",
        &json!({ "action": "list", "start": "soon" }),
        "start \"soon\"",
    );
    refused(
        "manageEvents",
        &json!({ "action": "list", "end": "soon" }),
        "end \"soon\"",
    );
    refused(
        "manageEvents",
        &json!({ "action": "list", "caption": "x" }),
        "list takes start and end",
    );
    refused(
        "manageEvents",
        &json!({ "action": "list", "eventId": 1 }),
        "list takes start and end",
    );
}

#[test]
fn manage_events_creates_updates_and_deletes() {
    let saved = json!({ "id": 28961, "caption": "Winter sale", "date": "2026-12-18T00:00:00", "origin": "API", "details": "20% off", "products": ["42"] });
    let mut transport = answering(std::slice::from_ref(&saved));
    let body = json!({ "action": "create", "caption": " Winter sale ", "date": "yesterday", "details": "20% off", "products": [42] });
    let answer = ok("manageEvents", &body, &mut transport);
    assert_eq!(transport.sent[0].method, Method::Post);
    assert_eq!(
        transport.body(0),
        json!({ "caption": "Winter sale", "date": "2026-12-18", "products": [42], "details": "20% off" })
    );
    assert_eq!(answer["event"]["eventId"], 28961);
    assert_eq!(answer["action"], "create");

    let mut transport = answering(std::slice::from_ref(&saved));
    let body =
        json!({ "action": "create", "caption": "Launch", "date": "2026-12-01", "products": [] });
    ok("manageEvents", &body, &mut transport);
    assert_eq!(
        transport.body(0),
        json!({ "caption": "Launch", "date": "2026-12-01", "products": ["all"] })
    );

    let mut transport = answering(&[events(), saved.clone()]);
    let body = json!({ "action": "update", "eventId": 123457, "caption": "v2 Live" });
    let answer = ok("manageEvents", &body, &mut transport);
    assert_eq!(transport.sent[1].method, Method::Put);
    assert_eq!(path_of(&transport, 1), "events/123457");
    assert_eq!(
        transport.body(1),
        json!({ "caption": "v2 Live", "date": "2026-12-15", "products": ["300400"], "details": "Notes" })
    );
    assert_eq!(answer["action"], "update");

    let mut transport = answering(&[events(), saved.clone()]);
    let body = json!({ "action": "update", "eventId": 123458, "date": "2026-12-02", "details": "New", "products": [7] });
    ok("manageEvents", &body, &mut transport);
    assert_eq!(
        transport.body(1),
        json!({ "caption": "Undated", "date": "2026-12-02", "products": [7], "details": "New" })
    );

    let mut transport = answering(&[json!({ "9": { "id": 9 } }), saved]);
    ok(
        "manageEvents",
        &json!({ "action": "update", "eventId": 9, "products": [1] }),
        &mut transport,
    );
    assert_eq!(
        transport.body(1),
        json!({ "caption": "", "date": "", "products": [1] })
    );

    let mut transport = answering(&[events()]);
    let message = error_of(call(
        "manageEvents",
        &json!({ "action": "update", "eventId": 1, "caption": "x" }),
        &mut transport,
    ));
    assert!(message.contains("there is no event 1"), "{message}");

    let mut transport = FakeTransport::answering([(204, "")]);
    let answer = ok(
        "manageEvents",
        &json!({ "action": "delete", "eventId": 5438 }),
        &mut transport,
    );
    assert_eq!(transport.sent[0].method, Method::Delete);
    assert_eq!(path_of(&transport, 0), "events/5438");
    assert_eq!(
        answer,
        json!({ "action": "delete", "eventId": 5438, "deleted": true })
    );

    fails_at_every_step(
        "manageEvents",
        &json!({ "action": "update", "eventId": 123457, "caption": "x" }),
        &[events(), json!({})],
    );
}

#[test]
fn manage_events_refuses_what_an_action_does_not_take() {
    refused(
        "manageEvents",
        &json!({ "action": "create", "caption": "x" }),
        "create needs caption and date",
    );
    refused(
        "manageEvents",
        &json!({ "action": "create", "date": "today" }),
        "create needs caption and date",
    );
    refused(
        "manageEvents",
        &json!({ "action": "create", "caption": " ", "date": "today" }),
        "caption must not be blank",
    );
    refused(
        "manageEvents",
        &json!({ "action": "create", "caption": "x", "date": "someday" }),
        "date \"someday\"",
    );
    for body in [
        json!({ "action": "create", "eventId": 1, "caption": "x", "date": "today" }),
        json!({ "action": "create", "caption": "x", "date": "today", "start": "today" }),
        json!({ "action": "create", "caption": "x", "date": "today", "end": "today" }),
        json!({ "action": "update", "caption": "x" }),
        json!({ "action": "update", "eventId": 1 }),
        json!({ "action": "update", "eventId": 1, "caption": "x", "start": "today" }),
        json!({ "action": "update", "eventId": 1, "caption": "x", "end": "today" }),
        json!({ "action": "delete" }),
        json!({ "action": "delete", "eventId": 1, "details": "x" }),
        json!({ "action": "delete", "eventId": 1, "start": "today" }),
        json!({ "action": "delete", "eventId": 1, "end": "today" }),
    ] {
        refused("manageEvents", &body, "delete takes eventId");
    }
    let message = invalid_of(call(
        "manageEvents",
        &json!({ "action": "remove" }),
        &mut FakeTransport::default(),
    ));
    assert!(message.contains("remove"), "{message}");
}
