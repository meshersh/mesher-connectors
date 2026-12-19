// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! Campaigns: listed (sent, drafts, scheduled), created as drafts from
//! HTML or a template, previewed, sent, scheduled or unscheduled, and
//! reported (summary with rates, lists and segments, and who opened,
//! clicked, bounced, unsubscribed or complained).

use mesher_connectors_kit::{Failure, Transport, encode, structured, with_query};
use mesher_sdk::ToolResponse;
use mesher_sdk::http::Method;
use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::Api;
use crate::cm::{
    answer, client_id, date, date_or_time, date_time, email, fetch, invalid, paged, paging,
    required, set,
};

/// The most addresses one send's confirmation goes to.
const MAX_CONFIRMATIONS: usize = 5;

/// The input of `listCampaigns`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct ListCampaigns {
    client_id: Option<String>,
    status: Option<String>,
    sent_from: Option<String>,
    sent_to: Option<String>,
    #[serde(default)]
    tags: Vec<String>,
    page: Option<u32>,
    page_size: Option<u32>,
}

/// `listCampaigns`: a client's sent campaigns (newest first, a page at a
/// time), drafts and scheduled campaigns.
pub fn list_campaigns(
    api: &Api,
    transport: &mut impl Transport,
    input: &ListCampaigns,
) -> Result<ToolResponse, Failure> {
    let status = input
        .status
        .as_deref()
        .unwrap_or("all")
        .trim()
        .to_ascii_lowercase();
    let (sent, drafts, scheduled) = match status.as_str() {
        "all" => (true, true, true),
        "sent" => (true, false, false),
        "draft" => (false, true, false),
        "scheduled" => (false, false, true),
        _ => {
            return Err(invalid(format!(
                "status must be all, sent, draft or scheduled, not {status:?}"
            )));
        }
    };
    let from = set(input.sent_from.as_ref())
        .map(|day| date(day, "sentFrom"))
        .transpose()?;
    let to = set(input.sent_to.as_ref())
        .map(|day| date(day, "sentTo"))
        .transpose()?;
    if !sent && (from.is_some() || to.is_some() || !input.tags.is_empty()) {
        return Err(invalid(
            "sentFrom, sentTo and tags filter sent campaigns only",
        ));
    }
    let (page, size) = paging(input.page, input.page_size)?;
    let client = client_id(api, transport, input.client_id.as_ref())?;
    let base = format!("/clients/{}", encode(&client));
    let mut out = Map::new();
    out.insert("clientId".into(), json!(client));
    if sent {
        let tags = input
            .tags
            .iter()
            .map(|tag| tag.trim())
            .filter(|tag| !tag.is_empty())
            .collect::<Vec<_>>()
            .join(",");
        let url = with_query(
            &format!("{base}/campaigns.json"),
            [
                ("sentFromDate", from.map(str::to_owned)),
                ("sentToDate", to.map(str::to_owned)),
                ("tags", Some(tags).filter(|tags| !tags.is_empty())),
                ("page", Some(page.to_string())),
                ("pagesize", Some(size.to_string())),
                ("orderdirection", Some("desc".to_owned())),
            ],
        );
        let (results, info) = paged(fetch(transport, api.get(&url))?)?;
        out.insert("sent".into(), Value::Array(results));
        out.extend(info);
    }
    if drafts {
        let drafts: Value = fetch(transport, api.get(&format!("{base}/drafts.json")))?;
        out.insert("drafts".into(), drafts);
    }
    if scheduled {
        let scheduled: Value = fetch(transport, api.get(&format!("{base}/scheduled.json")))?;
        out.insert("scheduled".into(), scheduled);
    }
    structured(&out)
}

/// The input of `createCampaign`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct CreateCampaign {
    client_id: Option<String>,
    name: String,
    subject: String,
    from_name: String,
    from_email: String,
    reply_to: Option<String>,
    #[serde(default)]
    list_ids: Vec<String>,
    #[serde(default)]
    segment_ids: Vec<String>,
    html_url: Option<String>,
    text_url: Option<String>,
    inline_css: Option<bool>,
    template_id: Option<String>,
    template_content: Option<Map<String, Value>>,
}

/// Ids given, trimmed, without blanks.
fn ids(given: &[String]) -> Vec<&str> {
    given
        .iter()
        .map(|id| id.trim())
        .filter(|id| !id.is_empty())
        .collect()
}

