// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use serde_json::{Value, json};

use crate::tests::{
    answering, bulk_of, call, error_of, fails_at_every_step, field, fields, form_of, get,
    invalid_of, method, ok, refused, site_body, upstream_of,
};

#[test]
fn sites_are_listed_and_searched() {
    let sites = json!([site_body(true), { "idsite": "3", "name": "Blog", "main_url": "https://blog.example.com", "ecommerce": "0" }]);
    let mut transport = answering(&[sites.to_string()]);
    let answer = ok("listSites", &json!({}), &mut transport);
    assert_eq!(form_of(&transport, 0).len(), 0);
    assert_eq!(answer["count"], 2);
    assert_eq!(
        answer["sites"][0],
        json!({ "siteId": 1, "name": "Example Shop", "mainUrl": "https://shop.example.com",
                "type": "website", "ecommerce": true, "siteSearch": true, "timezone": "Europe/Paris",
                "currency": "EUR", "createdAt": "2021-06-27 09:42:22", "excludeUnknownUrls": false })
    );
    for (search, count) in [("BLOG.example", 1), ("  ", 2), ("nothing", 0)] {
        let mut transport = answering(&[sites.to_string()]);
        let answer = ok("listSites", &json!({ "search": search }), &mut transport);
        assert_eq!(answer["count"], count, "{search}");
    }
}

/// The answers of reading a site back: its fields, URLs and tracking code.
fn read_back(tracking: bool) -> String {
    let mut answers = vec![
        site_body(false),
        json!(["https://shop.example.com", "https://example.com"]),
    ];
    if tracking {
        answers.push(json!({ "value": "<!-- Matomo -->" }));
    }
    Value::Array(answers).to_string()
}

#[test]
fn a_site_is_created_with_its_tracking_code() {
    let mut transport = answering(&[json!({ "value": 4 }).to_string(), read_back(true)]);
    let answer = ok(
        "manageSites",
        &json!({ "action": "create", "name": " Example Docs ", "urls": ["https://docs.example.com", "https://help.example.com"],
                 "excludedIps": ["203.0.113.0/24", "198.51.100.7"], "ecommerce": false, "siteSearch": true,
                 "excludeUnknownUrls": true, "timezone": "Europe/Paris", "currency": "EUR", "group": "Docs",
                 "startDate": "2026-12-01" }),
        &mut transport,
    );
    assert_eq!(method(&transport, 0), "SitesManager.addSite");
    assert_eq!(
        field(&transport, 0, "siteName").as_deref(),
        Some("Example Docs")
    );
    assert_eq!(
        fields(&transport, 0, "urls[]"),
        ["https://docs.example.com", "https://help.example.com"]
    );
    for (key, value) in [
        ("excludedIps", "203.0.113.0/24,198.51.100.7"),
        ("ecommerce", "0"),
        ("siteSearch", "1"),
        ("excludeUnknownUrls", "1"),
        ("timezone", "Europe/Paris"),
        ("currency", "EUR"),
        ("group", "Docs"),
        ("startDate", "2026-12-01"),
    ] {
        assert_eq!(field(&transport, 0, key).as_deref(), Some(value), "{key}");
    }
    assert_eq!(field(&transport, 0, "excludedReferrers"), None);
    let calls = bulk_of(&transport, 1);
    assert_eq!(get(&calls[0], "idSite"), Some("4"));
    assert_eq!(
        get(&calls[2], "method"),
        Some("SitesManager.getJavascriptTag")
    );
    assert_eq!(answer["action"], "create");
    assert_eq!(answer["siteId"], 4);
    assert_eq!(answer["trackingCode"], "<!-- Matomo -->");
    assert_eq!(
        answer["site"]["urls"],
        json!(["https://shop.example.com", "https://example.com"])
    );
    assert_eq!(
        answer["site"]["searchKeywordParameters"],
        json!(["q", "query"])
    );
    assert_eq!(answer["site"]["excludedReferrers"], json!([]));
    let mut transport = answering(&[json!({ "value": 0 }).to_string()]);
    assert!(
        upstream_of(call(
            "manageSites",
            &json!({ "action": "create", "name": "X", "urls": ["https://x.example"] }),
            &mut transport
        ))
        .contains("no id for the new site")
    );
    let mut transport = answering(&[
        json!({ "value": 4 }).to_string(),
        json!([[], [], {}]).to_string(),
    ]);
    assert_eq!(
        error_of(call(
            "manageSites",
            &json!({ "action": "create", "name": "X", "urls": ["https://x.example"] }),
            &mut transport
        )),
        "Matomo has no site 4"
    );
}

