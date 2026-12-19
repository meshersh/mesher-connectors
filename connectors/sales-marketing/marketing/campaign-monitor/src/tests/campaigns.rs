// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use mesher_connectors_kit::fake::FakeTransport;
use serde_json::{Value, json};

use crate::tests::{
    API, CAMPAIGN, CLIENT, LIST, SEGMENT, answering, call, error_of, fails_at_every_step, ok,
    one_client, refuses, sent,
};

const DRAFT: &str = "7c7424792065d92627139208c8c01db1";

fn sent_page() -> String {
    json!({
        "Results": [{ "CampaignID": CAMPAIGN, "Name": "December news", "TotalRecipients": 4180 }],
        "ResultsOrderedBy": "SentDate",
        "OrderDirection": "desc",
        "PageNumber": 1,
        "PageSize": 20,
        "RecordsOnThisPage": 1,
        "TotalNumberOfRecords": 1,
        "NumberOfPages": 1,
    })
    .to_string()
}

#[test]
fn list_campaigns_gives_sent_drafts_and_scheduled() {
    let answers = [
        one_client(),
        sent_page(),
        json!([{ "CampaignID": DRAFT, "Name": "January news" }]).to_string(),
        "[]".to_owned(),
    ];
    let mut transport = answering(&answers);
    let out = ok("listCampaigns", &json!({}), &mut transport);
    assert_eq!(
        sent(&transport),
        [
            "GET /clients.json".to_owned(),
            format!("GET /clients/{CLIENT}/campaigns.json?page=1&pagesize=100&orderdirection=desc"),
            format!("GET /clients/{CLIENT}/drafts.json"),
            format!("GET /clients/{CLIENT}/scheduled.json"),
        ]
    );
    assert_eq!(
        out,
        json!({
            "clientId": CLIENT,
            "sent": [{ "CampaignID": CAMPAIGN, "Name": "December news", "TotalRecipients": 4180 }],
            "total": 1,
            "page": 1,
            "pages": 1,
            "nextPage": null,
            "drafts": [{ "CampaignID": DRAFT, "Name": "January news" }],
            "scheduled": [],
        })
    );
    fails_at_every_step("listCampaigns", &json!({}), &answers);
}

#[test]
fn list_campaigns_filters_sent_ones() {
    let body = json!({
        "clientId": CLIENT,
        "status": "Sent",
        "sentFrom": "2026-11-01",
        "sentTo": "2026-12-31",
        "tags": ["news", " ", "vip"],
        "page": 2,
        "pageSize": 20,
    });
    let mut transport = answering(&[sent_page()]);
    let out = ok("listCampaigns", &body, &mut transport);
    assert_eq!(
        transport.sent[0].url,
        format!(
            "{API}/clients/{CLIENT}/campaigns.json?sentFromDate=2026-11-01&sentToDate=2026-12-31&tags=news%2Cvip&page=2&pagesize=20&orderdirection=desc"
        )
    );
    assert!(out.get("drafts").is_none());
    let mut transport = answering(&["[]".to_owned(), "[]".to_owned()]);
    let out = ok(
        "listCampaigns",
        &json!({ "clientId": CLIENT, "status": "draft" }),
        &mut transport,
    );
    assert_eq!(out, json!({ "clientId": CLIENT, "drafts": [] }));
    let out = ok(
        "listCampaigns",
        &json!({ "clientId": CLIENT, "status": "scheduled" }),
        &mut transport,
    );
    assert_eq!(out, json!({ "clientId": CLIENT, "scheduled": [] }));
    for (body, expected) in [
        (
            json!({ "status": "old" }),
            "status must be all, sent, draft or scheduled",
        ),
        (json!({ "sentFrom": "2026-1-1" }), "sentFrom must be a date"),
        (json!({ "sentTo": "x" }), "sentTo must be a date"),
        (
            json!({ "status": "draft", "tags": ["a"] }),
            "filter sent campaigns only",
        ),
        (
            json!({ "status": "draft", "sentFrom": "2026-01-01" }),
            "filter sent campaigns only",
        ),
        (
            json!({ "status": "scheduled", "sentTo": "2026-01-01" }),
            "filter sent campaigns only",
        ),
        (json!({ "pageSize": 9 }), "pageSize must be from 10 to 1000"),
    ] {
        refuses("listCampaigns", &body, expected);
    }
}