/// `createCampaign`: a draft campaign, from HTML at a URL or from a
/// template with its content.
pub fn create_campaign(
    api: &Api,
    transport: &mut impl Transport,
    input: &CreateCampaign,
) -> Result<ToolResponse, Failure> {
    let name = required(&input.name, "name")?;
    let subject = required(&input.subject, "subject")?;
    let from_name = required(&input.from_name, "fromName")?;
    let from_email = email(&input.from_email, "fromEmail")?;
    let reply_to = match set(input.reply_to.as_ref()) {
        Some(reply_to) => email(reply_to, "replyTo")?,
        None => from_email,
    };
    let lists = ids(&input.list_ids);
    let segments = ids(&input.segment_ids);
    if lists.is_empty() && segments.is_empty() {
        return Err(invalid(
            "give listIds or segmentIds: who the campaign goes to",
        ));
    }
    let html = set(input.html_url.as_ref());
    let template = set(input.template_id.as_ref());
    let mut body = Map::new();
    body.insert("Name".into(), json!(name));
    body.insert("Subject".into(), json!(subject));
    body.insert("FromName".into(), json!(from_name));
    body.insert("FromEmail".into(), json!(from_email));
    body.insert("ReplyTo".into(), json!(reply_to));
    if !lists.is_empty() {
        body.insert("ListIDs".into(), json!(lists));
    }
    if !segments.is_empty() {
        body.insert("SegmentIDs".into(), json!(segments));
    }
    let route = match (html, template) {
        (Some(html), None) => {
            if input.template_content.is_some() {
                return Err(invalid("templateContent goes with templateId, not htmlUrl"));
            }
            body.insert("HtmlUrl".into(), json!(html));
            if let Some(text) = set(input.text_url.as_ref()) {
                body.insert("TextUrl".into(), json!(text));
            }
            if let Some(inline) = input.inline_css {
                body.insert("InlineCss".into(), json!(inline));
            }
            ".json"
        }
        (None, Some(template)) => {
            if input.text_url.is_some() || input.inline_css.is_some() {
                return Err(invalid(
                    "textUrl and inlineCss go with htmlUrl, not templateId",
                ));
            }
            let Some(content) = &input.template_content else {
                return Err(invalid(
                    "a campaign from a template needs templateContent (its editable areas)",
                ));
            };
            body.insert("TemplateID".into(), json!(template));
            body.insert("TemplateContent".into(), Value::Object(content.clone()));
            "/fromtemplate.json"
        }
        _ => {
            return Err(invalid(
                "give htmlUrl (the campaign's HTML at a public URL) or templateId, one of them",
            ));
        }
    };
    let client = client_id(api, transport, input.client_id.as_ref())?;
    let path = format!("/campaigns/{}{route}", encode(&client));
    let campaign: String = fetch(transport, api.send(Method::Post, &path, &body))?;
    structured(&json!({
        "campaignId": campaign,
        "clientId": client,
        "name": name,
        "status": "draft",
    }))
}

/// The input of `sendCampaign`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct SendCampaign {
    campaign_id: String,
    action: Option<String>,
    #[serde(default)]
    confirmation_emails: Vec<String>,
    send_at: Option<String>,
    #[serde(default)]
    preview_to: Vec<String>,
}

/// `sendCampaign`: sends a draft now or at a time, sends a preview of it,
/// or unschedules a scheduled campaign back to a draft.
pub fn send_campaign(
    api: &Api,
    transport: &mut impl Transport,
    input: &SendCampaign,
) -> Result<ToolResponse, Failure> {
    let id = required(&input.campaign_id, "campaignId")?;
    let base = format!("/campaigns/{}", encode(id));
    let action = input
        .action
        .as_deref()
        .unwrap_or("send")
        .trim()
        .to_ascii_lowercase();
    let sending = action == "send";
    if !sending && (!input.confirmation_emails.is_empty() || input.send_at.is_some()) {
        return Err(invalid("confirmationEmails and sendAt go with action send"));
    }
    if action != "preview" && !input.preview_to.is_empty() {
        return Err(invalid("previewTo goes with action preview"));
    }
    match action.as_str() {
        "send" => {
            let count = input.confirmation_emails.len();
            if !(1..=MAX_CONFIRMATIONS).contains(&count) {
                return Err(invalid(format!(
                    "confirmationEmails takes 1 to {MAX_CONFIRMATIONS} addresses, which get a \
                     confirmation when it is sent"
                )));
            }
            let emails = input
                .confirmation_emails
                .iter()
                .map(|address| email(address, "confirmationEmails"))
                .collect::<Result<Vec<_>, _>>()?;
            let when = match set(input.send_at.as_ref()) {
                None => "Immediately",
                Some(now) if now.eq_ignore_ascii_case("immediately") || now == "now" => {
                    "Immediately"
                }
                Some(at) => date_time(at, "sendAt")?,
            };
            let body = json!({ "ConfirmationEmail": emails.join(","), "SendDate": when });
            answer(
                transport,
                api.send(Method::Post, &format!("{base}/send.json"), &body),
            )?;
            structured(&json!({
                "campaignId": id,
                "action": "send",
                "sendDate": when,
                "confirmationEmails": emails,
            }))
        }
        "preview" => {
            if input.preview_to.is_empty() {
                return Err(invalid("previewTo takes the addresses the preview goes to"));
            }
            let to = input
                .preview_to
                .iter()
                .map(|address| email(address, "previewTo"))
                .collect::<Result<Vec<_>, _>>()?;
            let body = json!({ "PreviewRecipients": to });
            answer(
                transport,
                api.send(Method::Post, &format!("{base}/sendpreview.json"), &body),
            )?;
            structured(&json!({ "campaignId": id, "action": "preview", "previewTo": to }))
        }
        "unschedule" => {
            answer(
                transport,
                api.send(Method::Post, &format!("{base}/unschedule.json"), &json!({})),
            )?;
            structured(&json!({ "campaignId": id, "action": "unschedule", "status": "draft" }))
        }
        other => Err(invalid(format!(
            "action must be send, preview or unschedule, not {other:?}"
        ))),
    }
}

