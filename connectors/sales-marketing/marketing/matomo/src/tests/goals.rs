// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use serde_json::{Value, json};

use crate::tests::{
    answering, bulk_of, call, error_of, fails_at_every_step, field, get, method, ok, refused,
    site_body, upstream_of,
};

/// A goal as `Goals.getGoal` answers it.
fn goal() -> Value {
    json!({ "idsite": "1", "idgoal": "4", "name": "Newsletter sign-up", "description": "",
            "match_attribute": "url", "pattern": "/newsletter/thanks", "pattern_type": "contains",
            "case_sensitive": "0", "allow_multiple": "0", "revenue": "1", "deleted": "0",
            "event_value_as_revenue": "0" })
}

#[test]
fn goals_come_with_their_conversions_and_the_shop_with_orders_and_carts() {
    let setup = json!([site_body(true), [goal()]]);
    let figures = json!([
        { "nb_conversions": 1084, "nb_visits_converted": 1049, "conversion_rate": 0.0789, "revenue": 74575.8 },
        { "nb_conversions": 26, "nb_visits_converted": 26, "conversion_rate": 0.002, "revenue": 26 },
        { "nb_conversions": 401, "revenue": 73901.8, "revenue_subtotal": 106790.81, "items": 544, "avg_order_revenue": 184.29 },
        { "nb_conversions": 1633, "revenue": 370383.95, "items": 2643 },
    ]);
    let mut transport = answering(&[setup.to_string(), figures.to_string()]);
    let answer = ok(
        "getGoals",
        &json!({ "siteId": 1, "period": "month", "date": "2026-11-01", "segment": "countryCode==fr" }),
        &mut transport,
    );
    let calls = bulk_of(&transport, 1);
    assert_eq!(calls.len(), 4);
    assert_eq!(get(&calls[0], "idGoal"), None);
    assert_eq!(get(&calls[1], "idGoal"), Some("4"));
    assert_eq!(get(&calls[2], "idGoal"), Some("ecommerceOrder"));
    assert_eq!(get(&calls[3], "idGoal"), Some("ecommerceAbandonedCart"));
    assert_eq!(get(&calls[3], "segment"), Some("countryCode==fr"));
    assert_eq!(get(&calls[3], "period"), Some("month"));
    assert_eq!(answer["currency"], "EUR");
    assert_eq!(answer["segment"], "countryCode==fr");
    assert_eq!(answer["overall"]["conversions"], 1084);
    assert_eq!(
        answer["goals"][0],
        json!({ "goalId": 4, "name": "Newsletter sign-up", "matchAttribute": "url",
                "pattern": "/newsletter/thanks", "patternType": "contains", "caseSensitive": false,
                "allowMultiple": false, "defaultRevenue": 1.0, "useEventValueAsRevenue": false,
                "conversions": 26, "convertedVisits": 26, "conversionRate": 0.002, "revenue": 26.0 })
    );
    assert_eq!(answer["ecommerce"]["orders"], 401);
    assert_eq!(answer["ecommerce"]["averageOrderValue"], 184.29);
    assert_eq!(answer["ecommerce"]["abandonedCarts"], 1633);
    assert_eq!(answer["ecommerce"]["abandonedCartsItems"], 2643);
    let mut transport = answering(&[
        json!([site_body(false), []]).to_string(),
        json!([{}]).to_string(),
    ]);
    let answer = ok("getGoals", &json!({ "siteId": 1 }), &mut transport);
    assert_eq!(answer["ecommerce"], Value::Null);
    assert!(answer.get("segment").is_none());
    fails_at_every_step("getGoals", &json!({ "siteId": 1 }), &[setup.to_string()]);
    refused(
        "getGoals",
        &json!({ "date": "last7" }),
        "getReport gives a series",
    );
    refused(
        "getGoals",
        &json!({ "date": "x y" }),
        "is not a Matomo date",
    );
}

