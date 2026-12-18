// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! `getLeads` and `getLead`: leads read in bulk from a form or an ad, or
//! one by id, each flattened into answers keyed by question.

use std::collections::HashMap;

use mesher_connectors_kit::{Failure, Transport, structured};
use mesher_sdk::ToolResponse;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::{Api, Token, call, graph_id, invalid, is_number, try_call};

/// The lead fields every read asks for.
pub(crate) const LEAD_FIELDS: &str = "id,created_time,form_id,ad_id,ad_name,adset_id,adset_name,campaign_id,campaign_name,is_organic,platform,field_data,custom_disclaimer_responses";

/// The leads `getLeads` returns unless a call says.
const DEFAULT_LIMIT: usize = 100;

/// The most leads one `getLeads` call returns.
const MAX_LIMIT: usize = 5000;

/// The most leads one Graph request asks for.
const PAGE_SIZE: usize = 100;

/// `getLeads`' input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct GetLeads {
    form_id: Option<String>,
    ad_id: Option<String>,
    page_id: Option<String>,
    since: Option<Time>,
    until: Option<Time>,
    limit: Option<usize>,
    after: Option<String>,
    labels: Option<bool>,
}

/// `getLead`'s input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct GetLead {
    lead_id: String,
    page_id: Option<String>,
    labels: Option<bool>,
}

/// A moment: Unix seconds, or an ISO 8601 date or date-time.
#[derive(Debug, Deserialize)]
#[serde(untagged)]
enum Time {
    Seconds(i64),
    Text(String),
}

/// A lead as Graph gives it.
#[derive(Debug, Deserialize)]
struct RawLead {
    id: String,
    #[serde(default)]
    created_time: String,
    form_id: Option<String>,
    ad_id: Option<String>,
    ad_name: Option<String>,
    adset_id: Option<String>,
    adset_name: Option<String>,
    campaign_id: Option<String>,
    campaign_name: Option<String>,
    is_organic: Option<Value>,
    platform: Option<String>,
    #[serde(default)]
    field_data: Vec<RawField>,
    #[serde(default)]
    custom_disclaimer_responses: Vec<RawDisclaimer>,
}

#[derive(Debug, Deserialize)]
struct RawField {
    name: String,
    #[serde(default)]
    values: Vec<Value>,
}

#[derive(Debug, Deserialize)]
struct RawDisclaimer {
    checkbox_key: String,
    #[serde(default)]
    is_checked: Value,
}

#[derive(Debug, Deserialize)]
struct LeadsPage {
    #[serde(default)]
    data: Vec<RawLead>,
    paging: Option<Paging>,
}

/// Graph's cursor paging.
#[derive(Debug, Deserialize)]
pub(crate) struct Paging {
    cursors: Option<Cursors>,
    next: Option<String>,
}

#[derive(Debug, Deserialize)]
struct Cursors {
    after: Option<String>,
}

impl Paging {
    /// The cursor after this page, when Graph says there is a next one.
    pub(crate) fn after(paging: Option<Self>) -> Option<String> {
        let paging = paging?;
        paging.next.as_ref()?;
        paging.cursors?.after
    }
}

/// A lead, flattened.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct Lead {
    id: String,
    created_time: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    form_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    ad_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    ad_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    adset_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    adset_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    campaign_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    campaign_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    is_organic: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    platform: Option<String>,
    /// Question key → the answer (several values joined by ", ").
    answers: Map<String, Value>,
    fields: Vec<Field>,
    disclaimers: Vec<Disclaimer>,
}

#[derive(Debug, Serialize)]
struct Field {
    key: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    label: Option<String>,
    values: Vec<String>,
}