/// The per-recipient reports a campaign has.
const DETAILS: [&str; 6] = [
    "recipients",
    "opens",
    "clicks",
    "bounces",
    "unsubscribes",
    "spam",
];

/// The input of `getCampaignReport`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct GetCampaignReport {
    campaign_id: String,
    details: Option<String>,
    since: Option<String>,
    page: Option<u32>,
    page_size: Option<u32>,
}

/// The count under `key` as a percentage of `recipients`, to two decimals.
fn rate(summary: &Value, key: &str, recipients: u64) -> Value {
    let count = summary.get(key).and_then(Value::as_u64).unwrap_or_default();
    if recipients == 0 {
        return Value::Null;
    }
    #[expect(
        clippy::cast_precision_loss,
        reason = "recipient counts are far below 2^52"
    )]
    let percent = count as f64 * 100.0 / recipients as f64;
    json!((percent * 100.0).round() / 100.0)
}

/// `getCampaignReport`: a sent campaign's summary with rates, the lists and
/// segments it went to, and a page of one per-recipient report.
pub fn get_campaign_report(
    api: &Api,
    transport: &mut impl Transport,
    input: &GetCampaignReport,
) -> Result<ToolResponse, Failure> {
    let id = required(&input.campaign_id, "campaignId")?;
    let details = set(input.details.as_ref()).map(str::to_ascii_lowercase);
    if let Some(details) = &details
        && !DETAILS.contains(&details.as_str())
    {
        return Err(invalid(format!(
            "details must be one of {}, not {details:?}",
            DETAILS.join(", ")
        )));
    }
    if details.is_none()
        && (input.since.is_some() || input.page.is_some() || input.page_size.is_some())
    {
        return Err(invalid("since, page and pageSize page through details"));
    }
    if details.as_deref() == Some("recipients") && input.since.is_some() {
        return Err(invalid("since filters events, not recipients"));
    }
    let since = set(input.since.as_ref())
        .map(|since| date_or_time(since, "since"))
        .transpose()?;
    let (page, size) = paging(input.page, input.page_size)?;
    let base = format!("/campaigns/{}", encode(id));
    let summary: Value = fetch(transport, api.get(&format!("{base}/summary.json")))?;
    let sent_to: Value = fetch(transport, api.get(&format!("{base}/listsandsegments.json")))?;
    let recipients = summary
        .get("Recipients")
        .and_then(Value::as_u64)
        .unwrap_or_default();
    let mut out = json!({
        "campaignId": id,
        "summary": summary,
        "rates": {
            "uniqueOpenRate": rate(&summary, "UniqueOpened", recipients),
            "clickRate": rate(&summary, "Clicks", recipients),
            "bounceRate": rate(&summary, "Bounced", recipients),
            "unsubscribeRate": rate(&summary, "Unsubscribed", recipients),
            "spamComplaintRate": rate(&summary, "SpamComplaints", recipients),
        },
        "lists": sent_to.get("Lists").cloned().unwrap_or_else(|| json!([])),
        "segments": sent_to.get("Segments").cloned().unwrap_or_else(|| json!([])),
    });
    if let Some(kind) = details {
        let order = if kind == "recipients" {
            "email"
        } else {
            "date"
        };
        let url = with_query(
            &format!("{base}/{kind}.json"),
            [
                ("date", since.map(str::to_owned)),
                ("page", Some(page.to_string())),
                ("pagesize", Some(size.to_string())),
                ("orderfield", Some(order.to_owned())),
                ("orderdirection", Some("asc".to_owned())),
            ],
        );
        let (results, info) = paged(fetch(transport, api.get(&url))?)?;
        let mut page = Map::new();
        page.insert("kind".into(), json!(kind));
        page.insert("results".into(), Value::Array(results));
        page.extend(info);
        out["details"] = Value::Object(page);
    }
    structured(&out)
}
