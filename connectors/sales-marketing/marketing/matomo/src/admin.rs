// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! `listSites`, `manageSites`, `manageSegments` and `manageAnnotations`.

use mesher_connectors_kit::{Failure, Transport, structured};
use mesher_sdk::ToolResponse;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::period::{Period, iso_day};
use crate::value::{self, Kind, pick};
use crate::{Client, Id, Params, api_error, invalid, params, upstream};

/// A site's fields as the tools answer them: `(Matomo's name, ours, kind)`.
const SITE_FIELDS: [(&str, &str, Kind); 11] = [
    ("idsite", "siteId", Kind::Int),
    ("name", "name", Kind::Text),
    ("main_url", "mainUrl", Kind::Text),
    ("type", "type", Kind::Text),
    ("ecommerce", "ecommerce", Kind::Flag),
    ("sitesearch", "siteSearch", Kind::Flag),
    ("timezone", "timezone", Kind::Text),
    ("currency", "currency", Kind::Text),
    ("group", "group", Kind::Text),
    ("ts_created", "createdAt", Kind::Text),
    ("exclude_unknown_urls", "excludeUnknownUrls", Kind::Flag),
];

/// The comma-separated settings `updateSite` clears when they are left
/// out: `(Matomo's field, the parameter, our name)`.
const LIST_SETTINGS: [(&str, &str, &str); 6] = [
    (
        "sitesearch_keyword_parameters",
        "searchKeywordParameters",
        "searchKeywordParameters",
    ),
    (
        "sitesearch_category_parameters",
        "searchCategoryParameters",
        "searchCategoryParameters",
    ),
    ("excluded_ips", "excludedIps", "excludedIps"),
    (
        "excluded_parameters",
        "excludedQueryParameters",
        "excludedQueryParameters",
    ),
    (
        "excluded_user_agents",
        "excludedUserAgents",
        "excludedUserAgents",
    ),
    (
        "excluded_referrers",
        "excludedReferrers",
        "excludedReferrers",
    ),
];

/// `listSites`' input.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct ListSitesInput {
    search: Option<String>,
}

/// The sites the token can see, with their ids.
pub(crate) fn list_sites(
    client: &mut Client<'_, impl Transport>,
    input: &ListSitesInput,
) -> Result<ToolResponse, Failure> {
    let sites = client.call("SitesManager.getSitesWithAtLeastViewAccess", &Params::new())?;
    let search = input
        .search
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_lowercase);
    let sites = value::list(&sites)
        .iter()
        .filter(|site| {
            search.as_ref().is_none_or(|search| {
                format!(
                    "{} {}",
                    value::text(&site["name"]),
                    value::text(&site["main_url"])
                )
                .to_lowercase()
                .contains(search.as_str())
            })
        })
        .map(|site| pick(site, &SITE_FIELDS))
        .collect::<Vec<_>>();
    structured(&json!({ "count": sites.len(), "sites": sites }))
}

/// What `manageSites` does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum SiteAction {
    Get,
    Create,
    Update,
    TrackingCode,
}

/// `manageSites`' input.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct ManageSitesInput {
    action: SiteAction,
    site_id: Option<Id>,
    name: Option<String>,
    urls: Option<Vec<String>>,
    ecommerce: Option<bool>,
    site_search: Option<bool>,
    search_keyword_parameters: Option<Vec<String>>,
    search_category_parameters: Option<Vec<String>>,
    excluded_ips: Option<Vec<String>>,
    excluded_query_parameters: Option<Vec<String>>,
    excluded_user_agents: Option<Vec<String>>,
    excluded_referrers: Option<Vec<String>>,
    exclude_unknown_urls: Option<bool>,
    timezone: Option<String>,
    currency: Option<String>,
    group: Option<String>,
    start_date: Option<String>,
}

