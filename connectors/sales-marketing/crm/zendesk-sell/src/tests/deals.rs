// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use mesher_connectors_kit::fake::FakeTransport;
use mesher_sdk::http::Method;
use serde_json::{Value, json};

use super::account::{pipelines, stages};
use super::records::deal;
use super::{API, answering, call, error_of, invalid_of, list_of, ok, one_of, urls};

fn stage(id: u64) -> Value {
    stages().into_iter().find(|s| s["id"] == id).unwrap()
}

fn of_pipeline(id: u64) -> Vec<Value> {
    stages()
        .into_iter()
        .filter(|s| s["pipeline_id"] == id)
        .collect()
}

fn summary(id: u64) -> Value {
    let s = stage(id);
    let mut out = json!({ "id": id, "name": s["name"], "category": s["category"], "pipelineId": s["pipeline_id"], "position": s["position"], "active": s["active"] });
    if let Some(likelihood) = s.get("likelihood").filter(|l| !l.is_null()) {
        out["likelihood"] = likelihood.clone();
    }
    out
}

#[test]
fn moves_a_deal_to_a_stage_of_its_pipeline_by_name() {
    let moved = json!({ "id": 9001, "stage_id": 35 });
    let mut transport = answering(&[
        one_of(&deal()),
        list_of(&[stage(32)], false),
        list_of(&of_pipeline(1), false),
        one_of(&moved),
    ]);
    let answer = ok(
        "moveDeal",
        &json!({ "dealId": 9001, "stage": " won " }),
        &mut transport,
    );
    assert_eq!(
        urls(&transport),
        [
            format!("{API}/deals/9001"),
            format!("{API}/stages?ids=32"),
            format!("{API}/stages?pipeline_id=1&per_page=100&page=1"),
            format!("{API}/deals/9001"),
        ]
    );
    assert_eq!(transport.sent[3].method, Method::Put);
    assert_eq!(
        transport.body(3),
        json!({ "data": { "stage_id": 35 }, "meta": { "type": "deal" } })
    );
    assert_eq!(
        answer,
        json!({ "moved": true, "deal": moved, "from": summary(32), "to": summary(35) })
    );
}

#[test]
fn moves_a_deal_to_lost_by_category_with_a_loss_reason() {
    let reasons = [
        json!({ "id": 71, "name": "Price" }),
        json!({ "id": 72, "name": "Timing" }),
    ];
    let mut transport = answering(&[
        one_of(&deal()),
        list_of(&[stage(32)], false),
        list_of(&of_pipeline(1), false),
        list_of(&reasons, false),
        one_of(&deal()),
    ]);
    let body = json!({ "dealId": 9001, "stage": "LOST", "lossReason": "price" });
    let answer = ok("moveDeal", &body, &mut transport);
    assert_eq!(
        transport.sent[3].url,
        format!("{API}/loss_reasons?per_page=100&page=1")
    );
    assert_eq!(
        transport.body(4)["data"],
        json!({ "stage_id": 36, "loss_reason_id": 71 })
    );
    assert_eq!(answer["lossReason"], json!({ "id": 71, "name": "Price" }));

    let mut transport = answering(&[
        one_of(&deal()),
        list_of(&[stage(32)], false),
        list_of(&of_pipeline(1), false),
        one_of(&deal()),
    ]);
    let body = json!({ "dealId": 9001, "stage": "Lost", "lossReason": "72" });
    let answer = ok("moveDeal", &body, &mut transport);
    assert_eq!(
        transport.body(3)["data"],
        json!({ "stage_id": 36, "loss_reason_id": 72 })
    );
    assert_eq!(answer["lossReason"], json!({ "id": 72 }));
}

#[test]
fn a_loss_reason_must_exist_and_fit_a_lost_stage() {
    let mut transport = answering(&[
        one_of(&deal()),
        list_of(&[stage(32)], false),
        list_of(&of_pipeline(1), false),
        list_of(&[json!({ "id": 71, "name": "Price" })], false),
    ]);
    let body = json!({ "dealId": 9001, "stage": "Lost", "lossReason": "Weather" });
    assert_eq!(
        error_of(call("moveDeal", &body, &mut transport)),
        "no loss reason is named \"Weather\"; there are \"Price\""
    );

    let mut transport = answering(&[
        one_of(&deal()),
        list_of(&[stage(32)], false),
        list_of(&of_pipeline(1), false),
    ]);
    let body = json!({ "dealId": 9001, "stage": "Won", "lossReason": "Price" });
    assert_eq!(
        invalid_of(call("moveDeal", &body, &mut transport)),
        "lossReason is for a lost stage; \"Won\" is a won stage"
    );

    let mut transport = FakeTransport::default();
    let body = json!({ "dealId": 9001, "stage": "Lost", "lossReason": " " });
    assert_eq!(
        invalid_of(call("moveDeal", &body, &mut transport)),
        "lossReason is empty: give a loss reason's name or id"
    );
    assert_eq!(transport.sent.len(), 0);
}

#[test]
fn a_deal_already_in_the_stage_is_left_as_it_is() {
    let mut transport = answering(&[
        one_of(&deal()),
        list_of(&[stage(32)], false),
        list_of(&[stage(32)], false),
    ]);
    let answer = ok(
        "moveDeal",
        &json!({ "dealId": 9001, "stage": "32" }),
        &mut transport,
    );
    assert_eq!(transport.sent.len(), 3);
    assert_eq!(transport.sent[2].url, format!("{API}/stages?ids=32"));
    assert_eq!(
        answer,
        json!({ "moved": false, "deal": deal(), "from": summary(32), "to": summary(32) })
    );
}

