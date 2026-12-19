// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use mesher_connectors_kit::fake::FakeSettings;
use serde_json::{Value, json};

use super::{
    SITE, answering, fails_at_every_step, ok, param, path_of, query_of, refused, settings,
};

/// `account/v1/sites` as GoSquared answers it (flat).
fn sites() -> Value {
    json!([
        {
            "id": 26940, "site_token": "GSN-106863-S", "name": "Example Wiki",
            "domain": "wiki.example.com", "url": "https://wiki.example.com/", "owner_id": 25926,
            "date_added": "2012-11-14T23:24:37+00:00", "timezone": "Australia/Melbourne",
            "timezone_offset": -660, "currency": "USD"
        },
        { "id": 52941, "site_token": "GSN-354414-J", "name": "Example Shop", "url": null }
    ])
}

#[test]
fn list_sites_gives_tokens_names_and_zones() {
    let mut transport = answering(&[sites()]);
    let answer = ok("listSites", &json!({}), &mut transport);
    assert_eq!(path_of(&transport, 0), "account/v1/sites");
    assert_eq!(
        query_of(&transport, 0),
        vec![("presenter".into(), "flat".into())]
    );
    assert_eq!(
        answer,
        json!({
            "count": 2,
            "sites": [
                {
                    "siteToken": "GSN-106863-S", "name": "Example Wiki",
                    "domain": "wiki.example.com", "url": "https://wiki.example.com/",
                    "timezone": "Australia/Melbourne", "currency": "USD",
                    "addedAt": "2012-11-14T23:24:37+00:00"
                },
                { "siteToken": "GSN-354414-J", "name": "Example Shop" }
            ]
        })
    );
}

/// A page as the Now and Trends APIs give it.
fn page(path: &str, visitors: u32) -> Value {
    json!({
        "protocol": "https:", "slashes": true, "auth": null, "host": "wiki.example.com",
        "port": null, "hostname": "wiki.example.com", "hash": null, "search": null,
        "query": null, "pathname": path, "path": path,
        "href": format!("https://wiki.example.com{path}"), "visitors": visitors,
        "engagedTime": null, "title": "Example"
    })
}

#[test]
fn get_realtime_combines_the_sections_in_one_request() {
    let body = json!({
        "overview": { "visitors": 217, "active": 85 },
        "pages": { "cardinality": 224, "list": [page("/wiki/A", 4)] },
        "countries": { "list": [{ "key": "US", "value": 36 }], "cardinality": 40 }
    });
    let mut transport = answering(&[body]);
    let args = json!({ "sections": ["overview", "pages", "countries", "pages"], "limit": 2 });
    let answer = ok("getRealtime", &args, &mut transport);
    assert_eq!(path_of(&transport, 0), "now/v3/overview,pages,countries");
    assert_eq!(
        query_of(&transport, 0),
        vec![
            ("site_token".into(), SITE.into()),
            ("pages:limit".into(), "0,2".into()),
            ("countries:limit".into(), "0,2".into()),
        ]
    );
    assert_eq!(
        answer,
        json!({
            "siteToken": SITE,
            "overview": { "visitors": 217, "active": 85 },
            "pages": {
                "cardinality": 224,
                "list": [{
                    "path": "/wiki/A", "href": "https://wiki.example.com/wiki/A",
                    "visitors": 4, "title": "Example"
                }]
            },
            "countries": { "list": [{ "key": "US", "value": 36 }], "cardinality": 40 }
        })
    );
}

#[test]
fn get_realtime_defaults_and_visitors_mode() {
    let mut transport = answering(&[json!({})]);
    let answer = ok("getRealtime", &json!({}), &mut transport);
    assert_eq!(
        path_of(&transport, 0),
        "now/v3/overview,pages,sources,visitors"
    );
    assert_eq!(param(&transport, 0, "visitors:limit").unwrap(), "0,10");
    assert_eq!(answer, json!({ "siteToken": SITE }));

    let mut transport = answering(&[json!({ "list": [], "cardinality": 0 })]);
    let args = json!({ "sections": ["visitors"], "visitorsMode": "returning" });
    let answer = ok("getRealtime", &args, &mut transport);
    assert_eq!(path_of(&transport, 0), "now/v3/visitors");
    assert_eq!(
        param(&transport, 0, "visitors:visitorsMode").unwrap(),
        "returning"
    );
    assert_eq!(answer["visitors"], json!({ "list": [], "cardinality": 0 }));

    let every = [
        "overview",
        "pages",
        "sources",
        "visitors",
        "countries",
        "browsers",
        "platforms",
        "languages",
        "organisations",
        "campaigns",
        "engagement",
        "timeSeries",
    ];
    for (mode, name) in [("all", "all"), ("tagged", "tagged")] {
        let mut transport = answering(&[json!({})]);
        let args = json!({ "sections": every, "visitorsMode": mode });
        ok("getRealtime", &args, &mut transport);
        assert_eq!(
            path_of(&transport, 0),
            format!("now/v3/{}", every.join(","))
        );
        assert_eq!(param(&transport, 0, "visitors:visitorsMode").unwrap(), name);
        assert_eq!(query_of(&transport, 0).len(), 11);
    }
}