impl ManageSitesInput {
    /// The new value of each list setting, by its parameter.
    fn lists(&self) -> [Option<&Vec<String>>; 6] {
        [
            self.search_keyword_parameters.as_ref(),
            self.search_category_parameters.as_ref(),
            self.excluded_ips.as_ref(),
            self.excluded_query_parameters.as_ref(),
            self.excluded_user_agents.as_ref(),
            self.excluded_referrers.as_ref(),
        ]
    }

    /// The parameters of the fields given, but the list settings and urls.
    fn changes(&self) -> Params {
        let flag = |on: &bool| if *on { "1" } else { "0" }.to_owned();
        let mut out = Params::new();
        let pairs = [
            ("ecommerce", self.ecommerce.as_ref().map(flag)),
            ("siteSearch", self.site_search.as_ref().map(flag)),
            (
                "excludeUnknownUrls",
                self.exclude_unknown_urls.as_ref().map(flag),
            ),
            ("timezone", self.timezone.clone()),
            ("currency", self.currency.clone()),
            ("group", self.group.clone()),
            ("startDate", self.start_date.clone()),
        ];
        for (key, value) in pairs {
            if let Some(value) = value {
                out.push((key.to_owned(), value));
            }
        }
        out
    }

    /// Checks what is sent as given.
    fn check(&self) -> Result<(), Failure> {
        if let Some(name) = &self.name
            && name.trim().is_empty()
        {
            return Err(invalid("name must not be blank"));
        }
        if let Some(urls) = &self.urls
            && (urls.is_empty() || urls.iter().any(|url| !url.contains("://")))
        {
            return Err(invalid(
                "urls must list the site's addresses, each with its scheme \
                 (https://www.example.com)",
            ));
        }
        if let Some(date) = &self.start_date
            && iso_day(date).is_none()
        {
            return Err(invalid(format!("startDate {date:?} must be YYYY-MM-DD")));
        }
        Ok(())
    }
}

/// Reads, creates or changes a site, or gives its tracking code.
pub(crate) fn manage_sites(
    client: &mut Client<'_, impl Transport>,
    input: &ManageSitesInput,
) -> Result<ToolResponse, Failure> {
    input.check()?;
    if input.action == SiteAction::Create {
        if input.site_id.is_some() {
            return Err(invalid("create makes a new site: leave siteId out"));
        }
        let (Some(name), Some(urls)) = (&input.name, &input.urls) else {
            return Err(invalid("create needs name and urls"));
        };
        let mut query = params([("siteName", name.trim().to_owned())]);
        query.extend(urls.iter().map(|url| ("urls[]".to_owned(), url.clone())));
        for (list, (_, key, _)) in input.lists().iter().zip(LIST_SETTINGS) {
            if let Some(list) = list {
                query.push((key.to_owned(), list.join(",")));
            }
        }
        query.extend(input.changes());
        let answer = client.call("SitesManager.addSite", &query)?;
        let site = value::int(&answer["value"])
            .and_then(|id| u64::try_from(id).ok())
            .filter(|id| *id > 0)
            .ok_or_else(|| upstream("no id for the new site"))?;
        let mut out = read_site(client, site, true)?;
        out["action"] = json!("create");
        return structured(&out);
    }
    let site = client.site(input.site_id.as_ref())?;
    match input.action {
        SiteAction::Get => {
            let mut out = read_site(client, site, false)?;
            out["action"] = json!("get");
            structured(&out)
        }
        SiteAction::TrackingCode => {
            let code = client.call(
                "SitesManager.getJavascriptTag",
                &params([("idSite", site.to_string())]),
            )?;
            structured(&json!({
                "action": "trackingCode",
                "siteId": site,
                "trackingCode": value::text(&code["value"]),
            }))
        }
        SiteAction::Create | SiteAction::Update => {
            let id = params([("idSite", site.to_string())]);
            let current = client.call("SitesManager.getSiteFromId", &id)?;
            let mut query = id;
            if let Some(name) = &input.name {
                query.push(("siteName".to_owned(), name.trim().to_owned()));
            }
            if let Some(urls) = &input.urls {
                query.extend(urls.iter().map(|url| ("urls[]".to_owned(), url.clone())));
            }
            for (list, (field, key, _)) in input.lists().iter().zip(LIST_SETTINGS) {
                let list = list.map_or_else(|| value::comma_list(&current[field]), Clone::clone);
                query.push((key.to_owned(), list.join(",")));
            }
            query.extend(input.changes());
            client.call("SitesManager.updateSite", &query)?;
            let mut out = read_site(client, site, false)?;
            out["action"] = json!("update");
            structured(&out)
        }
    }
}