fn html_campaign() -> Value {
    json!({
        "name": " January news ",
        "subject": "New year, new beans",
        "fromName": "Acme Coffee",
        "fromEmail": "news@acme.example",
        "listIds": [LIST, " "],
        "segmentIds": [SEGMENT],
        "htmlUrl": "https://acme.example/january.html",
        "textUrl": "https://acme.example/january.txt",
        "inlineCss": false,
    })
}

#[test]
fn create_campaign_from_html() {
    let answers = [one_client(), json!(DRAFT).to_string()];
    let mut transport = answering(&answers);
    let out = ok("createCampaign", &html_campaign(), &mut transport);
    assert_eq!(
        sent(&transport),
        [
            "GET /clients.json".to_owned(),
            format!("POST /campaigns/{CLIENT}.json"),
        ]
    );
    assert_eq!(
        transport.body(1),
        json!({
            "Name": "January news",
            "Subject": "New year, new beans",
            "FromName": "Acme Coffee",
            "FromEmail": "news@acme.example",
            "ReplyTo": "news@acme.example",
            "ListIDs": [LIST],
            "SegmentIDs": [SEGMENT],
            "HtmlUrl": "https://acme.example/january.html",
            "TextUrl": "https://acme.example/january.txt",
            "InlineCss": false,
        })
    );
    assert_eq!(
        out,
        json!({ "campaignId": DRAFT, "clientId": CLIENT, "name": "January news", "status": "draft" })
    );
    fails_at_every_step("createCampaign", &html_campaign(), &answers);
}

#[test]
fn create_campaign_from_a_template() {
    let body = json!({
        "clientId": CLIENT,
        "name": "Pro plan offer",
        "subject": "20% off",
        "fromName": "Acme Coffee",
        "fromEmail": "news@acme.example",
        "replyTo": "hello@acme.example",
        "segmentIds": [SEGMENT],
        "templateId": "t1",
        "templateContent": { "Singlelines": [{ "Content": "20% off" }] },
    });
    let mut transport = FakeTransport::answering([(201, "\"7c7424792065d92627139208c8c01db1\"")]);
    ok("createCampaign", &body, &mut transport);
    assert_eq!(
        sent(&transport),
        [format!("POST /campaigns/{CLIENT}/fromtemplate.json")]
    );
    assert_eq!(
        transport.body(0),
        json!({
            "Name": "Pro plan offer",
            "Subject": "20% off",
            "FromName": "Acme Coffee",
            "FromEmail": "news@acme.example",
            "ReplyTo": "hello@acme.example",
            "SegmentIDs": [SEGMENT],
            "TemplateID": "t1",
            "TemplateContent": { "Singlelines": [{ "Content": "20% off" }] },
        })
    );
}

#[test]
fn create_campaign_refuses_what_campaign_monitor_would() {
    let with = |extra: Value| {
        let mut body = html_campaign();
        for (key, value) in extra.as_object().unwrap() {
            if value.is_null() {
                body.as_object_mut().unwrap().remove(key);
            } else {
                body[key] = value.clone();
            }
        }
        body
    };
    for (body, expected) in [
        (with(json!({ "name": "" })), "name must not be empty"),
        (with(json!({ "subject": " " })), "subject must not be empty"),
        (
            with(json!({ "fromName": "" })),
            "fromName must not be empty",
        ),
        (
            with(json!({ "fromEmail": "news" })),
            "fromEmail: \"news\" is not an email address",
        ),
        (
            with(json!({ "replyTo": "x" })),
            "replyTo: \"x\" is not an email address",
        ),
        (
            with(json!({ "listIds": [" "], "segmentIds": null })),
            "give listIds or segmentIds",
        ),
        (
            with(json!({ "templateContent": {} })),
            "templateContent goes with templateId, not htmlUrl",
        ),
        (
            with(json!({ "htmlUrl": null, "textUrl": null, "inlineCss": null })),
            "give htmlUrl (the campaign's HTML at a public URL) or templateId",
        ),
        (
            with(json!({ "templateId": "t1" })),
            "give htmlUrl (the campaign's HTML at a public URL) or templateId",
        ),
        (
            with(
                json!({ "htmlUrl": null, "inlineCss": null, "templateId": "t1", "templateContent": {} }),
            ),
            "textUrl and inlineCss go with htmlUrl, not templateId",
        ),
        (
            with(
                json!({ "htmlUrl": null, "textUrl": null, "templateId": "t1", "templateContent": {} }),
            ),
            "textUrl and inlineCss go with htmlUrl, not templateId",
        ),
        (
            with(
                json!({ "htmlUrl": null, "textUrl": null, "inlineCss": null, "templateId": "t1" }),
            ),
            "a campaign from a template needs templateContent",
        ),
    ] {
        refuses("createCampaign", &body, expected);
    }
    let body = with(json!({ "htmlUrl": " ", "textUrl": null, "inlineCss": null }));
    refuses("createCampaign", &body, "give htmlUrl");
}

