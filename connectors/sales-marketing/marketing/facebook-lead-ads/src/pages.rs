// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! `listPages` and `leadWebhook`: the Pages a person manages with their
//! forms, and the app's `leadgen` webhook subscription on a Page.

use mesher_connectors_kit::{Failure, Transport, structured};
use mesher_sdk::ToolResponse;
use serde::{Deserialize, Serialize};

use crate::forms::{Form, FormsPage, SUMMARY_FIELDS};
use crate::leads::Paging;
use crate::{Api, Token, call, graph_id, invalid, try_call};

/// The Pages `listPages` returns unless a call says, and at most.
const DEFAULT_LIMIT: usize = 100;
const MAX_LIMIT: usize = 500;

/// The forms per Page `listPages` returns unless a call says, and at most.
const DEFAULT_FORMS: usize = 25;
const MAX_FORMS: usize = 100;

/// The webhook field that carries new leads.
const LEADGEN: &str = "leadgen";

/// `listPages`' input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct ListPages {
    limit: Option<usize>,
    forms_per_page: Option<usize>,
    after: Option<String>,
}

#[derive(Debug, Deserialize)]
struct RawPage {
    id: String,
    #[serde(default)]
    name: String,
    category: Option<String>,
    #[serde(default)]
    tasks: Vec<String>,
    access_token: Option<String>,
}

#[derive(Debug, Deserialize)]
struct PagesPage {
    #[serde(default)]
    data: Vec<RawPage>,
    paging: Option<Paging>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct Page {
    id: String,
    name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    category: Option<String>,
    tasks: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    forms: Option<Vec<Form>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    more_forms: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    forms_error: Option<String>,
}

#[derive(Debug, Serialize)]
struct PageList {
    count: usize,
    pages: Vec<Page>,
    #[serde(skip_serializing_if = "Option::is_none")]
    next: Option<String>,
}

/// The Pages the credential can manage (`/me/accounts`), each with its
/// newest lead forms read with the Page's own token. A Page whose forms
/// cannot be read says why in `formsError`; the others still come back.
pub fn list_pages(
    api: &Api,
    transport: &mut impl Transport,
    input: &ListPages,
) -> Result<ToolResponse, Failure> {
    let limit = input.limit.unwrap_or(DEFAULT_LIMIT);
    if !(1..=MAX_LIMIT).contains(&limit) {
        return Err(invalid(format!("limit must be 1 to {MAX_LIMIT}")));
    }
    let per_page = input.forms_per_page.unwrap_or(DEFAULT_FORMS);
    if per_page > MAX_FORMS {
        return Err(invalid(format!("formsPerPage must be 0 to {MAX_FORMS}")));
    }
    let mut raw = Vec::new();
    let mut cursor = input.after.clone().filter(|after| !after.trim().is_empty());
    let next = loop {
        let query = vec![
            (
                "fields",
                Some("id,name,category,tasks,access_token".to_owned()),
            ),
            ("limit", Some((limit - raw.len()).min(100).to_string())),
            ("after", cursor.take()),
        ];
        let page: PagesPage = call(transport, api.get("me/accounts", query, &Token::OWN))?;
        let got = page.data.len();
        raw.extend(page.data);
        match Paging::after(page.paging) {
            Some(after) if got > 0 && raw.len() < limit => cursor = Some(after),
            Some(after) if got > 0 => break Some(after),
            _ => break None,
        }
    };
    let mut pages = Vec::with_capacity(raw.len());
    for page in raw {
        let mut out = Page {
            id: page.id,
            name: page.name,
            category: page.category,
            tasks: page.tasks,
            forms: None,
            more_forms: None,
            forms_error: None,
        };
        if per_page > 0 {
            let token = Token(page.access_token);
            let query = vec![
                ("fields", Some(SUMMARY_FIELDS.to_owned())),
                ("limit", Some(per_page.to_string())),
            ];
            let path = format!("{}/leadgen_forms", out.id);
            match try_call::<FormsPage>(transport, api.get(&path, query, &token))? {
                Ok(forms) => {
                    out.more_forms = Some(Paging::after(forms.paging).is_some());
                    out.forms = Some(forms.data);
                }
                Err(refusal) => out.forms_error = Some(refusal),
            }
        }
        pages.push(out);
    }
    structured(&PageList {
        count: pages.len(),
        pages,
        next,
    })
}

/// `leadWebhook`'s input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct LeadWebhook {
    page_id: String,
    subscribe: Option<bool>,
    app_id: Option<String>,
}