/// A site with its URLs and exclusion lists, and its tracking code when
/// asked.
fn read_site(
    client: &mut Client<'_, impl Transport>,
    site: u64,
    tracking: bool,
) -> Result<Value, Failure> {
    let id = params([("idSite", site.to_string())]);
    let mut calls = vec![
        ("SitesManager.getSiteFromId", id.clone()),
        ("SitesManager.getSiteUrlsFromId", id.clone()),
    ];
    if tracking {
        calls.push(("SitesManager.getJavascriptTag", id));
    }
    let answers = client.bulk(&calls)?;
    let info = &answers[0];
    if !info.is_object() {
        return Err(api_error(format!("Matomo has no site {site}")));
    }
    let mut out = pick(info, &SITE_FIELDS);
    out["urls"] = json!(value::comma_list(&answers[1]));
    for (field, _, ours) in LIST_SETTINGS {
        out[ours] = json!(value::comma_list(&info[field]));
    }
    let mut answer = json!({ "siteId": site, "site": out });
    if tracking {
        answer["trackingCode"] = Value::String(value::text(&answers[2]["value"]));
    }
    Ok(answer)
}

/// What `manageSegments` and `manageAnnotations` do.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum RecordAction {
    List,
    Create,
    Update,
    Delete,
}

impl RecordAction {
    /// The name the tools give it.
    fn as_str(self) -> &'static str {
        match self {
            Self::List => "list",
            Self::Create => "create",
            Self::Update => "update",
            Self::Delete => "delete",
        }
    }
}

/// A segment's fields as `manageSegments` answers them.
const SEGMENT_FIELDS: [(&str, &str, Kind); 8] = [
    ("idsegment", "segmentId", Kind::Int),
    ("name", "name", Kind::Text),
    ("definition", "definition", Kind::Text),
    ("enable_only_idsite", "siteId", Kind::Int),
    ("auto_archive", "autoArchive", Kind::Flag),
    ("enable_all_users", "allUsers", Kind::Flag),
    ("login", "owner", Kind::Text),
    ("ts_last_edit", "updatedAt", Kind::Text),
];

/// `manageSegments`' input.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct ManageSegmentsInput {
    action: RecordAction,
    site_id: Option<Id>,
    segment_id: Option<Id>,
    name: Option<String>,
    definition: Option<String>,
    all_sites: Option<bool>,
    auto_archive: Option<bool>,
    all_users: Option<bool>,
}

