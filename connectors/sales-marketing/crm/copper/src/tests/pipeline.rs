// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use serde_json::json;

use super::*;

fn opportunity() -> Value {
    json!({
        "id": 4956209,
        "name": "Acme - 50 seats",
        "pipeline_id": 213214,
        "pipeline_stage_id": 987792,
        "status": "Open",
        "loss_reason_id": null
    })
}

fn pipelines() -> Value {
    json!([
        { "id": 213214, "name": "Sales", "stages": [
            { "id": 987790, "name": "Qualified" },
            { "id": 987792, "name": "Presentation" },
            { "id": 987793, "name": "Contract Sent" },
            { "id": 987794, "name": "Negotiation" }
        ] },
        { "id": 213215, "name": "Renewals", "stages": [
            { "id": 987800, "name": "Upcoming" },
            { "id": 987801, "name": "Negotiation" }
        ] },
        { "id": 213216, "name": "Empty", "stages": [] },
        { "id": 213217, "name": "Odd" }
    ])
}

fn moved(changes: &Value) -> String {
    let mut out = opportunity();
    for (key, value) in changes.as_object().unwrap() {
        out[key] = value.clone();
    }
    out.to_string()
}

#[test]
fn moves_to_a_stage_by_name_in_its_own_pipeline() {
    let mut transport = answering(&[
        opportunity().to_string(),
        pipelines().to_string(),
        moved(&json!({ "pipeline_stage_id": 987793 })),
    ]);
    let body = json!({ "id": 4956209, "stage": "contract sent" });
    let answer = ok("moveOpportunity", &body, &mut transport);
    assert_eq!(
        sent(&transport),
        [
            "GET /opportunities/4956209",
            "GET /pipelines",
            "PUT /opportunities/4956209"
        ]
    );
    assert_eq!(transport.body(2), json!({ "pipeline_stage_id": 987793 }));
    assert_eq!(answer["moved"], true);
    assert_eq!(
        answer["from"],
        json!({ "pipelineId": 213214, "stageId": 987792, "status": "Open" })
    );
    assert_eq!(
        answer["to"],
        json!({ "pipelineId": 213214, "stageId": 987793, "status": "Open", "pipeline": "Sales", "stage": "Contract Sent" })
    );
    assert_eq!(answer["opportunity"]["pipeline_stage_id"], 987793);
}

#[test]
fn moves_to_another_pipeline_its_first_stage_or_a_named_one() {
    let mut transport = answering(&[
        opportunity().to_string(),
        pipelines().to_string(),
        moved(&json!({ "pipeline_id": 213215, "pipeline_stage_id": 987800 })),
    ]);
    let answer = ok(
        "moveOpportunity",
        &json!({ "id": 4956209, "pipeline": "Renewals" }),
        &mut transport,
    );
    assert_eq!(
        transport.body(2),
        json!({ "pipeline_id": 213215, "pipeline_stage_id": 987800 })
    );
    assert_eq!(answer["to"]["stage"], "Upcoming");

    let mut transport = answering(&[
        opportunity().to_string(),
        pipelines().to_string(),
        moved(&json!({ "pipeline_id": 213215, "pipeline_stage_id": 987801 })),
    ]);
    let body = json!({ "id": 4956209, "pipeline": 213215, "stage": "Negotiation" });
    ok("moveOpportunity", &body, &mut transport);
    assert_eq!(
        transport.body(2),
        json!({ "pipeline_id": 213215, "pipeline_stage_id": 987801 })
    );
}

#[test]
fn naming_its_own_pipeline_keeps_its_stage() {
    let mut transport = answering(&[opportunity().to_string(), pipelines().to_string()]);
    let answer = ok(
        "moveOpportunity",
        &json!({ "id": 4956209, "pipeline": "Sales" }),
        &mut transport,
    );
    assert_eq!(answer["moved"], false);
    assert_eq!(answer["to"]["stage"], "Presentation");
    assert_eq!(transport.sent.len(), 2);
    // A stage its pipeline no longer lists stays as it is.
    let lost_stage = moved(&json!({ "pipeline_stage_id": 1 }));
    let mut transport = answering(&[lost_stage, pipelines().to_string()]);
    let answer = ok(
        "moveOpportunity",
        &json!({ "id": 4956209, "pipeline": "Sales" }),
        &mut transport,
    );
    assert_eq!(answer["moved"], false);
    assert_eq!(answer["to"]["stageId"], 1);
    assert!(answer["to"].get("stage").is_none());
}