#[test]
fn a_site_update_sends_back_the_lists_matomo_would_clear() {
    let mut transport = answering(&[
        site_body(true).to_string(),
        json!({ "result": "success", "message": "ok" }).to_string(),
        read_back(false),
    ]);
    let answer = ok(
        "manageSites",
        &json!({ "action": "update", "siteId": 1, "name": "Shop", "urls": ["https://shop.example.com"],
                 "excludedReferrers": [], "excludedUserAgents": ["bot"] }),
        &mut transport,
    );
    assert_eq!(method(&transport, 0), "SitesManager.getSiteFromId");
    assert_eq!(method(&transport, 1), "SitesManager.updateSite");
    for (key, value) in [
        ("idSite", "1"),
        ("siteName", "Shop"),
        ("searchKeywordParameters", "q,query"),
        ("searchCategoryParameters", ""),
        ("excludedIps", "203.0.113.0/24"),
        ("excludedQueryParameters", "sessionid"),
        ("excludedUserAgents", "bot"),
        ("excludedReferrers", ""),
    ] {
        assert_eq!(field(&transport, 1, key).as_deref(), Some(value), "{key}");
    }
    assert_eq!(
        fields(&transport, 1, "urls[]"),
        ["https://shop.example.com"]
    );
    assert_eq!(field(&transport, 1, "currency"), None);
    assert_eq!(answer["action"], "update");
    assert!(answer.get("trackingCode").is_none());
    let mut transport = answering(&[
        site_body(true).to_string(),
        "{}".to_owned(),
        read_back(false),
    ]);
    ok(
        "manageSites",
        &json!({ "action": "update", "siteId": 1, "currency": "USD" }),
        &mut transport,
    );
    assert_eq!(field(&transport, 1, "siteName"), None);
    assert_eq!(fields(&transport, 1, "urls[]").len(), 0);
    fails_at_every_step(
        "manageSites",
        &json!({ "action": "update", "siteId": 1 }),
        &[
            site_body(true).to_string(),
            "{}".to_owned(),
            read_back(false),
        ],
    );
}

#[test]
fn a_site_is_read_or_gives_its_tracking_code() {
    let mut transport = answering(&[read_back(false)]);
    let answer = ok(
        "manageSites",
        &json!({ "action": "get", "siteId": 1 }),
        &mut transport,
    );
    assert_eq!(answer["action"], "get");
    assert_eq!(answer["site"]["excludedIps"], json!(["203.0.113.0/24"]));
    let mut transport = answering(&[json!({ "value": "<script>" }).to_string()]);
    let answer = ok(
        "manageSites",
        &json!({ "action": "trackingCode", "siteId": 1 }),
        &mut transport,
    );
    assert_eq!(
        answer,
        json!({ "action": "trackingCode", "siteId": 1, "trackingCode": "<script>" })
    );
}

#[test]
fn a_site_change_that_matomo_would_refuse_is_refused_first() {
    for (body, part) in [
        (
            json!({ "action": "create", "siteId": 1, "name": "X", "urls": ["https://x"] }),
            "leave siteId out",
        ),
        (
            json!({ "action": "create", "name": "X" }),
            "create needs name and urls",
        ),
        (
            json!({ "action": "update", "siteId": 1, "name": " " }),
            "name must not be blank",
        ),
        (
            json!({ "action": "update", "siteId": 1, "urls": [] }),
            "urls must list",
        ),
        (
            json!({ "action": "update", "siteId": 1, "urls": ["example.com"] }),
            "urls must list",
        ),
        (
            json!({ "action": "update", "siteId": 1, "startDate": "Dec 1" }),
            "must be YYYY-MM-DD",
        ),
        (
            json!({ "action": "remove", "siteId": 1 }),
            "unknown variant",
        ),
    ] {
        refused("manageSites", &body, part);
    }
}

/// A segment as `SegmentEditor.get` answers it.
fn segment() -> Value {
    json!({ "idsegment": "7", "name": "Mobile buyers", "definition": "deviceType==smartphone",
            "enable_only_idsite": "1", "auto_archive": "0", "enable_all_users": "0",
            "login": "jane", "ts_last_edit": "2026-12-19 08:12:03", "deleted": "0" })
}