#[derive(Debug, Serialize)]
struct Disclaimer {
    key: String,
    checked: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct LeadList {
    #[serde(skip_serializing_if = "Option::is_none")]
    form_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    ad_id: Option<String>,
    count: usize,
    leads: Vec<Lead>,
    #[serde(skip_serializing_if = "Option::is_none")]
    next: Option<String>,
}

/// Question key → label, per form.
type Labels = HashMap<String, HashMap<String, String>>;

/// The leads of a form or an ad, as Graph lists them (newest first),
/// following pages up to `limit`.
pub fn get_leads(
    api: &Api,
    transport: &mut impl Transport,
    input: &GetLeads,
) -> Result<ToolResponse, Failure> {
    let (form_id, ad_id, node) = match (&input.form_id, &input.ad_id) {
        (Some(form), None) => {
            let form = graph_id(form, "formId")?.to_owned();
            (Some(form.clone()), None, form)
        }
        (None, Some(ad)) => {
            let ad = graph_id(ad, "adId")?.to_owned();
            (None, Some(ad.clone()), ad)
        }
        _ => return Err(invalid("give formId or adId, not both")),
    };
    let limit = input.limit.unwrap_or(DEFAULT_LIMIT);
    if !(1..=MAX_LIMIT).contains(&limit) {
        return Err(invalid(format!("limit must be 1 to {MAX_LIMIT}")));
    }
    let filtering = filtering(input.since.as_ref(), input.until.as_ref())?;
    let token = api.token_for(transport, input.page_id.as_deref())?;
    let path = format!("{node}/leads");
    let mut raw: Vec<RawLead> = Vec::new();
    let mut cursor = input.after.clone().filter(|after| !after.trim().is_empty());
    let next = loop {
        let want = (limit - raw.len()).min(PAGE_SIZE);
        let query = vec![
            ("fields", Some(LEAD_FIELDS.to_owned())),
            ("limit", Some(want.to_string())),
            ("filtering", filtering.clone()),
            ("after", cursor.take()),
        ];
        let page: LeadsPage = call(transport, api.get(&path, query, &token))?;
        let got = page.data.len();
        raw.extend(page.data);
        match Paging::after(page.paging) {
            Some(after) if got > 0 && raw.len() < limit => cursor = Some(after),
            Some(after) if got > 0 => break Some(after),
            _ => break None,
        }
    };
    let labels = labels(api, transport, &token, &raw, input.labels)?;
    let leads: Vec<Lead> = raw.into_iter().map(|lead| flatten(lead, &labels)).collect();
    structured(&LeadList {
        form_id,
        ad_id,
        count: leads.len(),
        leads,
        next,
    })
}

/// One lead by id, as a `leadgen` webhook names it.
pub fn get_lead(
    api: &Api,
    transport: &mut impl Transport,
    input: &GetLead,
) -> Result<ToolResponse, Failure> {
    let lead_id = graph_id(&input.lead_id, "leadId")?;
    let token = api.token_for(transport, input.page_id.as_deref())?;
    let query = vec![("fields", Some(LEAD_FIELDS.to_owned()))];
    let lead: RawLead = call(transport, api.get(lead_id, query, &token))?;
    let raw = [lead];
    let labels = labels(api, transport, &token, &raw, input.labels)?;
    let [lead] = raw;
    structured(&flatten(lead, &labels))
}

/// The question labels of the forms `leads` came from, unless `wanted` is
/// false. A form that cannot be read leaves its labels out.
fn labels(
    api: &Api,
    transport: &mut impl Transport,
    token: &Token,
    leads: &[RawLead],
    wanted: Option<bool>,
) -> Result<Labels, Failure> {
    #[derive(Deserialize)]
    struct FormQuestions {
        #[serde(default)]
        questions: Vec<Question>,
    }
    #[derive(Deserialize)]
    struct Question {
        key: Option<String>,
        label: Option<String>,
    }
    let mut labels = Labels::new();
    if wanted == Some(false) {
        return Ok(labels);
    }
    for lead in leads {
        let Some(form) = lead.form_id.as_deref() else {
            continue;
        };
        if labels.contains_key(form) || !is_number(form) {
            continue;
        }
        let query = vec![("fields", Some("questions".to_owned()))];
        let questions = try_call::<FormQuestions>(transport, api.get(form, query, token))?
            .map_or_else(|_| Vec::new(), |found| found.questions);
        let by_key = questions
            .into_iter()
            .filter_map(|question| Some((question.key?, question.label?)))
            .collect();
        labels.insert(form.to_owned(), by_key);
    }
    Ok(labels)
}

/// `lead` with its answers keyed by question, labelled from `labels`.
fn flatten(lead: RawLead, labels: &Labels) -> Lead {
    let form_labels = lead.form_id.as_ref().and_then(|form| labels.get(form));
    let mut answers = Map::new();
    let fields = lead
        .field_data
        .into_iter()
        .map(|field| {
            let values: Vec<String> = field.values.iter().map(text).collect();
            answers.insert(field.name.clone(), Value::String(values.join(", ")));
            Field {
                label: form_labels
                    .and_then(|by_key| by_key.get(&field.name))
                    .cloned(),
                key: field.name,
                values,
            }
        })
        .collect();
    let disclaimers = lead
        .custom_disclaimer_responses
        .into_iter()
        .map(|response| Disclaimer {
            checked: truthy(&response.is_checked),
            key: response.checkbox_key,
        })
        .collect();
    Lead {
        id: lead.id,
        created_time: lead.created_time,
        form_id: lead.form_id,
        ad_id: lead.ad_id,
        ad_name: lead.ad_name,
        adset_id: lead.adset_id,
        adset_name: lead.adset_name,
        campaign_id: lead.campaign_id,
        campaign_name: lead.campaign_name,
        is_organic: lead.is_organic.as_ref().map(truthy),
        platform: lead.platform,
        answers,
        fields,
        disclaimers,
    }
}

/// An answer value as text.
fn text(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        other => other.to_string(),
    }
}

