// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! Google Ads through Google sign-in: the accounts a user can reach, GAQL
//! queries, performance reports, campaign and keyword changes, keyword
//! ideas and new search campaigns, over the Google Ads API's REST
//! interface.
//!
//! The host adds the OAuth access token after a request leaves the
//! component, so this code never sees it. Since September 2026 the API
//! needs no developer token: access levels belong to the Google Cloud
//! project of the OAuth client.

use std::str::FromStr;

use mesher_connectors_kit::{Failure, HostSettings, HostTransport, Settings, Transport, finish};
use mesher_sdk::http::Request;
use mesher_sdk::skills::Skills;
use mesher_sdk::{Connector, ConnectorError, ToolRequest, ToolResponse};
use serde::Serialize;

mod tools;
mod wire;

mesher_sdk::manifest!("manifest.json");
mesher_sdk::skills!("skills");

/// The API's base URL unless the `base_url` input says otherwise.
pub const DEFAULT_BASE_URL: &str = "https://googleads.googleapis.com";

/// The API version every request asks for.
pub const API_VERSION: &str = "v26";

/// The name tool errors give the API.
const PROVIDER: &str = "Google Ads";

/// The connector.
#[derive(Debug)]
pub struct GoogleAds;

impl Connector for GoogleAds {
    fn call_tool(request: ToolRequest) -> Result<ToolResponse, ConnectorError> {
        finish(run(&request, &mut HostTransport, &HostSettings))
    }

    fn skills() -> &'static Skills {
        &SKILLS
    }
}

mesher_sdk::export_connector!(GoogleAds);

/// The tools, by name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tool {
    ListAccounts,
    Query,
    PerformanceReport,
    UpdateCampaign,
    ManageKeywords,
    KeywordIdeas,
    CreateSearchCampaign,
    Mutate,
}

impl FromStr for Tool {
    type Err = ConnectorError;

    fn from_str(name: &str) -> Result<Self, Self::Err> {
        match name {
            "listAccounts" => Ok(Self::ListAccounts),
            "query" => Ok(Self::Query),
            "performanceReport" => Ok(Self::PerformanceReport),
            "updateCampaign" => Ok(Self::UpdateCampaign),
            "manageKeywords" => Ok(Self::ManageKeywords),
            "keywordIdeas" => Ok(Self::KeywordIdeas),
            "createSearchCampaign" => Ok(Self::CreateSearchCampaign),
            "mutate" => Ok(Self::Mutate),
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
    let api = Api::new(settings);
    match tool {
        Tool::ListAccounts => tools::accounts::list_accounts(&api, transport, &request.json()?),
        Tool::Query => tools::query::query(&api, transport, &request.json()?),
        Tool::PerformanceReport => tools::report::report(&api, transport, &request.json()?),
        Tool::UpdateCampaign => tools::campaigns::update(&api, transport, &request.json()?),
        Tool::ManageKeywords => tools::keywords::manage(&api, transport, &request.json()?),
        Tool::KeywordIdeas => tools::ideas::keyword_ideas(&api, transport, &request.json()?),
        Tool::CreateSearchCampaign => {
            tools::create::create_search_campaign(&api, transport, &request.json()?)
        }
        Tool::Mutate => tools::mutate::mutate(&api, transport, &request.json()?),
    }
}

/// Where the API is and the accounts calls default to.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Api {
    base: String,
    customer_id: Option<String>,
    login_customer_id: Option<String>,
}

/// The account a call works on, and the manager it signs in through.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Account {
    /// The customer id, digits only.
    id: String,
    /// The `login-customer-id` header: a manager above `id`, digits only.
    login: Option<String>,
}

impl Api {
    fn new(settings: &impl Settings) -> Self {
        Self {
            base: settings.base_url("base_url", DEFAULT_BASE_URL),
            customer_id: settings.value("customer_id"),
            login_customer_id: settings.value("login_customer_id"),
        }
    }

    /// The account a call names, else the `customer_id` input, signed in
    /// through the manager the call names, else the `login_customer_id`
    /// input.
    fn account(&self, customer: Option<&str>, login: Option<&str>) -> Result<Account, Failure> {
        let id = customer
            .or(self.customer_id.as_deref())
            .ok_or_else(|| {
                tools::invalid(
                    "no customerId: pass one or set the customer_id input (listAccounts lists the accounts you can reach)",
                )
            })?;
        let login = login.or(self.login_customer_id.as_deref());
        Ok(Account {
            id: tools::customer_id(id, "customerId")?,
            login: login
                .map(|login| tools::customer_id(login, "loginCustomerId"))
                .transpose()?,
        })
    }

    /// The absolute URL of `path` under the versioned base URL.
    fn url(&self, path: &str) -> String {
        format!("{}/{API_VERSION}{path}", self.base)
    }

    /// A GET of `path`, signed in as the user alone (no manager).
    fn get(&self, path: &str) -> Request {
        Request::get(self.url(path)).header("accept", "application/json")
    }

    /// A POST of `body` as JSON to `method` of `account`, such as
    /// `/googleAds:search` or `:generateKeywordIdeas`.
    ///
    /// # Panics
    ///
    /// Never: every body is a derived `Serialize` of strings, numbers and
    /// JSON values, which always encodes.
    fn post(&self, account: &Account, method: &str, body: &impl Serialize) -> Request {
        let request = Request::post(self.url(&format!("/customers/{}{method}", account.id)))
            .json(body)
            .expect("request bodies always encode as JSON");
        signed_in(request, account)
    }
}

/// `request` accepting JSON, through `account`'s manager if it has one.
fn signed_in(request: Request, account: &Account) -> Request {
    let request = request.header("accept", "application/json");
    match &account.login {
        Some(login) => request.header("login-customer-id", login),
        None => request,
    }
}

#[cfg(test)]
mod tests;