#[test]
fn a_stage_id_that_does_not_exist_is_a_tool_error() {
    let mut transport = answering(&[
        one_of(&deal()),
        list_of(&[stage(32)], false),
        list_of(&[], false),
    ]);
    assert_eq!(
        error_of(call(
            "moveDeal",
            &json!({ "dealId": 9001, "stage": "999" }),
            &mut transport
        )),
        "no stage has the id 999"
    );
}

#[test]
fn moves_a_deal_into_another_pipeline() {
    let mut transport = answering(&[
        one_of(&deal()),
        list_of(&[stage(32)], false),
        list_of(&pipelines(), false),
        list_of(&of_pipeline(2), false),
        one_of(&deal()),
    ]);
    let body = json!({ "dealId": 9001, "stage": "Won", "pipeline": "Renewals" });
    let answer = ok("moveDeal", &body, &mut transport);
    assert_eq!(
        transport.sent[2].url,
        format!("{API}/pipelines?per_page=100&page=1")
    );
    assert_eq!(
        transport.sent[3].url,
        format!("{API}/stages?pipeline_id=2&per_page=100&page=1")
    );
    assert_eq!(answer["to"]["id"], json!(45));

    let mut transport = answering(&[
        one_of(&deal()),
        list_of(&[stage(32)], false),
        list_of(&of_pipeline(2), false),
        one_of(&deal()),
    ]);
    let body = json!({ "dealId": 9001, "stage": "won", "pipeline": "2" });
    ok("moveDeal", &body, &mut transport);
    assert_eq!(
        transport.sent[2].url,
        format!("{API}/stages?pipeline_id=2&per_page=100&page=1")
    );
}

#[test]
fn an_unknown_pipeline_or_stage_lists_what_there_is() {
    for pipeline in ["Nope", " "] {
        let mut transport = answering(&[
            one_of(&deal()),
            list_of(&[stage(32)], false),
            list_of(&pipelines(), false),
        ]);
        let body = json!({ "dealId": 9001, "stage": "Won", "pipeline": pipeline });
        assert_eq!(
            error_of(call("moveDeal", &body, &mut transport)),
            format!(
                "no pipeline is named {:?}; there are \"Sales Pipeline\", \"Renewals\"",
                pipeline.trim()
            )
        );
    }
    let mut transport = answering(&[
        one_of(&deal()),
        list_of(&[stage(32)], false),
        list_of(&of_pipeline(2), false),
    ]);
    assert_eq!(
        error_of(call(
            "moveDeal",
            &json!({ "dealId": 9001, "stage": "Closure" }),
            &mut transport
        )),
        "no stage in pipeline 1 is named \"Closure\"; there are \"Won\""
    );
    let mut transport = answering(&[
        one_of(&json!({ "id": 9001 })),
        list_of(&of_pipeline(2), false),
    ]);
    assert_eq!(
        error_of(call(
            "moveDeal",
            &json!({ "dealId": 9001, "stage": "Closure" }),
            &mut transport
        )),
        "no stage is named \"Closure\"; there are \"Won\""
    );
    let mut transport = answering(&[one_of(&deal()), list_of(&[stage(32)], false)]);
    assert_eq!(
        invalid_of(call(
            "moveDeal",
            &json!({ "dealId": 9001, "stage": " " }),
            &mut transport
        )),
        "stage is empty: give a stage's name, category or id"
    );
}

#[test]
fn a_deal_whose_stage_is_unknown_is_moved_by_a_name_unique_across_pipelines() {
    let mut transport = answering(&[
        one_of(&json!({ "id": 9001, "stage_id": 99 })),
        list_of(&[], false),
        list_of(&stages(), false),
    ]);
    assert_eq!(
        error_of(call(
            "moveDeal",
            &json!({ "dealId": 9001, "stage": "won" }),
            &mut transport
        )),
        "2 stages are named \"won\" (35 in pipeline 1, 45 in pipeline 2): name the pipeline"
    );
    assert_eq!(
        transport.sent[2].url,
        format!("{API}/stages?per_page=100&page=1")
    );

    let mut transport = answering(&[
        one_of(&json!({ "id": 9001, "stage_id": 99 })),
        list_of(&[], false),
        list_of(&stages(), false),
        one_of(&deal()),
    ]);
    let answer = ok(
        "moveDeal",
        &json!({ "dealId": 9001, "stage": "Qualified" }),
        &mut transport,
    );
    assert_eq!(answer["from"], Value::Null);
    assert_eq!(answer["moved"], json!(true));
}

#[test]
fn a_refusal_at_any_step_stops_move_deal() {
    use super::fails_at_every_step;
    fails_at_every_step(
        "moveDeal",
        &json!({ "dealId": 9001, "stage": "Lost", "pipeline": "Sales Pipeline", "lossReason": "Price" }),
        &[
            one_of(&deal()),
            list_of(&[stage(32)], false),
            list_of(&pipelines(), false),
            list_of(&of_pipeline(1), false),
            list_of(&[json!({ "id": 71, "name": "Price" })], false),
            one_of(&deal()),
        ],
    );
    fails_at_every_step(
        "moveDeal",
        &json!({ "dealId": 9001, "stage": "36" }),
        &[
            one_of(&deal()),
            list_of(&[stage(32)], false),
            list_of(&[stage(36)], false),
            one_of(&deal()),
        ],
    );
}
