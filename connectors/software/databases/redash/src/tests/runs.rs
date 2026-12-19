// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use super::*;

/// A job answer.
fn job(id: &str, status: u8, error: &Value) -> Value {
    json!({ "job": { "id": id, "status": status, "error": error, "result": null, "query_result_id": null } })
}

/// A saved query with these parameter definitions.
fn query_with(parameters: &Value) -> Value {
    json!({ "id": 12, "name": "Revenue", "options": { "parameters": parameters } })
}

#[test]
fn a_run_waits_with_growing_pauses_then_answers_its_job() {
    let mut answers = vec![job("j1", 1, &json!(""))];
    answers.extend((0..8).map(|_| job("j1", 2, &json!(""))));
    let mut transport = answering(&answers);
    let mut pause = Paused::default();
    let body = json!({ "dataSourceId": 1, "sql": "select 1", "waitSeconds": 20, "parameters": { "a": 1 } });
    let answer = structured_of(
        &call_with("runQuery", &body, &mut transport, &settings(), &mut pause).unwrap(),
    );
    assert_eq!(pause.0, [1, 1, 2, 3, 5, 5, 3]);
    assert_eq!(
        answer,
        json!({ "status": "running", "dataSourceId": 1, "jobId": "j1", "waitedSeconds": 20 })
    );
    assert_eq!(transport.body(0)["parameters"], json!({ "a": 1 }));
    assert_eq!(line_of(&transport, 1), "GET api/jobs/j1");
}

#[test]
fn a_run_that_fails_or_is_cancelled_quotes_why() {
    for (error, status, said) in [
        (
            json!("column \"nope\" does not exist"),
            4,
            "column \"nope\" does not exist",
        ),
        (json!("  "), 4, "the run failed or was cancelled"),
        (json!(null), 5, "the run failed or was cancelled"),
        (
            json!({ "code": 2, "message": "Error retrieving schema", "details": "timeout" }),
            4,
            "Error retrieving schema: timeout",
        ),
    ] {
        let mut transport = answering(&[job("j1", 1, &json!("")), job("j1", status, &error)]);
        let text = error_of(call(
            "runQuery",
            &json!({ "dataSourceId": 1, "sql": "select nope" }),
            &mut transport,
        ));
        assert_eq!(text, format!("Redash could not run the query: {said}"));
    }
    let mut transport = answering(&[json!({ "nothing": true })]);
    let message = upstream_of(call(
        "runQuery",
        &json!({ "dataSourceId": 1, "sql": "select 1" }),
        &mut transport,
    ));
    assert!(message.contains("neither a result nor a job"), "{message}");
}

#[test]
fn a_saved_query_runs_with_its_saved_values_unless_given() {
    let definitions = json!([
        { "name": "since", "type": "date", "value": "2026-12-01" },
        { "name": "region", "type": "enum", "value": null },
        { "name": "limit", "type": "number" },
        { "title": "no name" }
    ]);
    let cached = json!({ "query_result": { "id": 9, "data": { "columns": [], "rows": [] } } });
    let mut transport = answering(&[query_with(&definitions), cached.clone()]);
    let answer = ok(
        "runQuery",
        &json!({ "queryId": 12, "parameters": { "region": "EU" } }),
        &mut transport,
    );
    assert_eq!(
        answer["parameters"],
        json!({ "since": "2026-12-01", "region": "EU" })
    );
    let mut transport = answering(&[json!({ "id": 12, "options": {} }), cached.clone()]);
    let answer = ok(
        "runQuery",
        &json!({ "queryId": 12, "parameters": { "anything": 1 } }),
        &mut transport,
    );
    assert_eq!(answer["parameters"], json!({ "anything": 1 }));
    let mut transport = answering(&[json!({ "id": 12, "name": "Plain" }), cached]);
    let answer = ok("runQuery", &json!({ "queryId": 12 }), &mut transport);
    assert_eq!(answer.get("parameters"), None);
    assert_eq!(transport.body(1), json!({ "parameters": {}, "max_age": 0 }));
    for (parameters, given, said) in [
        (
            json!([{ "name": "since" }]),
            json!({ "sinse": "x" }),
            "has no parameter sinse: its parameters are since",
        ),
        (
            json!([{ "name": "since", "value": "d_last_7_days" }]),
            json!({}),
            "dynamic date",
        ),
    ] {
        let mut transport = answering(&[query_with(&parameters)]);
        let message = invalid_of(call(
            "runQuery",
            &json!({ "queryId": 12, "parameters": given }),
            &mut transport,
        ));
        assert!(message.contains(said), "{message}");
        assert_eq!(transport.sent.len(), 1);
    }
}

