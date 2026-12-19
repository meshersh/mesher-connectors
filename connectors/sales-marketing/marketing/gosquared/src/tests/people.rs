// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use mesher_connectors_kit::fake::{FakeSettings, FakeTransport};
use mesher_sdk::http::Method;
use serde_json::{Value, json};

use super::{SITE, answering, call, fails_at_every_step, ok, param, path_of, query_of, refused};

/// A People CRM profile.
fn person() -> Value {
    json!({
        "id": "user-123", "email": "ada@example.com", "name": "Ada Lovelace", "phone": null,
        "last": { "seen": "2026-12-18T09:41:00Z" }, "totals": { "visits": 42 }
    })
}

#[test]
fn search_people_sends_text_filters_fields_sort_and_a_page() {
    let mut transport = answering(&[json!({ "list": [person()], "cardinality": 3 })]);
    let filters = json!([{ "key": "property", "path": "email", "operator": "contains", "value": "example.com" }]);
    let args = json!({
        "query": "ada", "filters": filters, "fields": ["id", "email"],
        "sort": "totals.visits:desc", "limit": 1, "offset": 1
    });
    let answer = ok("searchPeople", &args, &mut transport);
    assert_eq!(path_of(&transport, 0), "people/v1/people");
    assert_eq!(
        query_of(&transport, 0),
        vec![
            ("site_token".into(), SITE.into()),
            ("query".into(), "ada".into()),
            ("filters".into(), filters.to_string()),
            ("fields".into(), "id,email".into()),
            ("sort".into(), "totals.visits:desc".into()),
            ("limit".into(), "1,1".into()),
        ]
    );
    assert_eq!(
        answer,
        json!({
            "siteToken": SITE, "total": 3, "count": 1, "nextOffset": 2,
            "people": [{
                "id": "user-123", "email": "ada@example.com", "name": "Ada Lovelace",
                "last": { "seen": "2026-12-18T09:41:00Z" }, "totals": { "visits": 42 }
            }]
        })
    );
}

#[test]
fn search_people_lists_a_smart_group() {
    let mut transport = answering(&[json!([person()])]);
    let args = json!({ "smartGroup": "big customers" });
    let answer = ok("searchPeople", &args, &mut transport);
    assert_eq!(
        path_of(&transport, 0),
        "people/v1/smartgroups/big%20customers/people"
    );
    assert_eq!(param(&transport, 0, "limit").unwrap(), "0,20");
    assert_eq!(answer["count"], 1);
    assert!(answer.get("total").is_none());
    assert!(answer.get("nextOffset").is_none());
}

#[test]
fn search_people_refuses_what_it_cannot_ask() {
    refused(
        "searchPeople",
        &json!({ "smartGroup": "a", "filters": [] }),
        "give filters or smartGroup, not both",
    );
    refused(
        "searchPeople",
        &json!({ "smartGroup": " " }),
        "smartGroup is empty",
    );
    refused(
        "searchPeople",
        &json!({ "filters": { "key": "property" } }),
        "filters must be a list",
    );
    refused("searchPeople", &json!({ "sort": "" }), "sort is empty");
    refused(
        "searchPeople",
        &json!({ "limit": 251 }),
        "limit must be from 1 to 250",
    );
}

#[test]
fn get_person_reads_the_profile_events_and_devices() {
    let feed = json!({ "list": [{ "type": "event", "name": "Upgraded plan" }] });
    let devices = json!({ "list": [{ "id": "d-1", "browser": "Chrome" }] });
    let mut transport = answering(&[person(), feed, devices]);
    let args = json!({
        "personId": "email:ada@example.com", "events": 5, "from": "2026-12-01",
        "to": "today", "devices": true
    });
    let answer = ok("getPerson", &args, &mut transport);
    assert_eq!(
        path_of(&transport, 0),
        "people/v1/people/email%3Aada%40example.com"
    );
    assert_eq!(
        path_of(&transport, 1),
        "people/v1/people/email%3Aada%40example.com/feed"
    );
    assert_eq!(
        query_of(&transport, 1),
        vec![
            ("site_token".into(), SITE.into()),
            ("from".into(), "2026-12-01".into()),
            ("to".into(), "2026-12-19".into()),
            ("limit".into(), "0,5".into()),
        ]
    );
    assert_eq!(
        path_of(&transport, 2),
        "people/v1/people/email%3Aada%40example.com/devices"
    );
    assert_eq!(param(&transport, 2, "limit").unwrap(), "0,50");
    assert_eq!(answer["person"]["name"], "Ada Lovelace");
    assert!(answer["person"].get("phone").is_none());
    assert_eq!(answer["events"][0]["name"], "Upgraded plan");
    assert_eq!(answer["devices"][0]["id"], "d-1");

    let mut transport = answering(&[person()]);
    let answer = ok(
        "getPerson",
        &json!({ "personId": "user-123", "events": 0, "devices": false }),
        &mut transport,
    );
    assert_eq!(transport.sent.len(), 1);
    assert!(answer.get("events").is_none());
    assert!(answer.get("devices").is_none());

    refused("getPerson", &json!({ "personId": "" }), "personId is empty");
    refused(
        "getPerson",
        &json!({ "personId": "a", "events": 251 }),
        "events must be",
    );
    refused(
        "getPerson",
        &json!({ "personId": "a", "from": "x" }),
        "from \"x\"",
    );
}