#[test]
fn a_goal_is_created_checked_and_answered_with_its_id() {
    let mut transport = answering(&[json!({ "value": 11 }).to_string()]);
    let answer = ok(
        "manageGoals",
        &json!({ "siteId": 1, "action": "create", "name": " Demo requested ", "matchAttribute": "url",
                 "pattern": "/demo/thanks", "revenue": 50, "description": "Form" }),
        &mut transport,
    );
    assert_eq!(method(&transport, 0), "Goals.addGoal");
    for (key, value) in [
        ("idSite", "1"),
        ("name", "Demo requested"),
        ("matchAttribute", "url"),
        ("pattern", "/demo/thanks"),
        ("patternType", "contains"),
        ("caseSensitive", "0"),
        ("revenue", "50"),
        ("allowMultipleConversionsPerVisit", "0"),
        ("description", "Form"),
        ("useEventValueAsRevenue", "0"),
    ] {
        assert_eq!(field(&transport, 0, key).as_deref(), Some(value), "{key}");
    }
    assert_eq!(
        answer,
        json!({ "action": "create", "siteId": 1, "goal": {
            "goalId": 11, "name": "Demo requested", "description": "Form", "matchAttribute": "url",
            "pattern": "/demo/thanks", "patternType": "contains", "caseSensitive": false,
            "allowMultiple": false, "defaultRevenue": 50.0, "useEventValueAsRevenue": false } })
    );
    let mut transport = answering(&[json!({ "value": 12 }).to_string()]);
    let answer = ok(
        "manageGoals",
        &json!({ "siteId": 1, "action": "create", "name": "Long visit", "matchAttribute": "visit_duration",
                 "pattern": "5", "caseSensitive": true, "allowMultiple": true, "useEventValueAsRevenue": true }),
        &mut transport,
    );
    assert_eq!(answer["goal"]["patternType"], "greater_than");
    assert_eq!(field(&transport, 0, "caseSensitive").as_deref(), Some("1"));
    let mut transport = answering(&[json!({ "value": 13 }).to_string()]);
    ok(
        "manageGoals",
        &json!({ "siteId": 1, "action": "create", "name": "Called us", "matchAttribute": "manually",
                 "pattern": "ignored", "patternType": "EXACT" }),
        &mut transport,
    );
    assert_eq!(field(&transport, 0, "pattern").as_deref(), Some(""));
    assert_eq!(field(&transport, 0, "patternType").as_deref(), Some(""));
    let mut transport = answering(&[json!({ "value": "x" }).to_string()]);
    assert!(
        upstream_of(call(
            "manageGoals",
            &json!({ "siteId": 1, "action": "create", "name": "A", "matchAttribute": "title", "pattern": "B" }),
            &mut transport
        ))
        .contains("no id for the new goal")
    );
}

#[test]
fn a_goal_that_matomo_would_refuse_is_refused_first() {
    let create = |extra: Value| {
        let mut body = json!({ "siteId": 1, "action": "create", "name": "G", "matchAttribute": "url", "pattern": "/x" });
        for (key, value) in extra.as_object().unwrap() {
            body[key] = value.clone();
        }
        body
    };
    for (body, part) in [
        (create(json!({ "goalId": 3 })), "leave goalId out"),
        (json!({ "action": "update" }), "need goalId"),
        (
            json!({ "action": "delete", "goalId": "x" }),
            "goalId must be a positive number",
        ),
        (
            json!({ "action": "create", "name": "G", "pattern": "/x" }),
            "create needs matchAttribute",
        ),
        (create(json!({ "name": " " })), "a goal needs a name"),
        (create(json!({ "pattern": " " })), "needs a pattern"),
        (
            create(json!({ "patternType": "greater_than" })),
            "does not go with matchAttribute url",
        ),
        (
            create(json!({ "matchAttribute": "visit_total_actions", "patternType": "regex" })),
            "use greater_than",
        ),
        (
            create(json!({ "patternType": "exact" })),
            "an exact URL pattern must be a full URL",
        ),
        (
            create(json!({ "revenue": -1 })),
            "revenue must be 0 or more",
        ),
        (
            create(json!({ "matchAttribute": "visits" })),
            "unknown variant",
        ),
    ] {
        refused("manageGoals", &body, part);
    }
    let mut transport = answering(&[json!({ "value": 14 }).to_string()]);
    ok(
        "manageGoals",
        &json!({ "siteId": 1, "action": "create", "name": "Exact", "matchAttribute": "title", "pattern": "Thanks", "patternType": "exact" }),
        &mut transport,
    );
}