#[test]
fn send_campaign_sends_now_or_later() {
    let mut transport = answering(&[String::new(), String::new(), String::new()]);
    let out = ok(
        "sendCampaign",
        &json!({ "campaignId": DRAFT, "confirmationEmails": ["grace@acme.example", "ops@acme.example"] }),
        &mut transport,
    );
    assert_eq!(
        out,
        json!({
            "campaignId": DRAFT,
            "action": "send",
            "sendDate": "Immediately",
            "confirmationEmails": ["grace@acme.example", "ops@acme.example"],
        })
    );
    assert_eq!(
        transport.body(0),
        json!({ "ConfirmationEmail": "grace@acme.example,ops@acme.example", "SendDate": "Immediately" })
    );
    ok(
        "sendCampaign",
        &json!({ "campaignId": DRAFT, "action": " SEND ", "confirmationEmails": ["grace@acme.example"], "sendAt": "now" }),
        &mut transport,
    );
    assert_eq!(transport.body(1)["SendDate"], "Immediately");
    let out = ok(
        "sendCampaign",
        &json!({ "campaignId": DRAFT, "confirmationEmails": ["grace@acme.example"], "sendAt": " 2027-01-05 09:00 " }),
        &mut transport,
    );
    assert_eq!(out["sendDate"], "2027-01-05 09:00");
    assert_eq!(transport.body(2)["SendDate"], "2027-01-05 09:00");
    assert_eq!(
        sent(&transport),
        vec![format!("POST /campaigns/{DRAFT}/send.json"); 3]
    );
    let mut transport = answering(&[String::new()]);
    ok(
        "sendCampaign",
        &json!({ "campaignId": DRAFT, "confirmationEmails": ["grace@acme.example"], "sendAt": "Immediately" }),
        &mut transport,
    );
    let mut transport = FakeTransport::answering([(
        400,
        r#"{"Code":334,"Message":"Campaign has already been sent"}"#,
    )]);
    let text = error_of(call(
        "sendCampaign",
        &json!({ "campaignId": DRAFT, "confirmationEmails": ["grace@acme.example"] }),
        &mut transport,
    ));
    assert!(text.ends_with("(code 334)"), "{text}");
}

