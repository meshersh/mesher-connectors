// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! `listForms`, `createForm` and `setFormStatus`: a Page's lead forms.

use std::collections::HashSet;

use mesher_connectors_kit::{Failure, Transport, structured};
use mesher_sdk::ToolResponse;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::leads::Paging;
use crate::{Api, call, graph_id, invalid};

/// The form fields `listForms` asks for.
const FORM_FIELDS: &str = "id,name,status,locale,created_time,leads_count,privacy_policy_url,follow_up_action_url,questions";

/// The form fields `listPages` asks for.
pub(crate) const SUMMARY_FIELDS: &str = "id,name,status,locale,created_time,leads_count";

/// The question types Graph takes (`questions[].type`).
const QUESTION_TYPES: [&str; 47] = [
    "CUSTOM",
    "CITY",
    "COMPANY_NAME",
    "COUNTRY",
    "DOB",
    "EMAIL",
    "GENDER",
    "FIRST_NAME",
    "FULL_NAME",
    "JOB_TITLE",
    "LAST_NAME",
    "MARITIAL_STATUS",
    "WHATSAPP_NUMBER",
    "EDUCATION_LEVEL",
    "WEBSITE",
    "PHONE",
    "PHONE_OTP",
    "POST_CODE",
    "PROVINCE",
    "RELATIONSHIP_STATUS",
    "STATE",
    "STREET_ADDRESS",
    "ZIP",
    "WORK_EMAIL",
    "MILITARY_STATUS",
    "WORK_PHONE_NUMBER",
    "LOCAL_DEALER",
    "SLIDER",
    "STORE_LOOKUP",
    "STORE_LOOKUP_WITH_TYPEAHEAD",
    "DATE_TIME",
    "ID_CPF",
    "ID_AR_DNI",
    "ID_CL_RUT",
    "ID_CO_CC",
    "ID_EC_CI",
    "ID_PE_DNI",
    "ID_MX_RFC",
    "JOIN_CODE",
    "USER_PROVIDED_PHONE_NUMBER",
    "FACEBOOK_LEAD_ID",
    "EMAIL_ALIAS",
    "MESSENGER",
    "VIN",
    "LICENSE_PLATE",
    "THREAD_LINK",
    "ADDRESS_LINE_TWO",
];

/// The form locales Graph takes (`locale`).
const LOCALES: [&str; 32] = [
    "AR_AR", "CS_CZ", "DA_DK", "DE_DE", "EL_GR", "EN_GB", "EN_US", "ES_ES", "ES_LA", "FI_FI",
    "FR_FR", "HE_IL", "HI_IN", "HU_HU", "ID_ID", "IT_IT", "JA_JP", "KO_KR", "NB_NO", "NL_NL",
    "PL_PL", "PT_BR", "PT_PT", "RO_RO", "RU_RU", "SV_SE", "TH_TH", "TR_TR", "VI_VN", "ZH_CN",
    "ZH_HK", "ZH_TW",
];

/// The thank-you page buttons Graph takes (`thank_you_page.button_type`).
const BUTTON_TYPES: [&str; 11] = [
    "VIEW_WEBSITE",
    "CALL_BUSINESS",
    "MESSAGE_BUSINESS",
    "DOWNLOAD",
    "SCHEDULE_APPOINTMENT",
    "VIEW_ON_FACEBOOK",
    "PROMO_CODE",
    "NONE",
    "WHATSAPP",
    "P2B_MESSENGER",
    "BOOK_ON_WEBSITE",
];

/// The most characters of a privacy policy's link text.
const MAX_LINK_TEXT: usize = 70;

/// The forms `listForms` returns unless a call says, and at most.
const DEFAULT_LIMIT: usize = 100;
const MAX_LIMIT: usize = 500;

/// `listForms`' input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct ListForms {
    page_id: String,
    form_id: Option<String>,
    limit: Option<usize>,
    after: Option<String>,
}

/// A form as Graph gives it, and as the tools return it.
#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all(serialize = "camelCase"))]
pub(crate) struct Form {
    id: String,
    #[serde(default)]
    name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    status: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    locale: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    created_time: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    leads_count: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    privacy_policy_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    follow_up_action_url: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    questions: Vec<Question>,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all(serialize = "camelCase"))]
struct Question {
    #[serde(skip_serializing_if = "Option::is_none")]
    key: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    label: Option<String>,
    #[serde(default)]
    r#type: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    options: Vec<Choice>,
    #[serde(skip_serializing_if = "Option::is_none")]
    inline_context: Option<String>,
}

#[derive(Debug, Deserialize, Serialize)]
struct Choice {
    #[serde(skip_serializing_if = "Option::is_none")]
    key: Option<String>,
    #[serde(default)]
    value: String,
}