/// A dashboard whose widgets' runs end every way they can.
fn busy_dashboard() -> Value {
    let viz = |id: u64, query: Value, mappings: Value| {
        json!({ "id": id, "options": { "position": { "col": 0, "row": id }, "parameterMappings": mappings },
                "visualization": { "id": id, "type": "TABLE", "name": "Table", "query": query } })
    };
    let fixed = json!({ "since": { "type": "static-value", "value": "2026-12-10" } });
    let since = json!([{ "name": "since", "value": "2026-12-01" }]);
    json!({ "id": 3, "slug": "s", "widgets": [
        viz(1, query_with(&since), fixed.clone()),
        viz(2, query_with(&since), fixed),
        viz(3, query_with(&json!([{ "name": "since", "value": "d_yesterday" }])), json!({})),
        viz(4, json!({ "id": 14, "options": {} }), json!({ "x": { "type": "static-value", "value": null } })),
        viz(5, json!({ "id": 15, "options": {} }), json!({})),
        viz(6, json!({ "id": 16, "options": {} }), json!({})),
        { "id": 7, "restricted": true, "options": { "position": { "row": 7 } } },
    ] })
}

#[test]
fn a_dashboards_widgets_carry_their_rows_errors_or_jobs() {
    let refused = r#"{"job": {"status": 4, "error": "You do not have permission to run queries with this data source."}}"#;
    let mut transport = FakeTransport::new([
        Ok(response(200, &busy_dashboard().to_string())),
        Ok(response(200, &job("a", 1, &json!("")).to_string())),
        Ok(response(403, refused)),
        Ok(response(200, &job("c", 2, &json!("")).to_string())),
        Ok(response(200, &job("d", 1, &json!("")).to_string())),
        Ok(response(
            200,
            &job("a", 4, &json!("division by zero")).to_string(),
        )),
    ]);
    let mut pause = Paused::default();
    let body = json!({ "dashboard": "3", "rows": 2, "waitSeconds": 1 });
    let answer = structured_of(
        &call_with(
            "getDashboard",
            &body,
            &mut transport,
            &settings(),
            &mut pause,
        )
        .unwrap(),
    );
    let widgets = answer["widgets"].as_array().unwrap();
    assert_eq!(widgets[0]["error"], "the run failed: division by zero");
    assert_eq!(widgets[1]["error"], widgets[0]["error"]);
    assert!(
        widgets[2]["error"]
            .as_str()
            .unwrap()
            .contains("dynamic date")
    );
    assert!(
        widgets[3]["error"]
            .as_str()
            .unwrap()
            .starts_with("Redash answered 403: You do not have permission")
    );
    assert_eq!(
        widgets[4]["pending"],
        json!({ "status": "running", "jobId": "c", "waitedSeconds": 1 })
    );
    assert_eq!(widgets[5]["pending"]["status"], "queued");
    assert_eq!(widgets[6]["type"], "restricted");
    assert_eq!(
        transport.body(1)["parameters"],
        json!({ "since": "2026-12-10" })
    );
    assert_eq!(transport.sent.len(), 6);
    assert_eq!(pause.0, [1]);
}

