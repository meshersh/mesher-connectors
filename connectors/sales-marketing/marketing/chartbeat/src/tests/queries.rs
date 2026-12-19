// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use mesher_connectors_kit::fake::FakeTransport;
use serde_json::{Value, json};

use super::{
    Paused, answering, call, call_with, error_of, fails_at_every_step, ok, pairs_of, path_of,
    refused, settings, structured_of, upstream_of,
};

const ID: &str = "4ed64430-9049-469b-8eee-e38d265017dc";
const RECURRING: &str = "10d92ad1-b3ae-4304-9b00-9cebe8e7e88d";
const RUN: &str = "3a6a5258-f3b9-4257-b073-c56cd7e4d711";

fn status(status: &str) -> Value {
    json!({ "status": status, "metrics": ["page_views"], "host": "example.com", "query_id": ID })
}

fn query_rows() -> Value {
    json!({ "data": [
        { "path": "example.com/2026/12/15/news/budget-vote.html", "title": "The budget vote, explained",
          "page_views": 184220, "page_uniques": 151004, "page_avg_time": 52.3 },
        { "path": "example.com/2026/12/17/sports/final-score.html", "title": "Final score: 3-2",
          "page_views": 120871, "page_uniques": 99310, "page_avg_time": 38.9 }
    ] })
}

/// The worked example's request.
fn last_week() -> Value {
    json!({
        "host": "example.com", "start": "2026-12-12", "end": "2026-12-18",
        "metrics": ["page_views", "page_uniques", "page_avg_time"],
        "dimensions": ["path", "title"], "limit": 2, "timezone": "America/New_York"
    })
}

/// Runs `body` with `answers`: the answer, the transport and the pauses.
fn run(body: &Value, answers: &[Value]) -> (Value, FakeTransport, Vec<u64>) {
    let mut transport = answering(answers);
    let mut paused = Paused::default();
    let answer = call_with(
        "runHistoricalQuery",
        body,
        &mut transport,
        &settings(),
        &mut paused,
    );
    (
        structured_of(&answer.expect("an answer")),
        transport,
        paused.0,
    )
}

#[test]
fn a_query_is_submitted_waited_for_and_fetched() {
    let (answer, transport, pauses) = run(
        &last_week(),
        &[
            json!({ "query_id": ID }),
            status("submitted"),
            status("running"),
            status("running"),
            status("completed"),
            query_rows(),
        ],
    );
    assert_eq!(pauses, [3, 5, 10]);
    assert_eq!(
        answer,
        json!({
            "host": "example.com", "queryId": ID, "status": "completed", "waitedSeconds": 18,
            "rowCount": 2, "rows": query_rows()["data"]
        })
    );
    assert_eq!(
        path_of(&transport, 0),
        "https://api.chartbeat.com/query/v2/submit/page/"
    );
    assert_eq!(
        pairs_of(&transport, 0),
        [
            "host=example.com",
            "endpoint=page",
            "start=2026-12-12",
            "end=2026-12-18",
            "metrics=page_views,page_uniques,page_avg_time",
            "dimensions=path,title",
            "sort_column=page_views",
            "sort_order=desc",
            "limit=2",
            "tz=America/New_York"
        ]
    );
    assert_eq!(
        path_of(&transport, 1),
        "https://api.chartbeat.com/query/v2/status/"
    );
    assert_eq!(
        pairs_of(&transport, 1),
        [format!("query_id={ID}"), "host=example.com".to_owned()]
    );
    assert_eq!(
        path_of(&transport, 5),
        "https://api.chartbeat.com/query/v2/fetch/"
    );
    assert_eq!(
        pairs_of(&transport, 5),
        [
            format!("query_id={ID}"),
            "host=example.com".to_owned(),
            "format=json".to_owned()
        ]
    );
}

