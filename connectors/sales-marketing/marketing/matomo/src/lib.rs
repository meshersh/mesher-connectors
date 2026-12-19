// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! Matomo (Cloud or self-hosted, 5.4 and later) through its Reporting API at
//! `<instance>/index.php?module=API`: sites, a period's visits, pageviews,
//! conversions and revenue against the period before, any report (pages,
//! channels, campaigns, events, products, custom reports and dimensions),
//! the visitor log and real-time counters, goals and ecommerce, and managing
//! sites, goals, segments and annotations.
//!
//! The host adds the user's `token_auth` as `Authorization: Bearer <token>`
//! after a request leaves the component, so this code never sees it. Matomo
//! reads that header since 5.4.0 and counts it as a secure request.

use std::fmt::Write as _;
use std::str::FromStr;

use mesher_connectors_kit::{
    Failure, HostSettings, HostTransport, Settings, Transport, cut, encode, finish, refusal,
};
use mesher_sdk::http::{Method, Request};
use mesher_sdk::skills::Skills;
use mesher_sdk::{Connector, ConnectorError, ToolRequest, ToolResponse};
use serde::Deserialize;
use serde_json::Value;

mod admin;
mod goals;
mod period;
mod reports;
mod value;
mod visitors;

mesher_sdk::manifest!("manifest.json");
mesher_sdk::skills!("skills");

/// Where the API is unless the `base_url` input says otherwise:
/// `{instance}` stands for a Matomo Cloud account named by the `instance`
/// input.
pub const DEFAULT_BASE_URL: &str = "https://{instance}.matomo.cloud";

/// What `{instance}` in the base URL stands for.
const INSTANCE_SLOT: &str = "{instance}";

/// The `User-Agent` every request carries.
pub const USER_AGENT: &str = concat!(
    "mesher-matomo/",
    env!("CARGO_PKG_VERSION"),
    " (+https://github.com/meshersh/mesher-connectors)"
);

/// The name tool errors give the API.
const PROVIDER: &str = "Matomo";

/// The most sites an error lists when a call must name one.
const MAX_CHOICES: usize = 20;

/// The connector.
#[derive(Debug)]
pub struct Matomo;

impl Connector for Matomo {
    fn call_tool(request: ToolRequest) -> Result<ToolResponse, ConnectorError> {
        finish(run(&request, &mut HostTransport, &HostSettings))
    }

    fn skills() -> &'static Skills {
        &SKILLS
    }
}

mesher_sdk::export_connector!(Matomo);

/// The tools, by name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tool {
    ListSites,
    GetOverview,
    GetReport,
    ListReports,
    GetVisitorLog,
    GetGoals,
    ManageGoals,
    ManageSegments,
    ManageSites,
    ManageAnnotations,
}

impl FromStr for Tool {
    type Err = ConnectorError;

    fn from_str(name: &str) -> Result<Self, Self::Err> {
        match name {
            "listSites" => Ok(Self::ListSites),
            "getOverview" => Ok(Self::GetOverview),
            "getReport" => Ok(Self::GetReport),
            "listReports" => Ok(Self::ListReports),
            "getVisitorLog" => Ok(Self::GetVisitorLog),
            "getGoals" => Ok(Self::GetGoals),
            "manageGoals" => Ok(Self::ManageGoals),
            "manageSegments" => Ok(Self::ManageSegments),
            "manageSites" => Ok(Self::ManageSites),
            "manageAnnotations" => Ok(Self::ManageAnnotations),
            other => Err(ConnectorError::NotFound(format!("no tool {other}"))),
        }
    }
}

/// Runs the tool `request` names.
fn run(
    request: &ToolRequest,
    transport: &mut impl Transport,
    settings: &impl Settings,
) -> Result<ToolResponse, Failure> {
    let tool: Tool = request.tool.parse()?;
    let api = Api::new(settings)?;
    let mut client = Client {
        api: &api,
        transport,
        default_site: settings.value("site"),
    };
    match tool {
        Tool::ListSites => admin::list_sites(&mut client, &request.json()?),
        Tool::GetOverview => reports::get_overview(&mut client, &request.json()?),
        Tool::GetReport => reports::get_report(&mut client, &request.json()?),
        Tool::ListReports => reports::list_reports(&mut client, &request.json()?),
        Tool::GetVisitorLog => visitors::get_visitor_log(&mut client, &request.json()?),
        Tool::GetGoals => goals::get_goals(&mut client, &request.json()?),
        Tool::ManageGoals => goals::manage_goals(&mut client, &request.json()?),
        Tool::ManageSegments => admin::manage_segments(&mut client, &request.json()?),
        Tool::ManageSites => admin::manage_sites(&mut client, &request.json()?),
        Tool::ManageAnnotations => admin::manage_annotations(&mut client, &request.json()?),
    }
}