#[test]
fn a_sources_tables_come_from_redash_its_job_or_its_error() {
    let sources = json!([{ "id": 1, "name": "Shop", "paused": false, "view_only": false }]);
    let tables = json!([
        { "name": "orders", "columns": ["id", "amount"] },
        { "name": "users", "columns": [{ "name": "id" }, { "name": "email", "type": "text" }] },
        { "name": "events", "columns": [{ "name": "order_ref" }] },
        { "name": 7 }
    ]);
    let mut transport = answering(&[sources.clone(), json!({ "schema": tables })]);
    let body = json!({ "dataSourceId": 1, "search": "ORDER", "maxTables": 1 });
    let answer = ok("listDataSources", &body, &mut transport);
    assert_eq!(
        answer["schema"],
        json!({ "dataSourceId": 1, "tableCount": 4, "matched": 2, "truncated": true,
                "tables": [{ "name": "orders", "columns": ["id", "amount"] }] })
    );
    let mut transport = answering(&[sources.clone(), json!({ "schema": tables })]);
    let body = json!({ "dataSourceId": 1, "search": "email" });
    let answer = ok("listDataSources", &body, &mut transport);
    assert_eq!(
        answer["schema"]["tables"][0]["columns"],
        json!(["id", "email (text)"])
    );
    let unsupported =
        json!({ "code": 1, "message": "Data source type does not support retrieving schema" });
    for (answers, expected) in [
        (
            vec![job("s", 1, &json!("")), job("s", 4, &unsupported)],
            json!({ "dataSourceId": 1, "error": "Data source type does not support retrieving schema" }),
        ),
        (
            vec![job("s", 1, &json!(""))],
            json!({ "dataSourceId": 1, "status": "queued", "jobId": "s", "waitedSeconds": 0 }),
        ),
        (
            vec![json!({ "error": { "code": 1, "message": "Not supported" } })],
            json!({ "dataSourceId": 1, "error": "Not supported" }),
        ),
        (
            vec![json!({ "error": "odd" })],
            json!({ "dataSourceId": 1, "error": "\"odd\"" }),
        ),
    ] {
        let mut all = vec![sources.clone()];
        all.extend(answers);
        let mut transport = answering(&all);
        let body = json!({ "dataSourceId": 1, "waitSeconds": if expected["status"].is_null() { 5 } else { 0 } });
        let answer = ok("listDataSources", &body, &mut transport);
        assert_eq!(answer["schema"], expected);
    }
}

#[test]
fn refusals_quote_redash_and_say_what_to_do() {
    for (status, body, said) in [
        (
            404,
            r#"{"message": "Couldn't find resource. Please login and try again."}"#,
            "Redash answered 404: Couldn't find resource. Please login and try again. The API key \
             was refused",
        ),
        (
            400,
            r#"{"job": {"status": 4, "error": "Missing parameter value for: since"}}"#,
            "Redash answered 400: Missing parameter value for: since",
        ),
        (
            401,
            r#"{"job": {"status": 4, "error": ""}}"#,
            "Redash answered 401: {\"job\"",
        ),
        (
            502,
            "<html><body>Bad gateway</body></html>",
            "Redash answered 502 with a web page, not its API",
        ),
        (
            503,
            "upstream connect error",
            "Redash answered 503: upstream connect error",
        ),
        (500, "", "Redash answered 500"),
    ] {
        let mut transport = FakeTransport::answering([(status, body)]);
        let text = error_of(call("listAlerts", &json!({}), &mut transport));
        assert!(text.starts_with(said), "{status}: {text}");
    }
    let mut transport = FakeTransport::answering([(200, "<!doctype html><title>Redash</title>")]);
    let message = upstream_of(call("listAlerts", &json!({}), &mut transport));
    assert!(message.contains("not JSON (<!doctype html>"), "{message}");
    assert_eq!(transport.header(0, "authorization"), None);
    assert_eq!(transport.header(0, "user-agent"), Some(USER_AGENT));
    let unreadable = ToolResponse {
        content: "not json".into(),
        structured: None,
        is_error: true,
    };
    assert_eq!(text_of(&unreadable), "");
}