#[derive(Debug, Deserialize)]
struct AppsPage {
    #[serde(default)]
    data: Vec<RawApp>,
}

#[derive(Debug, Deserialize)]
struct RawApp {
    id: String,
    name: Option<String>,
    #[serde(default)]
    subscribed_fields: Vec<String>,
}

#[derive(Debug, Serialize)]
struct App {
    id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    name: Option<String>,
    fields: Vec<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct Webhook {
    page_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    app_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    subscribed: Option<bool>,
    changed: bool,
    fields: Vec<String>,
    apps: Vec<App>,
}

/// What a subscription change answers.
#[derive(Debug, Deserialize)]
struct Success {
    #[serde(default)]
    success: bool,
}

/// The apps subscribed to a Page's webhooks, and whether this app gets its
/// `leadgen` events; with `subscribe`, turns them on or off first. The
/// app's other fields stay as they are.
pub fn lead_webhook(
    api: &Api,
    transport: &mut impl Transport,
    input: &LeadWebhook,
) -> Result<ToolResponse, Failure> {
    let page_id = graph_id(&input.page_id, "pageId")?.to_owned();
    let app_id = match input.app_id.as_deref().or(api.app_id.as_deref()) {
        Some(app) => Some(graph_id(app, "appId")?.to_owned()),
        None => None,
    };
    if input.subscribe.is_some() && app_id.is_none() {
        return Err(invalid(
            "subscribe needs the app's id: pass appId or set the app_id input (your Meta App ID)",
        ));
    }
    let token = api.page_token(transport, &page_id)?;
    let path = format!("{page_id}/subscribed_apps");
    let query = vec![("fields", Some("id,name,subscribed_fields".to_owned()))];
    let listed: AppsPage = call(transport, api.get(&path, query, &token))?;
    let mut apps: Vec<App> = listed
        .data
        .into_iter()
        .map(|app| App {
            id: app.id,
            name: app.name,
            fields: app.subscribed_fields,
        })
        .collect();
    let ours = app_id
        .as_deref()
        .and_then(|app_id| apps.iter().position(|app| app.id == app_id));
    let mut fields = ours.map_or_default(|at| apps[at].fields.clone());
    let has = fields.iter().any(|field| field == LEADGEN);
    let changed = match input.subscribe {
        Some(true) if !has => {
            fields.push(LEADGEN.to_owned());
            let form = [("subscribed_fields", fields.join(","))];
            confirm(call::<Success>(transport, api.post(&path, &form, &token))?.success)?;
            true
        }
        Some(false) if has => {
            fields.retain(|field| field != LEADGEN);
            let request = if fields.is_empty() {
                api.delete(&path, &token)
            } else {
                api.post(&path, &[("subscribed_fields", fields.join(","))], &token)
            };
            confirm(call::<Success>(transport, request)?.success)?;
            true
        }
        _ => false,
    };
    if changed {
        match ours {
            Some(at) if fields.is_empty() => {
                apps.remove(at);
            }
            Some(at) => apps[at].fields.clone_from(&fields),
            None => apps.push(App {
                id: app_id.clone().unwrap_or_default(),
                name: None,
                fields: fields.clone(),
            }),
        }
    }
    structured(&Webhook {
        page_id,
        subscribed: app_id
            .as_ref()
            .map(|_| fields.iter().any(|field| field == LEADGEN)),
        app_id,
        changed,
        fields,
        apps,
    })
}

/// Stops with a tool error when Graph did not confirm a change.
fn confirm(success: bool) -> Result<(), Failure> {
    if success {
        Ok(())
    } else {
        Err(Failure::Api(ToolResponse::error(
            "Facebook answered without success: the subscription did not change",
        )))
    }
}