/// Lists, creates, changes or deletes stored segments.
pub(crate) fn manage_segments(
    client: &mut Client<'_, impl Transport>,
    input: &ManageSegmentsInput,
) -> Result<ToolResponse, Failure> {
    let site = input
        .site_id
        .as_ref()
        .map(|id| id.parse("siteId"))
        .transpose()?;
    let segment = input
        .segment_id
        .as_ref()
        .map(|id| id.parse("segmentId"))
        .transpose()?;
    if input.all_sites == Some(true) && site.is_some() {
        return Err(invalid("give siteId or allSites, not both"));
    }
    if [&input.name, &input.definition]
        .into_iter()
        .flatten()
        .any(|text| text.trim().is_empty())
    {
        return Err(invalid("name and definition must not be blank"));
    }
    let action = input.action;
    match (action, segment) {
        (RecordAction::List, _) => {
            let query =
                site.map_or_else(Params::new, |site| params([("idSite", site.to_string())]));
            let all = client.call("SegmentEditor.getAll", &query)?;
            let segments = value::list(&all)
                .iter()
                .map(|segment| pick(segment, &SEGMENT_FIELDS))
                .collect::<Vec<_>>();
            structured(&json!({
                "action": action.as_str(),
                "count": segments.len(),
                "segments": segments,
            }))
        }
        (RecordAction::Create, Some(_)) => {
            Err(invalid("create makes a new segment: leave segmentId out"))
        }
        (RecordAction::Create, None) => {
            let (Some(name), Some(definition)) = (&input.name, &input.definition) else {
                return Err(invalid("create needs name and definition"));
            };
            let query = segment_params(
                name,
                definition,
                site.unwrap_or(0),
                input.auto_archive.unwrap_or(false),
                input.all_users.unwrap_or(false),
            );
            let answer = client.call("SegmentEditor.add", &query)?;
            let id = value::int(&answer["value"])
                .ok_or_else(|| upstream("no id for the new segment"))?;
            let stored = read_segment(client, id.to_string())?;
            structured(&json!({ "action": "create", "segment": stored }))
        }
        (RecordAction::Update | RecordAction::Delete, None) => Err(invalid(
            "update and delete need segmentId (action list lists them)",
        )),
        (RecordAction::Update | RecordAction::Delete, Some(id)) => {
            change_segment(client, input, site, id)
        }
    }
}

/// Changes or deletes the stored segment `id`.
fn change_segment(
    client: &mut Client<'_, impl Transport>,
    input: &ManageSegmentsInput,
    site: Option<u64>,
    id: u64,
) -> Result<ToolResponse, Failure> {
    let action = input.action;
    let current = client.call(
        "SegmentEditor.get",
        &params([("idSegment", id.to_string())]),
    )?;
    if !current.is_object() {
        return Err(api_error(format!(
            "Matomo has no segment {id} this token can see"
        )));
    }
    if action == RecordAction::Delete {
        client.call(
            "SegmentEditor.delete",
            &params([("idSegment", id.to_string())]),
        )?;
        return structured(&json!({
            "action": "delete",
            "segment": pick(&current, &SEGMENT_FIELDS),
        }));
    }
    let on_site = if input.all_sites == Some(true) {
        0
    } else {
        site.unwrap_or_else(|| {
            value::int(&current["enable_only_idsite"])
                .and_then(|id| u64::try_from(id).ok())
                .unwrap_or(0)
        })
    };
    let mut query = params([("idSegment", id.to_string())]);
    query.extend(segment_params(
        input
            .name
            .as_deref()
            .unwrap_or(&value::text(&current["name"])),
        input
            .definition
            .as_deref()
            .unwrap_or(&value::text(&current["definition"])),
        on_site,
        input
            .auto_archive
            .unwrap_or_else(|| value::flag(&current["auto_archive"])),
        input
            .all_users
            .unwrap_or_else(|| value::flag(&current["enable_all_users"])),
    ));
    client.call("SegmentEditor.update", &query)?;
    let stored = read_segment(client, id.to_string())?;
    structured(&json!({ "action": "update", "segment": stored }))
}

/// The parameters of `SegmentEditor.add` and `update`; site 0 is every
/// site.
fn segment_params(
    name: &str,
    definition: &str,
    site: u64,
    auto_archive: bool,
    all_users: bool,
) -> Params {
    let flag = |on: bool| if on { "1" } else { "0" }.to_owned();
    let mut query = params([
        ("name", name.trim().to_owned()),
        ("definition", definition.trim().to_owned()),
    ]);
    if site > 0 {
        query.push(("idSite".to_owned(), site.to_string()));
    }
    query.extend(params([
        ("autoArchive", flag(auto_archive)),
        ("enabledAllUsers", flag(all_users)),
    ]));
    query
}

/// A stored segment as the tool answers it.
fn read_segment(client: &mut Client<'_, impl Transport>, id: String) -> Result<Value, Failure> {
    let stored = client.call("SegmentEditor.get", &params([("idSegment", id)]))?;
    Ok(pick(&stored, &SEGMENT_FIELDS))
}