#[test]
fn send_campaign_previews_and_unschedules() {
    let mut transport = answering(&[String::new(), String::new()]);
    let out = ok(
        "sendCampaign",
        &json!({ "campaignId": DRAFT, "action": "preview", "previewTo": ["grace@acme.example"] }),
        &mut transport,
    );
    assert_eq!(
        out,
        json!({ "campaignId": DRAFT, "action": "preview", "previewTo": ["grace@acme.example"] })
    );
    assert_eq!(
        transport.body(0),
        json!({ "PreviewRecipients": ["grace@acme.example"] })
    );
    let out = ok(
        "sendCampaign",
        &json!({ "campaignId": DRAFT, "action": "unschedule" }),
        &mut transport,
    );
    assert_eq!(
        out,
        json!({ "campaignId": DRAFT, "action": "unschedule", "status": "draft" })
    );
    assert_eq!(transport.body(1), json!({}));
    assert_eq!(
        sent(&transport),
        [
            format!("POST /campaigns/{DRAFT}/sendpreview.json"),
            format!("POST /campaigns/{DRAFT}/unschedule.json"),
        ]
    );
    let mut transport =
        FakeTransport::answering([(400, r#"{"Code":341,"Message":"Campaign not scheduled"}"#)]);
    let text = error_of(call(
        "sendCampaign",
        &json!({ "campaignId": DRAFT, "action": "unschedule" }),
        &mut transport,
    ));
    assert!(text.ends_with("(code 341)"), "{text}");
    let mut transport = FakeTransport::answering([(
        400,
        r#"{"Code":374,"Message":"Too many preview recipients"}"#,
    )]);
    let text = error_of(call(
        "sendCampaign",
        &json!({ "campaignId": DRAFT, "action": "preview", "previewTo": ["a@example.com"] }),
        &mut transport,
    ));
    assert!(text.ends_with("(code 374)"), "{text}");
}

#[test]
fn send_campaign_refuses_mixed_up_options() {
    let six: Vec<String> = (0..6).map(|n| format!("a{n}@example.com")).collect();
    for (body, expected) in [
        (json!({ "campaignId": "" }), "campaignId must not be empty"),
        (
            json!({ "campaignId": DRAFT }),
            "confirmationEmails takes 1 to 5 addresses",
        ),
        (
            json!({ "campaignId": DRAFT, "confirmationEmails": six }),
            "confirmationEmails takes 1 to 5 addresses",
        ),
        (
            json!({ "campaignId": DRAFT, "confirmationEmails": ["x"] }),
            "confirmationEmails: \"x\" is not an email address",
        ),
        (
            json!({ "campaignId": DRAFT, "confirmationEmails": ["a@example.com"], "sendAt": "tomorrow" }),
            "sendAt must be a date and time, YYYY-MM-DD HH:MM",
        ),
        (
            json!({ "campaignId": DRAFT, "confirmationEmails": ["a@example.com"], "sendAt": "2027-01-05 9:00" }),
            "sendAt must be a date and time",
        ),
        (
            json!({ "campaignId": DRAFT, "confirmationEmails": ["a@example.com"], "sendAt": "2027-01-05T09:00" }),
            "sendAt must be a date and time",
        ),
        (
            json!({ "campaignId": DRAFT, "confirmationEmails": ["a@example.com"], "sendAt": "2027-01-0x 09:00" }),
            "sendAt must be a date and time",
        ),
        (
            json!({ "campaignId": DRAFT, "action": "preview", "confirmationEmails": ["a@example.com"] }),
            "confirmationEmails and sendAt go with action send",
        ),
        (
            json!({ "campaignId": DRAFT, "action": "unschedule", "sendAt": "now" }),
            "confirmationEmails and sendAt go with action send",
        ),
        (
            json!({ "campaignId": DRAFT, "previewTo": ["a@example.com"], "confirmationEmails": ["a@example.com"] }),
            "previewTo goes with action preview",
        ),
        (
            json!({ "campaignId": DRAFT, "action": "preview" }),
            "previewTo takes the addresses",
        ),
        (
            json!({ "campaignId": DRAFT, "action": "preview", "previewTo": ["nope"] }),
            "previewTo: \"nope\" is not an email address",
        ),
        (
            json!({ "campaignId": DRAFT, "action": "delete" }),
            "action must be send, preview or unschedule",
        ),
    ] {
        refuses("sendCampaign", &body, expected);
    }
}

#[test]
fn get_campaign_report_gives_rates_and_details() {
    let summary = json!({
        "Name": "December news",
        "Recipients": 4180,
        "UniqueOpened": 1985,
        "Clicks": 610,
        "Bounced": 21,
        "Unsubscribed": 9,
        "SpamComplaints": 1,
    })
    .to_string();
    let sent_to =
        json!({ "Lists": [{ "ListID": LIST, "Name": "Newsletter" }], "Segments": [] }).to_string();
    let details = json!({
        "Results": [{ "EmailAddress": "old@example.com", "BounceType": "Hard" }],
        "PageNumber": 1,
        "NumberOfPages": 1,
        "TotalNumberOfRecords": 1,
    })
    .to_string();
    let answers = [summary.clone(), sent_to.clone(), details];
    let body = json!({ "campaignId": CAMPAIGN, "details": "Bounces", "since": "2026-12-02 09:00", "pageSize": 50 });
    let mut transport = answering(&answers);
    let out = ok("getCampaignReport", &body, &mut transport);
    assert_eq!(
        sent(&transport),
        [
            format!("GET /campaigns/{CAMPAIGN}/summary.json"),
            format!("GET /campaigns/{CAMPAIGN}/listsandsegments.json"),
            format!(
                "GET /campaigns/{CAMPAIGN}/bounces.json?date=2026-12-02%2009%3A00&page=1&pagesize=50&orderfield=date&orderdirection=asc"
            ),
        ]
    );
    assert_eq!(
        out["rates"],
        json!({
            "uniqueOpenRate": 47.49,
            "clickRate": 14.59,
            "bounceRate": 0.5,
            "unsubscribeRate": 0.22,
            "spamComplaintRate": 0.02,
        })
    );
    assert_eq!(out["lists"][0]["Name"], "Newsletter");
    assert_eq!(out["segments"], json!([]));
    assert_eq!(
        out["details"],
        json!({
            "kind": "bounces",
            "results": [{ "EmailAddress": "old@example.com", "BounceType": "Hard" }],
            "total": 1,
            "page": 1,
            "pages": 1,
            "nextPage": null,
        })
    );
    fails_at_every_step("getCampaignReport", &body, &answers);
    let recipients = json!({ "Results": [], "PageNumber": 1, "NumberOfPages": 0 }).to_string();
    let mut transport = answering(&[summary, "{}".to_owned(), recipients]);
    let out = ok(
        "getCampaignReport",
        &json!({ "campaignId": CAMPAIGN, "details": "recipients", "page": 1 }),
        &mut transport,
    );
    assert!(
        transport.sent[2]
            .url
            .ends_with("recipients.json?page=1&pagesize=100&orderfield=email&orderdirection=asc"),
        "{}",
        transport.sent[2].url
    );
    assert_eq!(out["lists"], json!([]));
    assert_eq!(out["segments"], json!([]));
    let mut transport = answering(&["{}".to_owned(), sent_to]);
    let out = ok(
        "getCampaignReport",
        &json!({ "campaignId": CAMPAIGN }),
        &mut transport,
    );
    assert_eq!(out["rates"]["uniqueOpenRate"], Value::Null);
    assert!(out.get("details").is_none());
    let opens = json!({ "Results": [], "PageNumber": 1, "NumberOfPages": 1 }).to_string();
    let mut transport = answering(&["{}".to_owned(), "{}".to_owned(), opens]);
    let body = json!({ "campaignId": CAMPAIGN, "details": "opens", "since": "2026-12-02" });
    ok("getCampaignReport", &body, &mut transport);
    assert!(
        transport.sent[2]
            .url
            .contains("opens.json?date=2026-12-02&page=1")
    );
}

#[test]
fn get_campaign_report_refuses_mixed_up_options() {
    for (body, expected) in [
        (json!({ "campaignId": " " }), "campaignId must not be empty"),
        (
            json!({ "campaignId": CAMPAIGN, "details": "forwards" }),
            "details must be one of recipients, opens",
        ),
        (
            json!({ "campaignId": CAMPAIGN, "since": "2026-12-01" }),
            "since, page and pageSize page through details",
        ),
        (
            json!({ "campaignId": CAMPAIGN, "page": 2 }),
            "since, page and pageSize page through details",
        ),
        (
            json!({ "campaignId": CAMPAIGN, "pageSize": 20 }),
            "since, page and pageSize page through details",
        ),
        (
            json!({ "campaignId": CAMPAIGN, "details": "recipients", "since": "2026-12-01" }),
            "since filters events, not recipients",
        ),
        (
            json!({ "campaignId": CAMPAIGN, "details": "opens", "since": "Dec 1" }),
            "since must be YYYY-MM-DD or YYYY-MM-DD HH:MM, not \"Dec 1\"",
        ),
        (
            json!({ "campaignId": CAMPAIGN, "details": "opens", "page": 0 }),
            "page starts at 1",
        ),
    ] {
        refuses("getCampaignReport", &body, expected);
    }
}

#[test]
fn pages_without_results_are_errors_of_the_call() {
    let upstream = Err(mesher_sdk::ConnectorError::Upstream(
        "Campaign Monitor sent a page without Results".into(),
    ));
    let mut transport = answering(&["{}".to_owned()]);
    let body = json!({ "clientId": CLIENT, "status": "sent" });
    assert_eq!(call("listCampaigns", &body, &mut transport), upstream);
    let mut transport = answering(&["{}".to_owned(), "{}".to_owned(), "{}".to_owned()]);
    let body = json!({ "campaignId": CAMPAIGN, "details": "clicks" });
    assert_eq!(call("getCampaignReport", &body, &mut transport), upstream);
}

#[test]
fn create_campaign_sends_only_what_is_given() {
    let body = json!({
        "clientId": CLIENT,
        "name": "Plain",
        "subject": "Hi",
        "fromName": "Acme",
        "fromEmail": "news@acme.example",
        "listIds": [LIST],
        "htmlUrl": "https://acme.example/plain.html",
    });
    let mut transport = answering(&[json!(DRAFT).to_string()]);
    ok("createCampaign", &body, &mut transport);
    assert_eq!(
        transport.body(0),
        json!({
            "Name": "Plain",
            "Subject": "Hi",
            "FromName": "Acme",
            "FromEmail": "news@acme.example",
            "ReplyTo": "news@acme.example",
            "ListIDs": [LIST],
            "HtmlUrl": "https://acme.example/plain.html",
        })
    );
}
