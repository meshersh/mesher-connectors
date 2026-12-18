// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use mesher_connectors_kit::fake::FakeTransport;
use serde_json::json;

use super::{call, invalid_of, structured_of};

const Q: &str = "SELECT campaign.id FROM campaign";

#[test]
fn follows_pages_and_returns_the_rows_as_the_api_sends_them() {
    let first = r#"{"results":[{"campaign":{"resourceName":"customers/1234567890/campaigns/1","id":"1"}}],
        "nextPageToken":"p2","fieldMask":"campaign.id","totalResultsCount":"2"}"#;
    let second = r#"{"results":[{"campaign":{"resourceName":"customers/1234567890/campaigns/2","id":"2"}}],
        "summaryRow":{"metrics":{"clicks":"9"}},"nextPageToken":""}"#;
    let mut transport = FakeTransport::answering([(200, first), (200, second)]);
    let body = json!({ "query": format!("  {Q} "), "returnTotalResultsCount": true, "returnSummaryRow": true });
    let answer = call("query", &body, &mut transport).unwrap();

    assert_eq!(
        transport.body(0),
        json!({ "query": Q, "searchSettings": { "returnTotalResultsCount": true, "returnSummaryRow": true } })
    );
    assert_eq!(
        transport.body(1),
        json!({ "query": Q, "pageToken": "p2", "searchSettings": { "returnTotalResultsCount": true, "returnSummaryRow": true } })
    );
    assert_eq!(
        structured_of(&answer),
        json!({
            "customerId": "1234567890",
            "rows": [
                { "campaign": { "resourceName": "customers/1234567890/campaigns/1", "id": "1" } },
                { "campaign": { "resourceName": "customers/1234567890/campaigns/2", "id": "2" } }
            ],
            "rowCount": 2,
            "fieldMask": "campaign.id",
            "truncated": false,
            "totalResultsCount": 2,
            "summaryRow": { "metrics": { "clicks": "9" } }
        })
    );
}

#[test]
fn stops_at_max_rows() {
    let full = r#"{"results":[{"a":1},{"a":2},{"a":3}]}"#;
    let more = r#"{"results":[{"a":1}],"nextPageToken":"p2"}"#;
    let mut transport = FakeTransport::answering([(200, full), (200, more)]);
    let answer = call(
        "query",
        &json!({ "query": Q, "maxRows": 2 }),
        &mut transport,
    )
    .unwrap();
    let answer = structured_of(&answer);
    assert_eq!(answer["rows"], json!([{ "a": 1 }, { "a": 2 }]));
    assert_eq!(answer["truncated"], true);

    let answer = call(
        "query",
        &json!({ "query": Q, "maxRows": 1 }),
        &mut transport,
    )
    .unwrap();
    assert_eq!(structured_of(&answer)["truncated"], true);
    assert_eq!(transport.sent.len(), 2, "no page past maxRows is fetched");
}

#[test]
fn an_empty_query_or_a_bad_row_limit_is_refused() {
    let mut transport = FakeTransport::default();
    assert!(
        invalid_of(call("query", &json!({ "query": " " }), &mut transport))
            .starts_with("query is empty")
    );
    assert_eq!(
        invalid_of(call(
            "query",
            &json!({ "query": Q, "maxRows": 0 }),
            &mut transport
        )),
        "maxRows must be 1 to 50000"
    );
    assert!(
        invalid_of(call(
            "query",
            &json!({ "query": Q, "pageSize": 5 }),
            &mut transport
        ))
        .contains("unknown field")
    );
}
