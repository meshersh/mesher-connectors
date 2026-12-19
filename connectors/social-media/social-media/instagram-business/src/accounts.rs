// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! `listAccounts` and `lookupAccount`: the Instagram professional accounts
//! a token reaches, the account a tool acts as when the call names none,
//! and another business or creator account found by username (business
//! discovery).

use mesher_connectors_kit::{Failure, Transport, structured};
use mesher_sdk::ToolResponse;
use serde::{Deserialize, Serialize};

use crate::media::{Media, media_list};
use crate::{
    Api, Data, List, Paging, attempt, call, cursor, decode, ig_id, limit, tool_error, username,
};

/// The profile fields of an account.
const PROFILE_FIELDS: &str = "id,username,name,biography,website,followers_count,follows_count,media_count,profile_picture_url";

/// The fields of another account's media read through business discovery.
const DISCOVERY_MEDIA_FIELDS: &str = "id,caption,media_type,media_product_type,media_url,thumbnail_url,permalink,timestamp,like_count,comments_count,view_count";

/// How many accounts one request lists: more than anyone manages.
const ACCOUNTS_PAGE: &str = "100";

/// The recent posts `lookupAccount` returns unless a call says, and at most.
const DEFAULT_LOOKUP: usize = 12;
const MAX_LOOKUP: usize = 100;

/// What to say when a token reaches no account.
const NO_ACCOUNT: &str = "No Instagram professional account found for this token: link the account to a Facebook Page you manage and sign in again, or paste a system-user token from your Meta app's Instagram API setup with Unified login";

/// `listAccounts`' input: nothing.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ListAccounts {}

#[derive(Debug, Deserialize)]
struct RawAccount {
    id: String,
    username: Option<String>,
    name: Option<String>,
    biography: Option<String>,
    website: Option<String>,
    followers_count: Option<u64>,
    follows_count: Option<u64>,
    media_count: Option<u64>,
    profile_picture_url: Option<String>,
}

/// A Facebook Page, with the Instagram account linked to it.
#[derive(Debug, Deserialize)]
struct RawPage {
    id: String,
    name: Option<String>,
    instagram_business_account: Option<RawAccount>,
}

impl RawPage {
    fn account(self) -> Option<Account> {
        let account = self.instagram_business_account?;
        Some(Account {
            page_id: Some(self.id),
            page_name: self.name,
            ..Account::from(account)
        })
    }
}

/// An Instagram professional account.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Account {
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub username: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    biography: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    website: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    followers: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    follows: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    media_count: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    profile_picture_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    page_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    page_name: Option<String>,
}

impl From<RawAccount> for Account {
    fn from(raw: RawAccount) -> Self {
        Self {
            id: raw.id,
            username: raw.username,
            name: raw.name,
            biography: raw.biography,
            website: raw.website,
            followers: raw.followers_count,
            follows: raw.follows_count,
            media_count: raw.media_count,
            profile_picture_url: raw.profile_picture_url,
            page_id: None,
            page_name: None,
        }
    }
}

/// Where accounts were found.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Source {
    /// The accounts a business gave a system-user token (Unified Login).
    Assigned,
    /// The accounts linked to the Pages a user manages (Facebook Login).
    Pages,
    /// A Page token's own linked account.
    Page,
}

impl Source {
    /// The accounts this way finds, or what Graph's refusal said.
    fn read(
        self,
        api: &Api,
        transport: &mut impl Transport,
        fields: &str,
    ) -> Result<Result<Vec<Account>, String>, Failure> {
        let linked = format!("id,name,instagram_business_account{{{fields}}}");
        let request = match self {
            Self::Assigned => api.get(
                "me/assigned_instagram_accounts",
                vec![
                    ("fields", Some(fields.to_owned())),
                    ("limit", Some(ACCOUNTS_PAGE.into())),
                ],
            ),
            Self::Pages => api.get(
                "me/accounts",
                vec![
                    ("fields", Some(linked)),
                    ("limit", Some(ACCOUNTS_PAGE.into())),
                ],
            ),
            Self::Page => api.get("me", vec![("fields", Some(linked))]),
        };
        let body = match attempt(transport, request)? {
            Ok(body) => body,
            Err(refusal) => return Ok(Err(refusal)),
        };
        Ok(Ok(match self {
            Self::Assigned => decode::<Data<RawAccount>>(&body)?
                .data
                .into_iter()
                .map(Account::from)
                .collect(),
            Self::Pages => decode::<Data<RawPage>>(&body)?
                .data
                .into_iter()
                .filter_map(RawPage::account)
                .collect(),
            Self::Page => decode::<RawPage>(&body)?.account().into_iter().collect(),
        }))
    }
}