#[test]
fn segments_are_listed_created_updated_and_deleted() {
    let mut transport = answering(&[json!([segment()]).to_string()]);
    let answer = ok(
        "manageSegments",
        &json!({ "action": "list", "siteId": 1 }),
        &mut transport,
    );
    assert_eq!(field(&transport, 0, "idSite").as_deref(), Some("1"));
    assert_eq!(answer["count"], 1);
    assert_eq!(
        answer["segments"][0],
        json!({ "segmentId": 7, "name": "Mobile buyers", "definition": "deviceType==smartphone",
                "siteId": 1, "autoArchive": false, "allUsers": false, "owner": "jane",
                "updatedAt": "2026-12-19 08:12:03" })
    );
    let mut transport = answering(&[json!([]).to_string()]);
    ok(
        "manageSegments",
        &json!({ "action": "list" }),
        &mut transport,
    );
    assert_eq!(form_of(&transport, 0).len(), 0);
    let mut transport = answering(&[json!({ "value": 7 }).to_string(), segment().to_string()]);
    let answer = ok(
        "manageSegments",
        &json!({ "action": "create", "name": " Mobile buyers ", "definition": "deviceType==smartphone", "autoArchive": true }),
        &mut transport,
    );
    assert_eq!(method(&transport, 0), "SegmentEditor.add");
    assert_eq!(
        form_of(&transport, 0),
        [
            ("name".to_owned(), "Mobile buyers".to_owned()),
            ("definition".to_owned(), "deviceType==smartphone".to_owned()),
            ("autoArchive".to_owned(), "1".to_owned()),
            ("enabledAllUsers".to_owned(), "0".to_owned()),
        ]
    );
    assert_eq!(answer["segment"]["segmentId"], 7);
    let mut transport = answering(&[json!({ "value": [] }).to_string()]);
    assert!(
        upstream_of(call(
            "manageSegments",
            &json!({ "action": "create", "siteId": 1, "name": "A", "definition": "a==b" }),
            &mut transport
        ))
        .contains("no id for the new segment")
    );
}

#[test]
fn segment_updates_keep_what_they_are_not_given_and_deletes_answer_the_segment() {
    let mut transport = answering(&[
        segment().to_string(),
        "{}".to_owned(),
        segment().to_string(),
    ]);
    ok(
        "manageSegments",
        &json!({ "action": "update", "segmentId": 7, "allUsers": true }),
        &mut transport,
    );
    assert_eq!(method(&transport, 1), "SegmentEditor.update");
    for (key, value) in [
        ("idSegment", "7"),
        ("name", "Mobile buyers"),
        ("definition", "deviceType==smartphone"),
        ("idSite", "1"),
        ("autoArchive", "0"),
        ("enabledAllUsers", "1"),
    ] {
        assert_eq!(field(&transport, 1, key).as_deref(), Some(value), "{key}");
    }
    let mut transport = answering(&[
        segment().to_string(),
        "{}".to_owned(),
        segment().to_string(),
    ]);
    ok(
        "manageSegments",
        &json!({ "action": "update", "segmentId": 7, "allSites": true, "name": "All buyers", "definition": "visitEcommerceStatus==ordered" }),
        &mut transport,
    );
    assert_eq!(field(&transport, 1, "idSite"), None);
    assert_eq!(field(&transport, 1, "name").as_deref(), Some("All buyers"));
    let mut transport = answering(&[
        segment().to_string(),
        "{}".to_owned(),
        segment().to_string(),
    ]);
    ok(
        "manageSegments",
        &json!({ "action": "update", "segmentId": 7, "siteId": 3, "autoArchive": true }),
        &mut transport,
    );
    assert_eq!(field(&transport, 1, "idSite").as_deref(), Some("3"));
    let mut transport = answering(&[
        json!({ "name": "x" }).to_string(),
        "{}".to_owned(),
        segment().to_string(),
    ]);
    ok(
        "manageSegments",
        &json!({ "action": "update", "segmentId": 7 }),
        &mut transport,
    );
    assert_eq!(field(&transport, 1, "idSite"), None);
    let mut transport = answering(&[segment().to_string(), "{}".to_owned()]);
    let answer = ok(
        "manageSegments",
        &json!({ "action": "delete", "segmentId": "7" }),
        &mut transport,
    );
    assert_eq!(method(&transport, 1), "SegmentEditor.delete");
    assert_eq!(answer["segment"]["name"], "Mobile buyers");
    let mut transport = answering(&[Value::Null.to_string()]);
    assert_eq!(
        error_of(call(
            "manageSegments",
            &json!({ "action": "delete", "segmentId": 8 }),
            &mut transport
        )),
        "Matomo has no segment 8 this token can see"
    );
    fails_at_every_step(
        "manageSegments",
        &json!({ "action": "update", "segmentId": 7 }),
        &[
            segment().to_string(),
            "{}".to_owned(),
            segment().to_string(),
        ],
    );
    fails_at_every_step(
        "manageSegments",
        &json!({ "action": "create", "name": "A", "definition": "a==b" }),
        &[json!({ "value": 7 }).to_string(), segment().to_string()],
    );
}