#[test]
fn a_slow_query_answers_its_id_when_time_runs_out() {
    let running = vec![status("running"); 9];
    let mut answers = vec![json!({ "query_id": ID })];
    answers.extend(running);
    let body = json!({ "metrics": ["page_views"], "dimensions": ["tz_day"] });
    let (answer, transport, pauses) = run(&body, &answers);
    assert_eq!(pauses, [3, 5, 10, 10, 10, 10, 10, 2]);
    assert_eq!(
        answer,
        json!({ "host": "example.com", "queryId": ID, "status": "running", "waitedSeconds": 60 })
    );
    assert_eq!(transport.sent.len(), 10);
    assert_eq!(
        pairs_of(&transport, 0),
        [
            "host=example.com",
            "endpoint=page",
            "start=2026-12-12",
            "end=2026-12-19",
            "metrics=page_views",
            "dimensions=tz_day",
            "sort_column=page_views",
            "sort_order=desc",
            "limit=100",
            "tz=UTC"
        ]
    );

    let (answer, _, pauses) = run(
        &json!({ "queryId": ID, "waitSeconds": 0 }),
        &[json!({ "query_id": ID })],
    );
    assert_eq!(pauses, Vec::<u64>::new());
    assert_eq!(answer["status"], "unknown");
}

#[test]
fn a_query_id_resumes_and_fetches_when_done() {
    for done in ["completed", "downloaded"] {
        let body = json!({ "queryId": ID, "host": "video@example.com", "waitSeconds": 240 });
        let (answer, transport, _) = run(&body, &[status(done), json!([{ "video_plays": 3 }])]);
        assert_eq!(answer["status"], done);
        assert_eq!(answer["rows"], json!([{ "video_plays": 3 }]));
        assert_eq!(answer["host"], "video@example.com");
        assert_eq!(transport.sent.len(), 2);
    }
    let mut transport = answering(&[status("deleted")]);
    let message = error_of(call(
        "runHistoricalQuery",
        &json!({ "queryId": ID }),
        &mut transport,
    ));
    assert_eq!(
        message,
        format!("Chartbeat deleted query {ID}: submit it again")
    );
}

#[test]
fn video_queries_filters_and_sorting() {
    let body = json!({
        "endpoint": "video",
        "metrics": ["video_plays"],
        "dimensions": ["video_title"],
        "filters": { "device": ["mobile", " tablet "], "video_path": "clip-1" },
        "sortColumn": "video_title",
        "sortOrder": "asc",
        "start": "yesterday",
        "end": "today"
    });
    let (_, transport, _) = run(
        &body,
        &[json!({ "query_id": ID }), status("completed"), json!({})],
    );
    assert_eq!(
        path_of(&transport, 0),
        "https://api.chartbeat.com/query/v2/submit/video/"
    );
    assert_eq!(
        pairs_of(&transport, 0),
        [
            "host=video@example.com",
            "endpoint=video",
            "start=2026-12-18",
            "end=2026-12-19",
            "metrics=video_plays",
            "dimensions=video_title",
            "sort_column=video_title",
            "sort_order=asc",
            "limit=100",
            "tz=UTC",
            "device=mobile,tablet",
            "video_path=clip-1"
        ]
    );
    assert_eq!(pairs_of(&transport, 1)[1], "host=video@example.com");

    let body = json!({
        "metrics": ["page_views"],
        "filters": { "publish_date": "match_query_range", "section": "news" },
        "sortOrder": "desc"
    });
    let (_, transport, _) = run(
        &body,
        &[json!({ "query_id": ID }), status("completed"), json!({})],
    );
    let pairs = pairs_of(&transport, 0);
    assert_eq!(
        pairs[pairs.len() - 2..],
        ["publish_date=match_query_range", "section=news"]
    );
}

#[test]
fn a_submit_without_an_id_is_unreadable() {
    let mut transport = answering(&[json!({ "status": "ok" })]);
    let message = upstream_of(call(
        "runHistoricalQuery",
        &json!({ "metrics": ["page_views"] }),
        &mut transport,
    ));
    assert_eq!(
        message,
        "Chartbeat sent a submitted query without a query_id"
    );
}