/// Whether Graph's flag is set: `true`, `1` or `"1"` (an unchecked
/// disclaimer box comes back as `""`).
fn truthy(value: &Value) -> bool {
    match value {
        Value::Bool(flag) => *flag,
        Value::Number(number) => number.as_i64() == Some(1),
        Value::String(text) => matches!(text.as_str(), "1" | "true"),
        _ => false,
    }
}

/// Graph's `filtering` on `time_created` for `since` (inclusive) and
/// `until` (exclusive), as a JSON array; none without either.
fn filtering(since: Option<&Time>, until: Option<&Time>) -> Result<Option<String>, Failure> {
    let since = since.map(|time| unix_seconds(time, "since")).transpose()?;
    let until = until.map(|time| unix_seconds(time, "until")).transpose()?;
    if let (Some(since), Some(until)) = (since, until)
        && since >= until
    {
        return Err(invalid("since must be before until"));
    }
    let mut filters = Vec::new();
    if let Some(since) = since {
        filters.push(
            json!({ "field": "time_created", "operator": "GREATER_THAN_OR_EQUAL", "value": since }),
        );
    }
    if let Some(until) = until {
        filters.push(json!({ "field": "time_created", "operator": "LESS_THAN", "value": until }));
    }
    Ok((!filters.is_empty()).then(|| Value::Array(filters).to_string()))
}

/// `time` in Unix seconds, else an error naming `field`.
fn unix_seconds(time: &Time, field: &str) -> Result<i64, Failure> {
    let seconds = match time {
        Time::Seconds(seconds) => Some(*seconds),
        Time::Text(text) => parse_time(text.trim()),
    };
    seconds.filter(|seconds| *seconds >= 0).ok_or_else(|| {
        invalid(format!(
            "{field}: use Unix seconds or an ISO 8601 date or date-time, such as 2026-12-01 or 2026-12-01T09:00:00Z"
        ))
    })
}

/// Unix seconds, or an ISO 8601 date (`2026-12-01`) or date-time
/// (`2026-12-01T09:30`, `…:15`, `….250`, with `Z` or `±hh:mm`; UTC
/// without one), in seconds since the Unix epoch.
pub(crate) fn parse_time(text: &str) -> Option<i64> {
    if is_number(text) {
        return text.parse().ok();
    }
    let (date, rest) = text.split_at_checked(10)?;
    let mut parts = date.split('-');
    let year = two_or_four(parts.next(), 4)?;
    let month = two_or_four(parts.next(), 2)?;
    let day = two_or_four(parts.next(), 2)?;
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let days_in_month = match month {
        2 if leap => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    };
    if !(1..=12).contains(&month) || !(1..=days_in_month).contains(&day) {
        return None;
    }
    let midnight = days_from_civil(year, month, day) * 86_400;
    if rest.is_empty() {
        return Some(midnight);
    }
    let rest = rest.strip_prefix(['T', 't', ' '])?;
    let zone_at = rest.find(['Z', 'z', '+', '-']).unwrap_or(rest.len());
    let (clock, zone) = rest.split_at(zone_at);
    let (clock, fraction) = clock.split_once('.').unwrap_or((clock, "0"));
    let mut units = clock.split(':');
    let hour = two_or_four(units.next(), 2)?;
    let minute = two_or_four(units.next(), 2)?;
    let second = units
        .next()
        .map_or(Some(0), |second| two_or_four(Some(second), 2))?;
    if units.next().is_some() || !is_number(fraction) || hour > 23 || minute > 59 || second > 60 {
        return None;
    }
    Some(midnight + hour * 3600 + minute * 60 + second - offset(zone)?)
}

/// The seconds east of UTC a zone (`""`, `Z`, `±hh:mm`, `±hhmm`) names.
fn offset(zone: &str) -> Option<i64> {
    if zone.is_empty() || zone.eq_ignore_ascii_case("z") {
        return Some(0);
    }
    let sign = if zone.starts_with('-') { -1 } else { 1 };
    let digits = zone[1..].replace(':', "");
    let hours = two_or_four(digits.get(..2), 2)?;
    let minutes = two_or_four(digits.get(2..), 2)?;
    (hours <= 23 && minutes <= 59).then_some(sign * (hours * 3600 + minutes * 60))
}

/// `part` as a number when it has exactly `len` digits.
fn two_or_four(part: Option<&str>, len: usize) -> Option<i64> {
    part.filter(|part| part.len() == len && is_number(part))?
        .parse()
        .ok()
}

/// Days since 1970-01-01 of a proleptic Gregorian date (Howard Hinnant's
/// `days_from_civil`).
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let year_of_era = year - era * 400;
    let month_index = (month + 9) % 12;
    let day_of_year = (153 * month_index + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}