#[test]
fn segment_changes_that_cannot_work_are_refused() {
    for (body, part) in [
        (
            json!({ "action": "list", "siteId": "x" }),
            "siteId must be a positive number",
        ),
        (
            json!({ "action": "delete", "segmentId": 0 }),
            "segmentId must be a positive number",
        ),
        (
            json!({ "action": "create", "siteId": 1, "allSites": true, "name": "A", "definition": "a==b" }),
            "not both",
        ),
        (
            json!({ "action": "create", "name": " ", "definition": "a==b" }),
            "must not be blank",
        ),
        (
            json!({ "action": "create", "segmentId": 3, "name": "A", "definition": "a==b" }),
            "leave segmentId out",
        ),
        (
            json!({ "action": "create", "name": "A" }),
            "create needs name and definition",
        ),
        (json!({ "action": "update" }), "need segmentId"),
    ] {
        refused("manageSegments", &body, part);
    }
}

/// An annotation as Matomo answers it.
fn note() -> Value {
    json!({ "date": "2026-12-18", "note": "Winter sale launched", "starred": 1, "user": "jane",
            "idNote": 12, "canEditOrDelete": true })
}

#[test]
fn annotations_are_listed_added_changed_and_deleted() {
    let mut transport = answering(&[json!({ "1": [note()] }).to_string()]);
    let answer = ok(
        "manageAnnotations",
        &json!({ "siteId": 1, "action": "list", "date": "today", "period": "month", "lastN": 3 }),
        &mut transport,
    );
    assert_eq!(method(&transport, 0), "Annotations.getAll");
    assert_eq!(field(&transport, 0, "date").as_deref(), Some("today"));
    assert_eq!(field(&transport, 0, "period").as_deref(), Some("month"));
    assert_eq!(field(&transport, 0, "lastN").as_deref(), Some("3"));
    assert_eq!(answer["count"], 1);
    assert_eq!(
        answer["annotations"][0],
        json!({ "annotationId": 12, "date": "2026-12-18", "note": "Winter sale launched",
                "starred": true, "user": "jane", "canEdit": true })
    );
    let mut transport = answering(&[json!([[]]).to_string()]);
    let answer = ok(
        "manageAnnotations",
        &json!({ "siteId": 1, "action": "list" }),
        &mut transport,
    );
    assert_eq!(answer["count"], 0);
    assert_eq!(form_of(&transport, 0).len(), 1);
    let mut transport = answering(&[note().to_string()]);
    let answer = ok(
        "manageAnnotations",
        &json!({ "siteId": 1, "action": "create", "date": "2026-12-18", "note": " Winter sale launched ", "starred": true }),
        &mut transport,
    );
    assert_eq!(method(&transport, 0), "Annotations.add");
    assert_eq!(
        field(&transport, 0, "note").as_deref(),
        Some("Winter sale launched")
    );
    assert_eq!(field(&transport, 0, "starred").as_deref(), Some("1"));
    assert_eq!(answer["annotation"]["annotationId"], 12);
    let mut transport = answering(&[note().to_string()]);
    ok(
        "manageAnnotations",
        &json!({ "siteId": 1, "action": "update", "annotationId": 12, "starred": false }),
        &mut transport,
    );
    assert_eq!(method(&transport, 0), "Annotations.save");
    assert_eq!(field(&transport, 0, "idNote").as_deref(), Some("12"));
    assert_eq!(field(&transport, 0, "starred").as_deref(), Some("0"));
    assert_eq!(field(&transport, 0, "note"), None);
    let mut transport = answering(&["{}".to_owned()]);
    let answer = ok(
        "manageAnnotations",
        &json!({ "siteId": 1, "action": "delete", "annotationId": "12", "note": "ignored" }),
        &mut transport,
    );
    assert_eq!(method(&transport, 0), "Annotations.delete");
    assert_eq!(field(&transport, 0, "note"), None);
    assert_eq!(
        answer,
        json!({ "action": "delete", "siteId": 1, "annotationId": 12 })
    );
}

#[test]
fn annotation_changes_that_cannot_work_are_refused() {
    for (body, part) in [
        (
            json!({ "action": "create", "date": "today", "note": "x" }),
            "must be YYYY-MM-DD",
        ),
        (
            json!({ "action": "list", "date": "soon" }),
            "must be YYYY-MM-DD",
        ),
        (
            json!({ "action": "create", "date": "2026-12-18", "note": " " }),
            "note must not be blank",
        ),
        (
            json!({ "action": "create", "annotationId": 3 }),
            "leave annotationId out",
        ),
        (
            json!({ "action": "create", "note": "x" }),
            "create needs date and note",
        ),
        (
            json!({ "action": "create", "date": "2026-12-18" }),
            "create needs date and note",
        ),
        (json!({ "action": "delete" }), "need annotationId"),
        (
            json!({ "action": "delete", "annotationId": -1 }),
            "annotationId",
        ),
    ] {
        let mut transport = answering(&[]);
        let message = invalid_of(call("manageAnnotations", &body, &mut transport));
        assert!(message.contains(part), "{body}: {message}");
        assert_eq!(transport.sent.len(), 0);
    }
}