/// An annotation's fields as `manageAnnotations` answers them.
const NOTE_FIELDS: [(&str, &str, Kind); 6] = [
    ("idNote", "annotationId", Kind::Int),
    ("date", "date", Kind::Text),
    ("note", "note", Kind::Text),
    ("starred", "starred", Kind::Flag),
    ("user", "user", Kind::Text),
    ("canEditOrDelete", "canEdit", Kind::Flag),
];

/// `manageAnnotations`' input.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct ManageAnnotationsInput {
    action: RecordAction,
    site_id: Option<Id>,
    annotation_id: Option<Id>,
    date: Option<String>,
    note: Option<String>,
    starred: Option<bool>,
    period: Option<Period>,
    last_n: Option<u32>,
}

/// Lists, adds, changes or deletes the notes on a site's graphs.
pub(crate) fn manage_annotations(
    client: &mut Client<'_, impl Transport>,
    input: &ManageAnnotationsInput,
) -> Result<ToolResponse, Failure> {
    let note_id = input
        .annotation_id
        .as_ref()
        .map(|id| id.parse("annotationId"))
        .transpose()?;
    let action = input.action;
    if let Some(date) = &input.date
        && iso_day(date).is_none()
        && !(action == RecordAction::List && matches!(date.as_str(), "today" | "yesterday"))
    {
        return Err(invalid(format!("date {date:?} must be YYYY-MM-DD")));
    }
    if input
        .note
        .as_ref()
        .is_some_and(|note| note.trim().is_empty())
    {
        return Err(invalid("note must not be blank"));
    }
    match (action, note_id) {
        (RecordAction::Create, Some(_)) => {
            return Err(invalid("create adds a new note: leave annotationId out"));
        }
        (RecordAction::Create, None) if input.date.is_none() || input.note.is_none() => {
            return Err(invalid("create needs date and note"));
        }
        (RecordAction::Update | RecordAction::Delete, None) => {
            return Err(invalid(
                "update and delete need annotationId (action list lists them)",
            ));
        }
        _ => {}
    }
    let site = client.site(input.site_id.as_ref())?;
    let mut query = params([("idSite", site.to_string())]);
    if let Some(id) = note_id {
        query.push(("idNote".to_owned(), id.to_string()));
    }
    let method = match action {
        RecordAction::List => {
            if let Some(date) = &input.date {
                query.push(("date".to_owned(), date.clone()));
            }
            if let Some(period) = input.period {
                query.push(("period".to_owned(), period.as_str().to_owned()));
            }
            if let Some(last) = input.last_n {
                query.push(("lastN".to_owned(), last.to_string()));
            }
            let all = client.call("Annotations.getAll", &query)?;
            let notes = value::list(&all)
                .iter()
                .flat_map(value::list)
                .map(|note| pick(&note, &NOTE_FIELDS))
                .collect::<Vec<_>>();
            return structured(&json!({
                "action": action.as_str(),
                "siteId": site,
                "count": notes.len(),
                "annotations": notes,
            }));
        }
        RecordAction::Create => "Annotations.add",
        RecordAction::Update => "Annotations.save",
        RecordAction::Delete => "Annotations.delete",
    };
    if action != RecordAction::Delete {
        if let Some(date) = &input.date {
            query.push(("date".to_owned(), date.clone()));
        }
        if let Some(note) = &input.note {
            query.push(("note".to_owned(), note.trim().to_owned()));
        }
        if let Some(starred) = input.starred {
            query.push(("starred".to_owned(), u8::from(starred).to_string()));
        }
    }
    let answer = client.call(method, &query)?;
    let mut out = json!({ "action": action.as_str(), "siteId": site });
    if action == RecordAction::Delete {
        out["annotationId"] = json!(note_id);
    } else {
        out["annotation"] = pick(&answer, &NOTE_FIELDS);
    }
    structured(&out)
}