#[test]
fn historical_input_is_checked_first() {
    let tool = "runHistoricalQuery";
    for (body, said) in [
        (
            json!({ "metrics": ["page_views"], "waitSeconds": 241 }),
            "waitSeconds must be at most 240",
        ),
        (
            json!({ "queryId": ID, "metrics": ["page_views"] }),
            "give queryId alone",
        ),
        (
            json!({ "queryId": ID, "endpoint": "page" }),
            "give queryId alone",
        ),
        (json!({ "queryId": "a b" }), "is not a Chartbeat query ID"),
        (
            json!({}),
            "metrics is empty: name at least one of page_avg_scroll",
        ),
        (
            json!({ "metrics": ["video_plays"] }),
            "metric \"video_plays\" is not one of the page endpoint's",
        ),
        (
            json!({ "endpoint": "video", "metrics": [] }),
            "name at least one of video_avg_time",
        ),
        (
            json!({ "metrics": ["page_views"], "dimensions": ["video_title"] }),
            "dimension \"video_title\"",
        ),
        (
            json!({ "metrics": ["page_views"], "sortColumn": "title" }),
            "sortColumn \"title\" must be one",
        ),
        (
            json!({ "metrics": ["page_views"], "sortColumn": " " }),
            "sortColumn is empty",
        ),
        (
            json!({ "metrics": ["page_views"], "filters": { "host": "x" } }),
            "filter \"host\" is not one",
        ),
        (
            json!({ "metrics": ["page_views"], "filters": { "section": " " } }),
            "filters.section is empty",
        ),
        (
            json!({ "metrics": ["page_views"], "filters": { "section": [] } }),
            "must be text or a list",
        ),
        (
            json!({ "metrics": ["page_views"], "filters": { "section": 3 } }),
            "must be text or a list",
        ),
        (
            json!({ "metrics": ["page_views"], "filters": { "section": ["a", 1] } }),
            "filters.section must hold text",
        ),
        (
            json!({ "metrics": ["page_views"], "filters": { "section": ["a", ""] } }),
            "filters.section is empty",
        ),
        (
            json!({ "metrics": ["page_views"], "filters": { "publish_date": "2026-12-01" } }),
            "match_query_range",
        ),
        (
            json!({ "metrics": ["page_views"], "limit": 10001 }),
            "limit must be from 1 to 10000",
        ),
        (
            json!({ "metrics": ["page_views"], "timezone": "Mars Time" }),
            "not an Olson time zone",
        ),
        (
            json!({ "metrics": ["page_views"], "start": "last week" }),
            "start \"last week\" is not a day",
        ),
        (
            json!({ "metrics": ["page_views"], "start": "today", "end": "2daysAgo" }),
            "comes before start",
        ),
    ] {
        refused(tool, &body, said);
    }
}

#[test]
fn a_query_stops_where_chartbeat_does() {
    fails_at_every_step(
        "runHistoricalQuery",
        &last_week(),
        &[json!({ "query_id": ID }), status("completed"), query_rows()],
    );
}

fn recurring_list() -> Value {
    json!({
        "host": "example.com",
        "queries": [
            {
                "status": "active", "expiration_ts": 1_825_164_551, "row_limit": 100,
                "sort_column": ["page_views desc"], "date_range": "day", "host": "example.com",
                "query_timezone": "America/New_York", "filters": { "device": ["mobile"] },
                "interface": 0, "next_report_time": 1_797_742_800, "metrics": ["page_views", "page_views_quality"],
                "endpoint": "page", "user_id": "123456", "dimensions": ["section"],
                "allow_null": 0, "query_num": 42, "query_id": RECURRING,
                "query_submission_ts": 1_793_628_551, "query_name": "Daily sections",
                "email_addresses": []
            },
            { "query_id": "b-2", "next_report_time": null }
        ]
    })
}

#[test]
fn recurring_reports_are_listed_with_readable_names_and_times() {
    let mut transport = answering(&[recurring_list()]);
    let answer = ok("listRecurringReports", &json!({}), &mut transport);
    assert_eq!(
        answer,
        json!({ "host": "example.com", "count": 2, "reports": [
            {
                "queryId": RECURRING, "name": "Daily sections", "status": "active", "dateRange": "day",
                "endpoint": "page", "metrics": ["page_views", "page_views_quality"],
                "dimensions": ["section"], "filters": { "device": ["mobile"] },
                "sortColumn": ["page_views desc"], "rowLimit": 100, "timezone": "America/New_York",
                "emailAddresses": [], "nextReportTime": "2026-12-20T05:00:00Z",
                "submittedAt": "2026-11-02T14:09:11Z", "expiresAt": "2027-11-02T14:09:11Z"
            },
            { "queryId": "b-2", "nextReportTime": null }
        ] })
    );
    assert_eq!(
        path_of(&transport, 0),
        "https://dashapi.chartbeat.com/query/v2/recurring/list/"
    );
    assert_eq!(pairs_of(&transport, 0), ["host=example.com"]);

    let mut transport = answering(&[json!({ "host": "example.com" })]);
    let answer = ok(
        "listRecurringReports",
        &json!({ "host": "example.com" }),
        &mut transport,
    );
    assert_eq!(answer["count"], 0);
    fails_at_every_step("listRecurringReports", &json!({}), &[recurring_list()]);
}