#[test]
fn list_people_fields_reads_groups_properties_and_events_together() {
    let body = json!({
        "smartgroups": { "list": [{ "id": "customers", "name": "Customers", "filters": [] }] },
        "propertyTypes": { "email": { "type": "text" } },
        "eventTypes": [{ "name": "Signed up", "count": 950 }]
    });
    let mut transport = answering(&[body]);
    let answer = ok("listPeopleFields", &json!({}), &mut transport);
    assert_eq!(
        path_of(&transport, 0),
        "people/v1/smartgroups,propertyTypes,eventTypes"
    );
    assert_eq!(
        answer,
        json!({
            "siteToken": SITE,
            "smartGroups": [{ "id": "customers", "name": "Customers", "filters": [] }],
            "propertyTypes": { "email": { "type": "text" } },
            "eventTypes": [{ "name": "Signed up", "count": 950 }]
        })
    );
}

#[test]
fn update_person_posts_properties_by_id_or_email() {
    let mut transport = FakeTransport::answering([(200, "")]);
    let args = json!({
        "email": " ada@example.com ",
        "properties": { "name": "Ada Lovelace", "custom": { "plan": "pro" } }
    });
    let answer = ok("updatePerson", &args, &mut transport);
    assert_eq!(transport.sent[0].method, Method::Post);
    assert_eq!(path_of(&transport, 0), "tracking/v1/properties");
    assert_eq!(
        transport.header(0, "content-type"),
        Some("application/json")
    );
    assert_eq!(
        transport.body(0),
        json!({
            "person_id": "email:ada@example.com",
            "properties": { "name": "Ada Lovelace", "custom": { "plan": "pro" }, "email": "ada@example.com" }
        })
    );
    assert_eq!(
        answer,
        json!({
            "siteToken": SITE, "personId": "email:ada@example.com",
            "properties": ["name", "custom", "email"]
        })
    );

    let mut transport = answering(&[json!({})]);
    let args = json!({ "personId": "user-123", "email": "new@example.com",
                       "properties": { "email": "kept@example.com" } });
    ok("updatePerson", &args, &mut transport);
    assert_eq!(
        transport.body(0),
        json!({ "person_id": "user-123", "properties": { "email": "kept@example.com" } })
    );

    refused(
        "updatePerson",
        &json!({ "properties": { "a": 1 } }),
        "name the person",
    );
    refused(
        "updatePerson",
        &json!({ "personId": "u" }),
        "properties is empty",
    );
    refused(
        "updatePerson",
        &json!({ "personId": " ", "properties": { "a": 1 } }),
        "personId is empty",
    );
    refused(
        "updatePerson",
        &json!({ "email": "", "properties": { "a": 1 } }),
        "email is empty",
    );
}

#[test]
fn delete_person_deletes_and_may_blacklist() {
    let mut transport = answering(&[json!({})]);
    let answer = ok(
        "deletePerson",
        &json!({ "personId": "user 1", "blacklist": true }),
        &mut transport,
    );
    assert_eq!(transport.sent[0].method, Method::Delete);
    assert_eq!(path_of(&transport, 0), "people/v1/people/user%201");
    assert_eq!(param(&transport, 0, "blacklist").unwrap(), "true");
    assert_eq!(transport.sent[0].body.len(), 0);
    assert_eq!(
        answer,
        json!({ "siteToken": SITE, "personId": "user 1", "deleted": true, "blacklisted": true })
    );
    let mut transport = answering(&[json!({})]);
    ok("deletePerson", &json!({ "personId": "u" }), &mut transport);
    assert_eq!(param(&transport, 0, "blacklist"), None);
    refused(
        "deletePerson",
        &json!({ "personId": "" }),
        "personId is empty",
    );
}