#[test]
fn marks_it_lost_with_a_reason_by_name_or_id() {
    let mut transport = answering(&[
        opportunity().to_string(),
        json!([{ "id": 75341, "name": "Price" }]).to_string(),
        moved(&json!({ "status": "Lost", "loss_reason_id": 75341 })),
    ]);
    let body = json!({ "id": 4956209, "status": "Lost", "lossReason": "price" });
    let answer = ok("moveOpportunity", &body, &mut transport);
    assert_eq!(
        sent(&transport),
        [
            "GET /opportunities/4956209",
            "GET /loss_reasons",
            "PUT /opportunities/4956209"
        ]
    );
    assert_eq!(
        transport.body(2),
        json!({ "status": "Lost", "loss_reason_id": 75341 })
    );
    assert_eq!(
        answer["to"],
        json!({ "pipelineId": 213214, "stageId": 987792, "status": "Lost", "lossReasonId": 75341 })
    );

    let already = moved(&json!({ "status": "Lost", "loss_reason_id": 75341 }));
    let mut transport = answering(&[already]);
    let body = json!({ "id": 4956209, "status": "Lost", "lossReason": 75341 });
    let answer = ok("moveOpportunity", &body, &mut transport);
    assert_eq!(answer["moved"], false);
    assert_eq!(sent(&transport), ["GET /opportunities/4956209"]);
}

#[test]
fn marks_it_won_or_abandoned() {
    for status in ["Won", "Abandoned", "Open"] {
        let mut transport = answering(&[
            opportunity().to_string(),
            moved(&json!({ "status": status })),
        ]);
        let answer = ok(
            "moveOpportunity",
            &json!({ "id": 4956209, "status": status }),
            &mut transport,
        );
        assert_eq!(answer["to"]["status"], status);
        assert_eq!(answer["moved"], status != "Open", "{status}");
    }
}

#[test]
fn names_that_match_nothing_list_what_there_is() {
    for (body, message) in [
        (
            json!({ "id": 4956209, "stage": "Demo" }),
            "no stage \"Demo\"; there is: Qualified (987790), Presentation (987792), Contract Sent (987793), Negotiation (987794)",
        ),
        (
            json!({ "id": 4956209, "pipeline": "Partners" }),
            "no pipeline \"Partners\"; there is: Sales (213214), Renewals (213215), Empty (213216), Odd (213217)",
        ),
        (
            json!({ "id": 4956209, "pipeline": "Empty" }),
            "pipeline Empty has no stages",
        ),
        (
            json!({ "id": 4956209, "pipeline": "Odd" }),
            "pipeline Odd has no stages",
        ),
    ] {
        let mut transport = answering(&[opportunity().to_string(), pipelines().to_string()]);
        assert_eq!(
            error_of(call("moveOpportunity", &body, &mut transport)),
            message
        );
    }
    let elsewhere = moved(&json!({ "pipeline_id": 1 }));
    let mut transport = answering(&[elsewhere, pipelines().to_string()]);
    assert_eq!(
        error_of(call(
            "moveOpportunity",
            &json!({ "id": 4956209, "stage": "Qualified" }),
            &mut transport
        )),
        "no pipeline 1 for this opportunity: name the pipeline"
    );
    let mut transport = answering(&[opportunity().to_string(), "[]".to_owned()]);
    let body = json!({ "id": 4956209, "status": "Lost", "lossReason": "Budget" });
    assert_eq!(
        error_of(call("moveOpportunity", &body, &mut transport)),
        "no loss reason \"Budget\"; there is: "
    );
}

#[test]
fn moving_refuses_nothing_to_do_and_a_reason_without_lost() {
    let mut transport = FakeTransport::default();
    for (body, message) in [
        (
            json!({ "id": 1 }),
            "give a stage, a pipeline or a status to move to",
        ),
        (
            json!({ "id": 1, "stage": "Won", "lossReason": "Price" }),
            "lossReason goes with status Lost",
        ),
        (
            json!({ "id": 1, "status": "Won", "lossReason": "Price" }),
            "lossReason goes with status Lost",
        ),
    ] {
        assert_eq!(
            invalid_of(call("moveOpportunity", &body, &mut transport)),
            message
        );
    }
    assert_eq!(transport.sent.len(), 0);
}

#[test]
fn moving_stops_at_any_refusal() {
    let body =
        json!({ "id": 4956209, "stage": "Contract Sent", "status": "Lost", "lossReason": "Price" });
    let bodies = [
        opportunity().to_string(),
        pipelines().to_string(),
        json!([{ "id": 75341, "name": "Price" }]).to_string(),
        moved(&json!({})),
    ];
    fails_at_every_step("moveOpportunity", &body, &bodies);
}

fn converted() -> String {
    json!({
        "person": { "id": 27140400, "name": "Sam Lee" },
        "company": { "id": 13349400, "name": "Globex" },
        "opportunity": { "id": 4956300, "pipeline_id": 213214, "pipeline_stage_id": 987790 }
    })
    .to_string()
}

#[test]
fn converts_a_lead_with_a_company_and_an_opportunity_in_a_named_stage() {
    let mut transport = answering(&[pipelines().to_string(), converted()]);
    let body = json!({
        "id": 8982702,
        "person": { "name": "Sam Lee", "contactTypeId": 451490, "assigneeId": 137659 },
        "company": { "name": "Globex", "exactMatch": true },
        "opportunity": { "name": "Globex - pilot", "pipeline": "Sales", "stage": "Qualified", "monetaryValue": 12000.5, "assigneeId": 137658 }
    });
    let answer = ok("convertLead", &body, &mut transport);
    assert_eq!(
        sent(&transport),
        ["GET /pipelines", "POST /leads/8982702/convert"]
    );
    assert_eq!(
        transport.body(1),
        json!({ "details": {
            "person": { "name": "Sam Lee", "contact_type_id": 451490, "assignee_id": 137659 },
            "company": { "name": "Globex", "exact_match": true },
            "opportunity": { "name": "Globex - pilot", "pipeline_id": 213214, "pipeline_stage_id": 987790, "monetary_value": 12000.5, "assignee_id": 137658 }
        } })
    );
    assert_eq!(answer["leadId"], 8982702);
    assert_eq!(answer["person"]["id"], 27140400);
}