fn runs() -> Value {
    json!({ "host": "example.com", "query_id": RECURRING, "runs": [
        { "run_id": "358a1352-8236-4435-ad53-278d0207af3d", "max_ts": 1_797_656_400 },
        { "run_id": RUN, "max_ts": 1_797_570_000 },
        { "run_id": "c-3" }
    ] })
}

fn recurring_rows() -> Value {
    json!({ "data": [
        { "section": "news", "page_views": 912455, "page_views_quality": 401230 },
        { "section": "sports", "page_views": 640190, "page_views_quality": 255108 }
    ] })
}

#[test]
fn a_recurring_report_reads_its_latest_run() {
    let ran = json!({ "status": "active", "host": "example.com", "query_id": RECURRING, "run_status": "completed" });
    let mut transport = answering(&[ran.clone(), runs(), recurring_rows()]);
    let body = json!({ "host": "example.com", "queryId": RECURRING });
    let answer = ok("getRecurringReport", &body, &mut transport);
    assert_eq!(
        answer,
        json!({
            "host": "example.com", "queryId": RECURRING, "status": "active", "runStatus": "completed",
            "runs": [
                { "runId": "358a1352-8236-4435-ad53-278d0207af3d", "through": "2026-12-19T05:00:00Z" },
                { "runId": RUN, "through": "2026-12-18T05:00:00Z" },
                { "runId": "c-3", "through": null }
            ],
            "rowCount": 2, "rows": recurring_rows()["data"]
        })
    );
    let paths: Vec<String> = (0..3).map(|n| path_of(&transport, n)).collect();
    assert_eq!(
        paths,
        [
            "https://api.chartbeat.com/query/v2/recurring/status/",
            "https://api.chartbeat.com/query/v2/recurring/runs/",
            "https://api.chartbeat.com/query/v2/recurring/fetch/"
        ]
    );
    assert_eq!(
        pairs_of(&transport, 2),
        [
            format!("query_id={RECURRING}"),
            "host=example.com".to_owned(),
            "format=json".to_owned()
        ]
    );
    fails_at_every_step(
        "getRecurringReport",
        &body,
        &[ran, runs(), recurring_rows()],
    );
}

#[test]
fn a_recurring_report_not_run_yet_has_no_rows() {
    let queued = json!({ "status": "active", "run_status": null });
    let mut transport = answering(&[queued, json!({})]);
    let body = json!({ "queryId": RECURRING });
    let answer = ok("getRecurringReport", &body, &mut transport);
    assert_eq!(
        answer,
        json!({ "host": "example.com", "queryId": RECURRING, "status": "active", "runStatus": null, "runs": [] })
    );
    assert_eq!(transport.sent.len(), 2);
}

#[test]
fn a_past_run_is_fetched_by_its_id() {
    let mut transport = answering(&[runs(), recurring_rows()]);
    let body = json!({ "queryId": RECURRING, "runId": RUN });
    let answer = ok("getRecurringReport", &body, &mut transport);
    assert_eq!(answer["runId"], RUN);
    assert_eq!(answer["rowCount"], 2);
    assert!(answer.get("status").is_none());
    assert_eq!(
        path_of(&transport, 1),
        "https://api.chartbeat.com/query/v2/fetch/"
    );
    assert_eq!(
        pairs_of(&transport, 1),
        [
            format!("query_id={RUN}"),
            "host=example.com".to_owned(),
            "format=json".to_owned()
        ]
    );
    fails_at_every_step("getRecurringReport", &body, &[runs(), recurring_rows()]);
    refused(
        "getRecurringReport",
        &json!({ "queryId": "" }),
        "queryId \"\" is not",
    );
    refused(
        "getRecurringReport",
        &json!({ "queryId": RECURRING, "runId": "x y" }),
        "runId \"x y\" is not",
    );
    refused("getRecurringReport", &json!({}), "missing field `queryId`");
}