/// Where the API is.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Api {
    /// The instance's address, such as `https://acme.matomo.cloud`, without
    /// a trailing slash.
    base: String,
}

impl Api {
    /// The instance the `base_url` input, else the `instance` input, names.
    ///
    /// # Errors
    ///
    /// [`Failure::Connector`] when no instance is set or it is not an https
    /// address.
    fn new(settings: &impl Settings) -> Result<Self, Failure> {
        let base = settings.base_url("base_url", DEFAULT_BASE_URL);
        if !base.contains(INSTANCE_SLOT) {
            return Ok(Self { base });
        }
        let Some(instance) = settings.value("instance") else {
            return Err(invalid(
                "the instance input is not set: run mesher matomo auth login and give your \
                 Matomo address, such as https://acme.matomo.cloud or \
                 https://analytics.example.com",
            ));
        };
        Ok(Self {
            base: instance_base(&instance, &base)?,
        })
    }

    /// A POST of the API method `method` with `params` as a form.
    fn request(&self, method: &str, params: &Params) -> Request {
        let url = format!(
            "{}/index.php?module=API&method={}&format=JSON",
            self.base,
            encode(method)
        );
        Request::new(Method::Post, url)
            .header("accept", "application/json")
            .header("content-type", "application/x-www-form-urlencoded")
            .header("user-agent", USER_AGENT)
            .body(form(params))
    }
}

/// The instance's address from `instance`: a Matomo Cloud account (`acme`,
/// filled into `template`), a host (`analytics.example.com`) or an https
/// URL, with any `index.php`, query or trailing slash left out.
///
/// # Errors
///
/// [`Failure::Connector`] for a plain http address or one with characters a
/// host cannot have.
fn instance_base(instance: &str, template: &str) -> Result<String, Failure> {
    let lower = instance.to_ascii_lowercase();
    if lower.starts_with("http://") {
        return Err(invalid(format!(
            "the instance input {instance:?} uses plain http: Matomo must be reached over https"
        )));
    }
    let rest = if lower.starts_with("https://") {
        &instance["https://".len()..]
    } else {
        instance
    };
    let rest = rest.split(['?', '#']).next().unwrap_or_default();
    let rest = rest.trim_end_matches('/');
    let rest = rest.strip_suffix("/index.php").unwrap_or(rest);
    let rest = rest.trim_end_matches('/');
    let (host, path) = rest.split_once('/').unwrap_or((rest, ""));
    let host = host.to_ascii_lowercase();
    let valid = !host.is_empty()
        && host
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b':'));
    if !valid || path.contains(char::is_whitespace) {
        return Err(invalid(format!(
            "the instance input {instance:?} is not a Matomo address: give one such as \
             https://acme.matomo.cloud or https://analytics.example.com/matomo"
        )));
    }
    if host.contains('.') || host.contains(':') {
        let mut base = format!("https://{host}");
        if !path.is_empty() {
            let _ = write!(base, "/{path}");
        }
        Ok(base)
    } else {
        Ok(template.replace(INSTANCE_SLOT, &host))
    }
}

/// An API call's parameters, in order.
type Params = Vec<(String, String)>;

/// `pairs` as [`Params`].
fn params<'a>(pairs: impl IntoIterator<Item = (&'a str, String)>) -> Params {
    pairs
        .into_iter()
        .map(|(key, value)| (key.to_owned(), value))
        .collect()
}

/// `params` form-encoded.
fn form(params: &Params) -> String {
    params
        .iter()
        .map(|(key, value)| format!("{}={}", encode(key), encode(value)))
        .collect::<Vec<_>>()
        .join("&")
}

/// The API, the transport and the default site, for one tool call.
struct Client<'a, T: Transport> {
    api: &'a Api,
    transport: &'a mut T,
    default_site: Option<String>,
}