#[test]
fn converts_with_ids_and_no_lookup() {
    let mut transport = answering(&[converted()]);
    let body = json!({
        "id": 8982702,
        "person": {},
        "company": { "id": 13349319 },
        "opportunity": { "name": "Pilot", "pipeline": 213214, "stage": "987790" }
    });
    ok("convertLead", &body, &mut transport);
    assert_eq!(sent(&transport), ["POST /leads/8982702/convert"]);
    assert_eq!(
        transport.body(0),
        json!({ "details": {
            "person": {},
            "company": { "id": 13349319 },
            "opportunity": { "name": "Pilot", "pipeline_id": 213214, "pipeline_stage_id": 987790 }
        } })
    );
    let mut transport = answering(&[converted()]);
    let body =
        json!({ "id": 8982702, "company": { "name": "" }, "opportunity": { "name": "Pilot" } });
    ok("convertLead", &body, &mut transport);
    assert_eq!(
        transport.body(0),
        json!({ "details": { "company": { "name": "" }, "opportunity": { "name": "Pilot" } } })
    );
    let mut transport = answering(&[converted()]);
    ok("convertLead", &json!({ "id": 8982702 }), &mut transport);
    assert_eq!(transport.body(0), json!({ "details": {} }));
}

#[test]
fn finds_a_stage_named_without_a_pipeline_where_only_one_has_it() {
    let mut transport = answering(&[pipelines().to_string(), converted()]);
    let body = json!({ "id": 1, "opportunity": { "name": "Pilot", "stage": "Upcoming" } });
    ok("convertLead", &body, &mut transport);
    assert_eq!(
        transport.body(1)["details"]["opportunity"],
        json!({ "name": "Pilot", "pipeline_id": 213215, "pipeline_stage_id": 987800 })
    );
    let mut transport = answering(&[pipelines().to_string(), converted()]);
    let body = json!({ "id": 1, "opportunity": { "name": "Pilot", "pipeline": "Renewals" } });
    ok("convertLead", &body, &mut transport);
    assert_eq!(
        transport.body(1)["details"]["opportunity"],
        json!({ "name": "Pilot", "pipeline_id": 213215 })
    );
    let mut transport = answering(&[pipelines().to_string(), converted()]);
    let body = json!({ "id": 1, "opportunity": { "name": "Pilot", "pipeline": "Renewals", "stage": "Negotiation" } });
    ok("convertLead", &body, &mut transport);
    assert_eq!(
        transport.body(1)["details"]["opportunity"]["pipeline_stage_id"],
        987801
    );
}

#[test]
fn converting_refuses_ambiguous_or_unknown_stages_and_two_companies() {
    for (body, message) in [
        (
            json!({ "id": 1, "opportunity": { "name": "P", "stage": "Negotiation" } }),
            "stage \"Negotiation\" is in several pipelines (Sales, Renewals): name the pipeline",
        ),
        (
            json!({ "id": 1, "opportunity": { "name": "P", "pipeline": "Renewals", "stage": "Qualified" } }),
            "no stage \"Qualified\"; there is: Upcoming (987800), Negotiation (987801)",
        ),
        (
            json!({ "id": 1, "opportunity": { "name": "P", "pipeline": "Nope" } }),
            "no pipeline \"Nope\"; there is: Sales (213214), Renewals (213215), Empty (213216), Odd (213217)",
        ),
    ] {
        let mut transport = answering(&[pipelines().to_string()]);
        assert_eq!(
            error_of(call("convertLead", &body, &mut transport)),
            message
        );
    }
    let mut transport = FakeTransport::default();
    for company in [
        json!({ "id": 1, "name": "Acme" }),
        json!({ "exactMatch": true }),
    ] {
        let body = json!({ "id": 1, "company": company });
        assert_eq!(
            invalid_of(call("convertLead", &body, &mut transport)),
            "company: give its id or its name (\"\" for none)"
        );
    }
    assert_eq!(transport.sent.len(), 0);
}

#[test]
fn converting_stops_at_any_refusal() {
    let body = json!({ "id": 1, "opportunity": { "name": "P", "stage": "Upcoming" } });
    fails_at_every_step(
        "convertLead",
        &body,
        &[pipelines().to_string(), converted()],
    );
    let mut transport = answering(&["[1]".to_owned()]);
    let answer = call("convertLead", &json!({ "id": 1 }), &mut transport);
    assert!(
        matches!(answer, Err(ConnectorError::Upstream(_))),
        "{answer:?}"
    );
}