#[test]
fn a_goal_update_keeps_what_it_is_not_given_and_delete_answers_the_goal() {
    let mut transport = answering(&[
        goal().to_string(),
        json!({ "result": "success", "message": "ok" }).to_string(),
    ]);
    let answer = ok(
        "manageGoals",
        &json!({ "siteId": 1, "action": "update", "goalId": "4", "revenue": 2.5, "patternType": " Regex ",
                 "pattern": "^/newsletter/(thanks|done)" }),
        &mut transport,
    );
    assert_eq!(method(&transport, 0), "Goals.getGoal");
    assert_eq!(field(&transport, 0, "idGoal").as_deref(), Some("4"));
    assert_eq!(method(&transport, 1), "Goals.updateGoal");
    assert_eq!(field(&transport, 1, "idGoal").as_deref(), Some("4"));
    assert_eq!(
        field(&transport, 1, "name").as_deref(),
        Some("Newsletter sign-up")
    );
    assert_eq!(
        field(&transport, 1, "patternType").as_deref(),
        Some("regex")
    );
    assert_eq!(field(&transport, 1, "revenue").as_deref(), Some("2.5"));
    assert_eq!(answer["goal"]["goalId"], 4);
    assert_eq!(answer["goal"]["pattern"], "^/newsletter/(thanks|done)");
    assert_eq!(answer["action"], "update");
    let mut transport = answering(&[
        goal().to_string(),
        json!({ "result": "success", "message": "ok" }).to_string(),
    ]);
    let answer = ok(
        "manageGoals",
        &json!({ "siteId": 1, "action": "delete", "goalId": 4 }),
        &mut transport,
    );
    assert_eq!(method(&transport, 1), "Goals.deleteGoal");
    assert_eq!(answer["action"], "delete");
    assert_eq!(answer["goal"]["name"], "Newsletter sign-up");
    let mut transport = answering(&[Value::Null.to_string()]);
    assert_eq!(
        error_of(call(
            "manageGoals",
            &json!({ "siteId": 1, "action": "delete", "goalId": 9 }),
            &mut transport
        )),
        "Matomo has no goal 9 on site 1 (getGoals lists them)"
    );
    let broken = json!({ "name": "Odd", "match_attribute": "something_new", "pattern_type": "" });
    let mut transport = answering(&[broken.to_string(), "{}".to_owned()]);
    ok(
        "manageGoals",
        &json!({ "siteId": 1, "action": "update", "goalId": 5, "name": "Renamed" }),
        &mut transport,
    );
    assert_eq!(
        field(&transport, 1, "matchAttribute").as_deref(),
        Some("manually")
    );
    let mut transport = answering(&[goal().to_string()]);
    let message = crate::tests::invalid_of(call(
        "manageGoals",
        &json!({ "siteId": 1, "action": "update", "goalId": 4, "pattern": "" }),
        &mut transport,
    ));
    assert!(message.contains("needs a pattern"), "{message}");
    fails_at_every_step(
        "manageGoals",
        &json!({ "siteId": 1, "action": "update", "goalId": 4 }),
        &[goal().to_string(), "{}".to_owned()],
    );
    fails_at_every_step(
        "manageGoals",
        &json!({ "siteId": 1, "action": "delete", "goalId": 4 }),
        &[goal().to_string(), "{}".to_owned()],
    );
}