/// A page of forms.
#[derive(Debug, Deserialize)]
pub(crate) struct FormsPage {
    #[serde(default)]
    pub(crate) data: Vec<Form>,
    pub(crate) paging: Option<Paging>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct FormList {
    page_id: String,
    count: usize,
    forms: Vec<Form>,
    #[serde(skip_serializing_if = "Option::is_none")]
    next: Option<String>,
}

/// A Page's lead forms with their questions, or one of them.
pub fn list_forms(
    api: &Api,
    transport: &mut impl Transport,
    input: &ListForms,
) -> Result<ToolResponse, Failure> {
    let page_id = graph_id(&input.page_id, "pageId")?.to_owned();
    let form_id = input
        .form_id
        .as_deref()
        .map(|form| graph_id(form, "formId"))
        .transpose()?;
    let limit = input.limit.unwrap_or(DEFAULT_LIMIT);
    if !(1..=MAX_LIMIT).contains(&limit) {
        return Err(invalid(format!("limit must be 1 to {MAX_LIMIT}")));
    }
    let token = api.page_token(transport, &page_id)?;
    let fields = Some(FORM_FIELDS.to_owned());
    if let Some(form_id) = form_id {
        let form: Form = call(
            transport,
            api.get(form_id, vec![("fields", fields)], &token),
        )?;
        return structured(&FormList {
            page_id,
            count: 1,
            forms: vec![form],
            next: None,
        });
    }
    let mut forms = Vec::new();
    let mut cursor = input.after.clone().filter(|after| !after.trim().is_empty());
    let path = format!("{page_id}/leadgen_forms");
    let next = loop {
        let query = vec![
            ("fields", fields.clone()),
            ("limit", Some((limit - forms.len()).min(100).to_string())),
            ("after", cursor.take()),
        ];
        let page: FormsPage = call(transport, api.get(&path, query, &token))?;
        let got = page.data.len();
        forms.extend(page.data);
        match Paging::after(page.paging) {
            Some(after) if got > 0 && forms.len() < limit => cursor = Some(after),
            Some(after) if got > 0 => break Some(after),
            _ => break None,
        }
    };
    structured(&FormList {
        page_id,
        count: forms.len(),
        forms,
        next,
    })
}

/// `createForm`'s input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct CreateForm {
    page_id: String,
    name: String,
    questions: Vec<QuestionInput>,
    privacy_policy_url: Option<String>,
    privacy_policy_link_text: Option<String>,
    locale: Option<String>,
    follow_up_action_url: Option<String>,
    thank_you_page: Option<ThankYouInput>,
    intro: Option<IntroInput>,
    disclaimer: Option<DisclaimerInput>,
    question_page_headline: Option<String>,
    block_organic: Option<bool>,
    higher_intent: Option<bool>,
    tracking_parameters: Option<Map<String, Value>>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct QuestionInput {
    r#type: String,
    key: Option<String>,
    label: Option<String>,
    options: Option<Vec<OptionInput>>,
    inline_context: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(untagged)]
enum OptionInput {
    Text(String),
    Pair(OptionPair),
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct OptionPair {
    key: Option<String>,
    value: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct ThankYouInput {
    title: String,
    body: Option<String>,
    button_type: Option<String>,
    button_text: Option<String>,
    website_url: Option<String>,
    business_phone_number: Option<String>,
    country_code: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct IntroInput {
    title: Option<String>,
    style: Option<String>,
    #[serde(default)]
    content: Vec<String>,
    button_text: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct DisclaimerInput {
    title: Option<String>,
    body: String,
    #[serde(default)]
    checkboxes: Vec<CheckboxInput>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct CheckboxInput {
    key: Option<String>,
    text: String,
    required: Option<bool>,
    checked_by_default: Option<bool>,
}

/// What `createForm` answers: the new form and the keys its leads' answers
/// will carry.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct Created {
    form_id: String,
    page_id: String,
    name: String,
    questions: Vec<CreatedQuestion>,
}

#[derive(Debug, Serialize)]
struct CreatedQuestion {
    key: String,
    r#type: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    label: Option<String>,
}

/// A lead form on a Page, in one call.
pub fn create_form(
    api: &Api,
    transport: &mut impl Transport,
    input: CreateForm,
) -> Result<ToolResponse, Failure> {
    #[derive(Deserialize)]
    struct NewForm {
        id: String,
    }
    let page_id = graph_id(&input.page_id, "pageId")?.to_owned();
    let name = input.name.trim().to_owned();
    if name.is_empty() {
        return Err(invalid("name: give the form a name"));
    }
    let (questions, created) = questions(input.questions)?;
    let mut form: Vec<(&str, String)> = vec![("name", name.clone()), ("questions", questions)];
    if let Some(policy) = privacy_policy(input.privacy_policy_url, input.privacy_policy_link_text)?
    {
        form.push(("privacy_policy", policy));
    }
    if let Some(locale) = input.locale {
        form.push(("locale", one_of(&locale, &LOCALES, "locale")?));
    }
    if let Some(url) = input.follow_up_action_url {
        form.push(("follow_up_action_url", web_url(&url, "followUpActionUrl")?));
    }
    if let Some(page) = input.thank_you_page {
        form.push(("thank_you_page", thank_you_page(page)?));
    }
    if let Some(intro) = input.intro {
        form.push(("context_card", context_card(intro)?));
    }
    if let Some(disclaimer) = input.disclaimer {
        form.push(("custom_disclaimer", custom_disclaimer(disclaimer)));
    }
    if let Some(headline) = input.question_page_headline {
        form.push(("question_page_custom_headline", headline));
    }
    if let Some(block) = input.block_organic {
        form.push(("block_display_for_non_targeted_viewer", block.to_string()));
    }
    if let Some(quality) = input.higher_intent {
        form.push(("is_optimized_for_quality", quality.to_string()));
    }
    if let Some(parameters) = input.tracking_parameters {
        if parameters.values().any(|value| !value.is_string()) {
            return Err(invalid("trackingParameters: every value must be a string"));
        }
        form.push(("tracking_parameters", Value::Object(parameters).to_string()));
    }
    let token = api.page_token(transport, &page_id)?;
    let path = format!("{page_id}/leadgen_forms");
    let made: NewForm = call(transport, api.post(&path, &form, &token))?;
    structured(&Created {
        form_id: made.id,
        page_id,
        name,
        questions: created,
    })
}

/// The `questions` parameter as JSON, and what each question's answers
/// will be keyed by. A standard question without a key gets its type in
/// lowercase (`EMAIL` → `email`), as Graph names its answers.
fn questions(input: Vec<QuestionInput>) -> Result<(String, Vec<CreatedQuestion>), Failure> {
    if input.is_empty() {
        return Err(invalid(
            "questions: give at least one, such as {\"type\":\"EMAIL\"}",
        ));
    }
    let mut keys = HashSet::new();
    let mut sent = Vec::new();
    let mut created = Vec::new();
    for (n, question) in input.into_iter().enumerate() {
        let kind = one_of(&question.r#type, &QUESTION_TYPES, "questions[].type")?;
        let custom = kind == "CUSTOM";
        let key = match question
            .key
            .map(|key| key.trim().to_owned())
            .filter(|key| !key.is_empty())
        {
            Some(key) => key,
            None if custom => {
                return Err(invalid(format!(
                    "questions[{n}]: a CUSTOM question needs a key, which names its answers in leads"
                )));
            }
            None => kind.to_lowercase(),
        };
        if custom
            && question
                .label
                .as_deref()
                .is_none_or(|label| label.trim().is_empty())
        {
            return Err(invalid(format!(
                "questions[{n}]: a CUSTOM question needs a label"
            )));
        }
        if !keys.insert(key.clone()) {
            return Err(invalid(format!("questions[{n}]: key {key} is used twice")));
        }
        let mut entry = json!({ "type": kind, "key": key });
        if let Some(label) = &question.label {
            entry["label"] = json!(label);
        }
        if let Some(options) = question.options {
            entry["options"] = options_json(&key, options, n)?;
        }
        if let Some(context) = question.inline_context {
            entry["inline_context"] = json!(context);
        }
        sent.push(entry);
        created.push(CreatedQuestion {
            key,
            r#type: kind,
            label: question.label,
        });
    }
    Ok((Value::Array(sent).to_string(), created))
}

/// A question's options as Graph takes them: `{key, value}`, a text alone
/// keyed `<question key>_<n>`.
fn options_json(question: &str, options: Vec<OptionInput>, n: usize) -> Result<Value, Failure> {
    let mut keys = HashSet::new();
    let mut out = Vec::new();
    for (i, option) in options.into_iter().enumerate() {
        let (key, value) = match option {
            OptionInput::Text(value) => (format!("{question}_{}", i + 1), value),
            OptionInput::Pair(OptionPair { key, value }) => (
                key.unwrap_or_else(|| format!("{question}_{}", i + 1)),
                value,
            ),
        };
        if value.trim().is_empty() || !keys.insert(key.clone()) {
            return Err(invalid(format!(
                "questions[{n}].options[{i}]: every option needs a value and its own key"
            )));
        }
        out.push(json!({ "key": key, "value": value }));
    }
    Ok(Value::Array(out))
}

/// The `privacy_policy` parameter, if a URL is given.
fn privacy_policy(url: Option<String>, text: Option<String>) -> Result<Option<String>, Failure> {
    let Some(url) = url else {
        return match text {
            Some(_) => Err(invalid("privacyPolicyLinkText needs privacyPolicyUrl")),
            None => Ok(None),
        };
    };
    let mut policy = json!({ "url": web_url(&url, "privacyPolicyUrl")? });
    if let Some(text) = text {
        if text.chars().count() > MAX_LINK_TEXT {
            return Err(invalid(format!(
                "privacyPolicyLinkText: at most {MAX_LINK_TEXT} characters"
            )));
        }
        policy["link_text"] = json!(text);
    }
    Ok(Some(policy.to_string()))
}

/// The `thank_you_page` parameter. Without a button type it is
/// `VIEW_WEBSITE` when a website is given, else `NONE`.
fn thank_you_page(page: ThankYouInput) -> Result<String, Failure> {
    let button = match page.button_type {
        Some(button) => one_of(&button, &BUTTON_TYPES, "thankYouPage.buttonType")?,
        None if page.website_url.is_some() => "VIEW_WEBSITE".to_owned(),
        None => "NONE".to_owned(),
    };
    let mut out = json!({ "title": page.title, "button_type": button });
    if let Some(url) = page.website_url {
        out["website_url"] = json!(web_url(&url, "thankYouPage.websiteUrl")?);
    }
    for (key, value) in [
        ("body", page.body),
        ("button_text", page.button_text),
        ("business_phone_number", page.business_phone_number),
        ("country_code", page.country_code),
    ] {
        if let Some(value) = value {
            out[key] = json!(value);
        }
    }
    Ok(out.to_string())
}

/// The `context_card` parameter (the intro screen).
fn context_card(intro: IntroInput) -> Result<String, Failure> {
    let mut out = json!({});
    if let Some(style) = intro.style {
        out["style"] = json!(one_of(
            &style,
            &["LIST_STYLE", "PARAGRAPH_STYLE"],
            "intro.style"
        )?);
    }
    if let Some(title) = intro.title {
        out["title"] = json!(title);
    }
    if !intro.content.is_empty() {
        out["content"] = json!(intro.content);
    }
    if let Some(text) = intro.button_text {
        out["button_text"] = json!(text);
    }
    Ok(out.to_string())
}

/// The `custom_disclaimer` parameter.
fn custom_disclaimer(disclaimer: DisclaimerInput) -> String {
    let checkboxes: Vec<Value> = disclaimer
        .checkboxes
        .into_iter()
        .map(|checkbox| {
            let mut out = json!({
                "text": checkbox.text,
                "is_required": checkbox.required.unwrap_or(true),
                "is_checked_by_default": checkbox.checked_by_default.unwrap_or(false),
            });
            if let Some(key) = checkbox.key {
                out["key"] = json!(key);
            }
            out
        })
        .collect();
    let mut out = json!({ "body": { "text": disclaimer.body }, "checkboxes": checkboxes });
    if let Some(title) = disclaimer.title {
        out["title"] = json!(title);
    }
    out.to_string()
}

/// `value` in upper case when it is one of `allowed`, else an error naming
/// `field`.
fn one_of(value: &str, allowed: &[&str], field: &str) -> Result<String, Failure> {
    let upper = value.trim().to_ascii_uppercase();
    if allowed.contains(&upper.as_str()) {
        Ok(upper)
    } else {
        Err(invalid(format!(
            "{field} {value}: use one of {}",
            allowed.join(", ")
        )))
    }
}

/// `url` when it is an http(s) URL.
fn web_url(url: &str, field: &str) -> Result<String, Failure> {
    let url = url.trim().to_owned();
    if (url.starts_with("https://") || url.starts_with("http://"))
        && !url.contains(char::is_whitespace)
    {
        Ok(url)
    } else {
        Err(invalid(format!("{field} {url}: use an http(s) URL")))
    }
}

/// `setFormStatus`' input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct SetFormStatus {
    form_id: String,
    page_id: String,
    status: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct StatusSet {
    form_id: String,
    status: String,
    success: bool,
}

/// Archives a form (Graph cannot delete one) or makes it active again.
pub fn set_form_status(
    api: &Api,
    transport: &mut impl Transport,
    input: &SetFormStatus,
) -> Result<ToolResponse, Failure> {
    #[derive(Deserialize)]
    struct Success {
        #[serde(default)]
        success: bool,
    }
    let form_id = graph_id(&input.form_id, "formId")?.to_owned();
    let page_id = graph_id(&input.page_id, "pageId")?;
    let status = one_of(&input.status, &["ACTIVE", "ARCHIVED"], "status")?;
    let token = api.page_token(transport, page_id)?;
    let done: Success = call(
        transport,
        api.post(&form_id, &[("status", status.clone())], &token),
    )?;
    structured(&StatusSet {
        form_id,
        status,
        success: done.success,
    })
}