#[test]
fn a_recurring_report_is_created() {
    let mut transport = answering(&[json!({ "query_id": RECURRING })]);
    let body = json!({
        "host": "example.com", "dateRange": "day",
        "metrics": ["page_views", "page_views_quality"], "dimensions": ["section"],
        "timezone": "America/New_York"
    });
    let answer = ok("createRecurringReport", &body, &mut transport);
    assert_eq!(
        answer,
        json!({ "host": "example.com", "queryId": RECURRING, "dateRange": "day", "endpoint": "page" })
    );
    assert_eq!(
        path_of(&transport, 0),
        "https://api.chartbeat.com/query/v2/recurring/submit/page/"
    );
    assert_eq!(
        pairs_of(&transport, 0),
        [
            "host=example.com",
            "endpoint=page",
            "date_range=day",
            "metrics=page_views,page_views_quality",
            "dimensions=section",
            "sort_column=page_views",
            "sort_order=desc",
            "limit=100",
            "tz=America/New_York"
        ]
    );
    fails_at_every_step(
        "createRecurringReport",
        &body,
        &[json!({ "query_id": RECURRING })],
    );
}

#[test]
fn a_recurring_report_takes_filters_emails_and_a_user() {
    for (range, name) in [("week", "week"), ("month", "month")] {
        let mut transport = answering(&[json!({ "query_id": RECURRING })]);
        let body = json!({
            "dateRange": range, "endpoint": "video", "metrics": ["video_loads"],
            "filters": { "device": "mobile" }, "emails": [" a@example.com ", "b@example.com"],
            "userId": 42
        });
        let answer = ok("createRecurringReport", &body, &mut transport);
        assert_eq!(answer["host"], "video@example.com");
        assert_eq!(answer["dateRange"], name);
        assert_eq!(answer["endpoint"], "video");
        let pairs = pairs_of(&transport, 0);
        assert_eq!(pairs[2], format!("date_range={name}"));
        assert_eq!(
            pairs[pairs.len() - 3..],
            [
                "device=mobile",
                "email=a@example.com,b@example.com",
                "user_id=42"
            ]
        );
    }
    let mut transport = answering(&[json!({})]);
    let body = json!({ "dateRange": "day", "metrics": ["page_views"] });
    let message = upstream_of(call("createRecurringReport", &body, &mut transport));
    assert!(message.contains("without a query_id"), "{message}");

    let tool = "createRecurringReport";
    refused(
        tool,
        &json!({ "dateRange": "day", "metrics": [] }),
        "metrics is empty",
    );
    refused(
        tool,
        &json!({ "dateRange": "day", "metrics": ["page_views"], "emails": ["nobody"] }),
        "\"nobody\" is not an email",
    );
    refused(
        tool,
        &json!({ "dateRange": "day", "metrics": ["page_views"], "emails": ["a@b.c, d@e.f"] }),
        "is not an email",
    );
    refused(
        tool,
        &json!({ "dateRange": "day", "metrics": ["page_views"], "userId": 0 }),
        "userId must be at least 1",
    );
    refused(
        tool,
        &json!({ "metrics": ["page_views"] }),
        "missing field `dateRange`",
    );
    refused(
        tool,
        &json!({ "dateRange": "year", "metrics": ["page_views"] }),
        "unknown variant",
    );
}

#[test]
fn a_recurring_report_is_cancelled() {
    let mut transport = answering(&[json!({ "host": "example.com", "query_id": RECURRING })]);
    let body = json!({ "queryId": RECURRING });
    let answer = ok("cancelRecurringReport", &body, &mut transport);
    assert_eq!(
        answer,
        json!({ "host": "example.com", "queryId": RECURRING, "cancelled": true })
    );
    assert_eq!(
        path_of(&transport, 0),
        "https://api.chartbeat.com/query/v2/recurring/cancel/"
    );
    assert_eq!(
        pairs_of(&transport, 0),
        [
            format!("query_id={RECURRING}"),
            "host=example.com".to_owned()
        ]
    );
    fails_at_every_step("cancelRecurringReport", &body, &[json!({})]);
    refused(
        "cancelRecurringReport",
        &json!({ "queryId": "!" }),
        "is not a Chartbeat query ID",
    );
}