#[test]
fn get_realtime_refuses_what_it_cannot_ask() {
    refused(
        "getRealtime",
        &json!({ "sections": [] }),
        "sections is empty",
    );
    refused(
        "getRealtime",
        &json!({ "limit": 0 }),
        "limit must be from 1 to 100",
    );
    refused("getRealtime", &json!({ "limit": 101 }), "not 101");
    refused(
        "getRealtime",
        &json!({ "sections": ["pages"], "visitorsMode": "all" }),
        "visitorsMode needs the visitors section",
    );
    refused("getRealtime", &json!({ "sections": ["nope"] }), "nope");
}

/// A report as the Trends or Ecommerce API gives it.
fn report(dimension: &str, rows: &Value) -> Value {
    json!({
        "list": rows, "cardinality": 3, "dimension": dimension,
        "range": { "from": "2026-12-01T00:00:00+11:00", "to": "2026-12-02T23:59:59+11:00" },
        "interval": "day"
    })
}

/// The aggregate of a report.
fn aggregate() -> Value {
    report(
        "aggregate",
        &json!([{ "from": "2026-12-01T00:00:00+11:00", "to": "2026-12-01T23:59:59+11:00",
                  "metrics": { "visits": 71210, "pageviews": 107754 } }]),
    )
}

#[test]
fn get_trends_asks_the_timeline_and_dimensions_together_and_campaigns_alone() {
    let combined = json!({
        "aggregate": aggregate(),
        "page": report("page", &json!([page("/wiki/Main", 0)])),
        "sources": { "direct": { "metrics": {} }, "site": { "metrics": { "visits": 85 } } },
    });
    let campaign = report(
        "campaign_source",
        &json!([{ "campaign_source": "newsletter", "id": "newsletter", "metrics": { "visits": 9 } }]),
    );
    let mut transport = answering(&[combined, campaign]);
    let args = json!({
        "from": "2026-12-01", "to": "yesterday", "interval": "hour", "limit": 2, "offset": 4,
        "dimensions": ["pages", "campaignSources", "sources"]
    });
    let answer = ok("getTrends", &args, &mut transport);
    assert_eq!(path_of(&transport, 0), "trends/v2/aggregate,page,sources");
    assert_eq!(
        query_of(&transport, 0),
        vec![
            ("site_token".into(), SITE.into()),
            ("from".into(), "2026-12-01".into()),
            ("to".into(), "2026-12-18".into()),
            ("aggregate:interval".into(), "hour".into()),
            ("aggregate:limit".into(), "0,1000".into()),
            ("page:limit".into(), "4,2".into()),
            ("sources:limit".into(), "4,2".into()),
        ]
    );
    assert_eq!(path_of(&transport, 1), "trends/v2/campaign_source");
    assert_eq!(
        query_of(&transport, 1),
        vec![
            ("site_token".into(), SITE.into()),
            ("from".into(), "2026-12-01".into()),
            ("to".into(), "2026-12-18".into()),
            ("limit".into(), "4,2".into()),
        ]
    );
    assert_eq!(
        answer,
        json!({
            "siteToken": SITE,
            "range": { "from": "2026-12-01T00:00:00+11:00", "to": "2026-12-02T23:59:59+11:00" },
            "interval": "day",
            "timeline": [{ "from": "2026-12-01T00:00:00+11:00", "to": "2026-12-01T23:59:59+11:00",
                           "metrics": { "visits": 71210, "pageviews": 107754 } }],
            "dimensions": {
                "pages": {
                    "cardinality": 3,
                    "rows": [{ "path": "/wiki/Main", "href": "https://wiki.example.com/wiki/Main",
                               "visitors": 0, "title": "Example" }]
                },
                "campaignSources": {
                    "cardinality": 3,
                    "rows": [{ "campaign_source": "newsletter", "id": "newsletter",
                               "metrics": { "visits": 9 } }]
                },
                "sources": { "direct": { "metrics": {} }, "site": { "metrics": { "visits": 85 } } }
            }
        })
    );
}