/// The accounts a token reaches, and where they were found.
struct Found {
    source: Option<Source>,
    accounts: Vec<Account>,
}

/// Finds the token's accounts with `fields`: those assigned to a
/// system-user token, else those linked to the user's Pages, else a Page
/// token's own. Each kind of token is refused (or finds none) the other
/// ways, so a tool error comes only when every way was refused.
fn find(api: &Api, transport: &mut impl Transport, fields: &str) -> Result<Found, Failure> {
    let mut refusals: Vec<String> = Vec::new();
    let mut answered = false;
    for source in [Source::Assigned, Source::Pages, Source::Page] {
        match source.read(api, transport, fields)? {
            Ok(accounts) if !accounts.is_empty() => {
                return Ok(Found {
                    source: Some(source),
                    accounts,
                });
            }
            Ok(_) => answered = true,
            Err(refusal) if refusals.contains(&refusal) => {}
            Err(refusal) => refusals.push(refusal),
        }
    }
    if answered {
        Ok(Found {
            source: None,
            accounts: Vec::new(),
        })
    } else {
        Err(tool_error(refusals.join(" / ")))
    }
}

/// The account a tool acts as: `given` (checked), else the only account
/// the token reaches.
pub fn account_id(
    api: &Api,
    transport: &mut impl Transport,
    given: Option<&str>,
) -> Result<String, Failure> {
    if let Some(given) = given {
        return Ok(ig_id(given, "accountId")?.to_owned());
    }
    let mut accounts = find(api, transport, "id,username")?.accounts;
    match accounts.len() {
        0 => Err(tool_error(NO_ACCOUNT)),
        1 => Ok(accounts.remove(0).id),
        _ => Err(tool_error(format!(
            "This token reaches several Instagram accounts: pass accountId, one of {}",
            accounts
                .iter()
                .map(|account| match &account.username {
                    Some(name) => format!("{} (@{name})", account.id),
                    None => account.id.clone(),
                })
                .collect::<Vec<_>>()
                .join(", ")
        ))),
    }
}

#[derive(Debug, Serialize)]
struct AccountList {
    #[serde(skip_serializing_if = "Option::is_none")]
    source: Option<Source>,
    count: usize,
    accounts: Vec<Account>,
    #[serde(skip_serializing_if = "Option::is_none")]
    hint: Option<&'static str>,
}

/// The accounts the token reaches, with their profiles.
pub fn list_accounts(
    api: &Api,
    transport: &mut impl Transport,
    _input: &ListAccounts,
) -> Result<ToolResponse, Failure> {
    let found = find(api, transport, PROFILE_FIELDS)?;
    structured(&AccountList {
        source: found.source,
        count: found.accounts.len(),
        hint: found.accounts.is_empty().then_some(NO_ACCOUNT),
        accounts: found.accounts,
    })
}

/// `lookupAccount`'s input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct LookupAccount {
    username: String,
    account_id: Option<String>,
    limit: Option<usize>,
    after: Option<String>,
}

#[derive(Debug, Deserialize)]
struct Discovery {
    business_discovery: Discovered,
}

#[derive(Debug, Deserialize)]
struct Discovered {
    #[serde(flatten)]
    account: RawAccount,
    media: Option<List>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct LookedUp {
    account_id: String,
    account: Account,
    count: usize,
    media: Vec<Media>,
    #[serde(skip_serializing_if = "Option::is_none")]
    next: Option<String>,
}

/// Another business or creator account's profile and its recent posts.
pub fn lookup_account(
    api: &Api,
    transport: &mut impl Transport,
    input: &LookupAccount,
) -> Result<ToolResponse, Failure> {
    let name = username(&input.username, "username")?;
    let limit = limit(input.limit, DEFAULT_LOOKUP, MAX_LOOKUP, "limit")?;
    let after = cursor(input.after.as_deref())?.map_or_default(|after| format!(".after({after})"));
    let account_id = account_id(api, transport, input.account_id.as_deref())?;
    let fields = format!(
        "business_discovery.username({name}){{{PROFILE_FIELDS},media{after}.limit({limit}){{{DISCOVERY_MEDIA_FIELDS}}}}}"
    );
    let found: Discovery = call(
        transport,
        api.get(&account_id, vec![("fields", Some(fields))]),
    )?;
    let (media, next) = match found.business_discovery.media {
        Some(list) => {
            let full = list.data.len() == limit;
            (list.data, Paging::after(list.paging, full))
        }
        None => (Vec::new(), None),
    };
    let media = media_list(media)?;
    structured(&LookedUp {
        account_id,
        account: Account::from(found.business_discovery.account),
        count: media.len(),
        media,
        next,
    })
}