impl<T: Transport> Client<'_, T> {
    /// The answer of `method` with `params`.
    ///
    /// # Errors
    ///
    /// [`Failure::Api`] when Matomo refuses, whatever the status, and
    /// [`Failure::Connector`] when the request fails or the answer is not
    /// JSON.
    fn call(&mut self, method: &str, params: &Params) -> Result<Value, Failure> {
        let response = self.transport.send(self.api.request(method, params))?;
        answer(&response)
    }

    /// The answers of several calls made in one `API.getBulkRequest`, in
    /// order.
    ///
    /// # Errors
    ///
    /// As [`Client::call`], and [`Failure::Api`] when any one call is
    /// refused, naming its method.
    fn bulk(&mut self, calls: &[(&str, Params)]) -> Result<Vec<Value>, Failure> {
        let urls = calls
            .iter()
            .enumerate()
            .map(|(at, (method, params))| {
                let url = format!("method={}&{}", encode(method), form(params));
                (format!("urls[{at}]"), url)
            })
            .collect();
        let answers = self.call("API.getBulkRequest", &urls)?;
        bulk_answers(answers, calls)
    }

    /// The site `given` names, else the `site` input, else the only site
    /// the token can see.
    ///
    /// # Errors
    ///
    /// [`Failure::Connector`] for an id that is not a positive number, and
    /// [`Failure::Api`] when the token sees no site or several (listing
    /// them).
    fn site(&mut self, given: Option<&Id>) -> Result<u64, Failure> {
        if let Some(id) = given {
            return id.parse("siteId");
        }
        if let Some(site) = self.default_site.clone() {
            return Id::Text(site).parse("the site input");
        }
        let sites = self.call(
            "SitesManager.getSitesWithAtLeastViewAccess",
            &params([("limit", (MAX_CHOICES + 1).to_string())]),
        )?;
        let sites = value::list(&sites);
        match sites.as_slice() {
            [site] => value::int(&site["idsite"])
                .and_then(|id| u64::try_from(id).ok())
                .ok_or_else(|| upstream("a site without an id")),
            [] => Err(api_error(
                "this token can see no site: ask a Matomo admin for view access",
            )),
            several => {
                let choices = several
                    .iter()
                    .take(MAX_CHOICES)
                    .map(|site| {
                        format!(
                            "{} ({})",
                            value::text(&site["idsite"]),
                            value::text(&site["name"])
                        )
                    })
                    .collect::<Vec<_>>()
                    .join(", ");
                let more = if several.len() > MAX_CHOICES {
                    ", …"
                } else {
                    ""
                };
                Err(api_error(format!(
                    "name the site with siteId: {choices}{more} (listSites lists them)"
                )))
            }
        }
    }
}

/// What Matomo answered: its JSON, or the refusal in it.
///
/// # Errors
///
/// [`Failure::Api`] for a status outside 2xx or a body of `{"result":
/// "error"}` (Matomo sends some refusals with 200), and
/// [`Failure::Connector`] when the body is not JSON.
fn answer(response: &mesher_sdk::http::Response) -> Result<Value, Failure> {
    if !(200..300).contains(&response.status) {
        return Err(Failure::Api(ToolResponse::error(refusal(
            PROVIDER, response,
        ))));
    }
    let body: Value = serde_json::from_slice(&response.body).map_err(|_| {
        let start = String::from_utf8_lossy(&response.body);
        upstream(format!(
            "an answer that is not JSON ({}): is the instance input the address of your \
             Matomo, where index.php is?",
            cut(start.trim(), 80)
        ))
    })?;
    match refused(&body) {
        Some(message) => Err(api_error(format!(
            "{PROVIDER} answered {}: {message}",
            response.status
        ))),
        None => Ok(body),
    }
}

/// The message of a `{"result": "error"}` body.
fn refused(body: &Value) -> Option<String> {
    (body.get("result").and_then(Value::as_str) == Some("error"))
        .then(|| value::text(&body["message"]))
}

/// The answers of a bulk request, one per call.
///
/// # Errors
///
/// [`Failure::Api`] when one call was refused, and [`Failure::Connector`]
/// when the answer is not one item per call.
fn bulk_answers(answers: Value, calls: &[(&str, Params)]) -> Result<Vec<Value>, Failure> {
    let Value::Array(answers) = answers else {
        return Err(upstream("a bulk answer that is not a list"));
    };
    if answers.len() != calls.len() {
        return Err(upstream(format!(
            "{} answers to {} calls",
            answers.len(),
            calls.len()
        )));
    }
    for (answer, (method, _)) in answers.iter().zip(calls) {
        if let Some(message) = refused(answer) {
            return Err(api_error(format!(
                "{PROVIDER} answered 200: {message} ({method})"
            )));
        }
    }
    Ok(answers)
}

/// An id the agent gave: a number or a string of digits.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(untagged)]
enum Id {
    Number(i64),
    Text(String),
}

impl Id {
    /// The id, a positive number.
    ///
    /// # Errors
    ///
    /// [`Failure::Connector`] when it is not one; `field` names it.
    fn parse(&self, field: &str) -> Result<u64, Failure> {
        let id = match self {
            Self::Number(id) => u64::try_from(*id).ok(),
            Self::Text(text) => text.trim().parse().ok(),
        };
        id.filter(|id| *id > 0)
            .ok_or_else(|| invalid(format!("{field} must be a positive number, not {self:?}")))
    }
}

/// A refusal of the agent's input, before anything is sent.
fn invalid(message: impl Into<String>) -> Failure {
    Failure::Connector(ConnectorError::InvalidInput(message.into()))
}

/// An answer that could not be read.
fn upstream(what: impl Into<String>) -> Failure {
    Failure::Connector(ConnectorError::Upstream(format!(
        "{PROVIDER} sent {}",
        what.into()
    )))
}

/// A tool error that says why, for the model to act on.
fn api_error(message: impl Into<String>) -> Failure {
    Failure::Api(ToolResponse::error(message.into()))
}

#[cfg(test)]
mod tests;