#[test]
fn get_trends_defaults_and_every_dimension() {
    let mut transport = answering(&[json!({ "aggregate": aggregate() })]);
    let answer = ok("getTrends", &json!({}), &mut transport);
    assert_eq!(path_of(&transport, 0), "trends/v2/aggregate,page,sources");
    assert_eq!(param(&transport, 0, "aggregate:interval").unwrap(), "day");
    assert_eq!(param(&transport, 0, "page:limit").unwrap(), "0,10");
    assert_eq!(param(&transport, 0, "from"), None);
    assert_eq!(answer["dimensions"]["pages"], json!({ "rows": [] }));

    let mut transport = answering(&[aggregate()]);
    let args = json!({ "dimensions": [], "interval": "month" });
    let answer = ok("getTrends", &args, &mut transport);
    assert_eq!(path_of(&transport, 0), "trends/v2/aggregate");
    assert_eq!(param(&transport, 0, "aggregate:interval").unwrap(), "month");
    assert_eq!(answer["timeline"].as_array().unwrap().len(), 1);
    assert_eq!(answer["dimensions"], json!({}));

    let all = json!([
        "pages",
        "paths",
        "sources",
        "countries",
        "browsers",
        "os",
        "languages",
        "organisations",
        "screens",
        "events",
        "products",
        "categories",
        "transactions",
        "campaignSources",
        "campaignMediums",
        "campaignNames",
        "campaignContents",
        "campaignTerms"
    ]);
    let mut answers = vec![json!({})];
    answers.extend(std::iter::repeat_n(json!({}), 5));
    let mut transport = answering(&answers);
    let args = json!({ "dimensions": all, "sourceType": "organic" });
    let answer = ok("getTrends", &args, &mut transport);
    assert_eq!(
        path_of(&transport, 0),
        "trends/v2/aggregate,page,path1,sources,country,browser,os,language,organisation,\
         screenDimensions,event,product,category,transaction"
    );
    assert_eq!(
        param(&transport, 0, "sources:sourceType").unwrap(),
        "organic"
    );
    let alone: Vec<String> = (1..6).map(|n| path_of(&transport, n)).collect();
    assert_eq!(
        alone,
        [
            "trends/v2/campaign_source",
            "trends/v2/campaign_medium",
            "trends/v2/campaign_name",
            "trends/v2/campaign_content",
            "trends/v2/campaign_term",
        ]
    );
    assert_eq!(answer["dimensions"].as_object().unwrap().len(), 18);
    assert_eq!(answer["dimensions"]["screens"], json!({ "rows": [] }));
    assert_eq!(answer["dimensions"]["campaignTerms"], json!({}));
    assert!(answer.get("range").is_none());
}

#[test]
fn get_trends_source_types_and_hour_or_day() {
    for source_type in ["site", "social", "internal"] {
        let mut transport = answering(&[json!({})]);
        let args = json!({ "dimensions": ["sources", "sources"], "sourceType": source_type });
        ok("getTrends", &args, &mut transport);
        assert_eq!(
            param(&transport, 0, "sources:sourceType").unwrap(),
            source_type
        );
    }
    let mut transport = answering(&[json!({})]);
    ok("getTrends", &json!({ "interval": "day" }), &mut transport);
    assert_eq!(param(&transport, 0, "aggregate:interval").unwrap(), "day");
}

#[test]
fn get_ecommerce_ranks_the_shop_by_revenue() {
    let combined = json!({
        "aggregate": aggregate(),
        "product": report("product", &json!([{ "product": "Mug", "id": "Mug", "metrics": { "revenue": 12 } }])),
        "category": report("category", &json!([])),
    });
    let mut transport = answering(&[combined]);
    let answer = ok(
        "getEcommerce",
        &json!({ "from": "3daysAgo" }),
        &mut transport,
    );
    assert_eq!(
        path_of(&transport, 0),
        "ecommerce/v1/aggregate,product,category"
    );
    assert_eq!(param(&transport, 0, "from").unwrap(), "2026-12-16");
    assert_eq!(
        answer["dimensions"]["products"]["rows"],
        json!([{ "product": "Mug", "id": "Mug", "metrics": { "revenue": 12 } }])
    );
    assert_eq!(
        answer["dimensions"]["categories"],
        json!({ "rows": [], "cardinality": 3 })
    );

    let dims = json!([
        "transactions",
        "sources",
        "countries",
        "browsers",
        "os",
        "languages"
    ]);
    let mut transport = answering(&[json!({})]);
    ok(
        "getEcommerce",
        &json!({ "dimensions": dims }),
        &mut transport,
    );
    assert_eq!(
        path_of(&transport, 0),
        "ecommerce/v1/aggregate,transaction,sources,country,browser,os,language"
    );
}

#[test]
fn reports_refuse_what_they_cannot_ask() {
    refused(
        "getEcommerce",
        &json!({ "dimensions": ["pages"] }),
        "pages is not an ecommerce dimension",
    );
    refused(
        "getTrends",
        &json!({ "dimensions": ["pages"], "sourceType": "site" }),
        "sourceType needs the sources dimension",
    );
    refused(
        "getTrends",
        &json!({ "limit": 501 }),
        "limit must be from 1 to 500",
    );
    refused(
        "getTrends",
        &json!({ "from": "last week" }),
        "from \"last week\" is not a date",
    );
    refused(
        "getTrends",
        &json!({ "to": "-1d" }),
        "to \"-1d\" is not a date",
    );
    refused("getTrends", &json!({ "interval": "week" }), "week");
}

#[test]
fn analytics_stop_at_the_step_that_fails() {
    let none = FakeSettings::default();
    let one_site = json!([{ "site_token": SITE, "name": "Wiki" }]);
    fails_at_every_step("listSites", &json!({}), &[sites()], &settings());
    fails_at_every_step(
        "getRealtime",
        &json!({}),
        &[one_site.clone(), json!({})],
        &none,
    );
    let args = json!({ "dimensions": ["pages", "campaignTerms"] });
    fails_at_every_step("getTrends", &args, &[json!({}), json!({})], &settings());
    fails_at_every_step("getEcommerce", &json!({}), &[one_site, json!({})], &none);
}