#[test]
fn track_event_posts_the_event_for_a_person_or_anonymously() {
    let mut transport = answering(&[json!({})]);
    let args = json!({
        "name": "Upgraded plan", "data": { "plan": "pro" }, "personId": "user-123",
        "timestamp": "2026-12-18T09:40:12Z"
    });
    let answer = ok("trackEvent", &args, &mut transport);
    assert_eq!(path_of(&transport, 0), "tracking/v1/event");
    assert_eq!(
        transport.body(0),
        json!({
            "event": { "name": "Upgraded plan", "data": { "plan": "pro" } },
            "person_id": "user-123", "timestamp": "2026-12-18T09:40:12Z"
        })
    );
    assert_eq!(
        answer,
        json!({ "siteToken": SITE, "event": "Upgraded plan", "personId": "user-123",
                "timestamp": "2026-12-18T09:40:12Z" })
    );

    let mut transport = answering(&[json!({})]);
    let answer = ok(
        "trackEvent",
        &json!({ "name": "Viewed pricing", "visitorId": "v-9" }),
        &mut transport,
    );
    assert_eq!(
        transport.body(0),
        json!({ "event": { "name": "Viewed pricing" }, "visitor_id": "v-9" })
    );
    assert_eq!(answer["visitorId"], "v-9");

    refused("trackEvent", &json!({ "name": " " }), "name is empty");
    refused(
        "trackEvent",
        &json!({ "name": "a", "email": "" }),
        "email is empty",
    );
    refused(
        "trackEvent",
        &json!({ "name": "a", "timestamp": "1797667200" }),
        "timestamp \"1797667200\" is not an ISO 8601",
    );
    refused(
        "trackEvent",
        &json!({ "name": "a", "timestamp": "2026-02-30-x" }),
        "is not an ISO 8601",
    );
}

#[test]
fn track_transaction_posts_items_and_reports_the_revenue() {
    let mut transport = answering(&[json!({})]);
    let args = json!({
        "transactionId": "order-1001", "email": "ada@example.com", "quantity": 3,
        "items": [
            { "name": "T-shirt", "price": 20, "quantity": 2, "categories": ["Clothes"] },
            { "name": "Mug", "price": 12 },
            { "name": "Gift card", "revenue": 5 },
            { "name": "Sticker" }
        ]
    });
    let answer = ok("trackTransaction", &args, &mut transport);
    assert_eq!(path_of(&transport, 0), "tracking/v1/transaction");
    assert_eq!(
        transport.body(0),
        json!({
            "transaction": {
                "id": "order-1001", "quantity": 3.0,
                "items": [
                    { "name": "T-shirt", "price": 20.0, "quantity": 2.0, "categories": ["Clothes"] },
                    { "name": "Mug", "price": 12.0 },
                    { "name": "Gift card", "revenue": 5.0 },
                    { "name": "Sticker" }
                ]
            },
            "person_id": "email:ada@example.com"
        })
    );
    assert_eq!(
        answer,
        json!({ "siteToken": SITE, "transactionId": "order-1001", "revenue": 57.0,
                "items": 4, "personId": "email:ada@example.com" })
    );

    let mut transport = answering(&[json!({})]);
    let args = json!({ "revenue": 99.5, "timestamp": "2026-12-18" });
    let answer = ok("trackTransaction", &args, &mut transport);
    assert_eq!(
        transport.body(0),
        json!({ "transaction": { "revenue": 99.5 }, "timestamp": "2026-12-18" })
    );
    assert_eq!(answer["revenue"], 99.5);
    assert_eq!(answer["items"], 0);

    refused(
        "trackTransaction",
        &json!({}),
        "give the items bought, or the revenue",
    );
    refused(
        "trackTransaction",
        &json!({ "items": [] }),
        "give the items bought",
    );
    refused(
        "trackTransaction",
        &json!({ "items": [{ "name": " " }] }),
        "an item has no name",
    );
    refused(
        "trackTransaction",
        &json!({ "items": [{ "name": "a", "sku": "x" }] }),
        "sku",
    );
    refused(
        "trackTransaction",
        &json!({ "revenue": 1, "timestamp": "soon" }),
        "timestamp \"soon\"",
    );
    refused(
        "trackTransaction",
        &json!({ "revenue": 1, "personId": "" }),
        "personId is empty",
    );
}

#[test]
fn people_tools_stop_at_the_step_that_fails() {
    let none = FakeSettings::default();
    let one_site = json!([{ "site_token": SITE, "name": "Wiki" }]);
    fails_at_every_step(
        "searchPeople",
        &json!({}),
        &[one_site.clone(), json!([])],
        &none,
    );
    let args = json!({ "personId": "u", "devices": true });
    fails_at_every_step(
        "getPerson",
        &args,
        &[one_site.clone(), person(), json!([]), json!([])],
        &none,
    );
    fails_at_every_step(
        "listPeopleFields",
        &json!({}),
        &[one_site.clone(), json!({})],
        &none,
    );
    let args = json!({ "personId": "u", "properties": { "a": 1 } });
    fails_at_every_step("updatePerson", &args, &[one_site.clone(), json!({})], &none);
    fails_at_every_step(
        "deletePerson",
        &json!({ "personId": "u" }),
        &[one_site.clone(), json!({})],
        &none,
    );
    fails_at_every_step(
        "trackEvent",
        &json!({ "name": "a" }),
        &[one_site.clone(), json!({})],
        &none,
    );
    fails_at_every_step(
        "trackTransaction",
        &json!({ "revenue": 1 }),
        &[one_site, json!({})],
        &none,
    );
    let mut transport = answering(&[json!([])]);
    let message = super::invalid_of(call("searchPeople", &json!({ "limit": 0 }), &mut transport));
    assert!(message.contains("limit"), "{message}");
}
