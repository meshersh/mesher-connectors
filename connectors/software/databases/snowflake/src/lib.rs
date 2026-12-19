// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! Snowflake through its SQL API v2 at
//! `https://<account>.snowflakecomputing.com/api/v2/statements`: runs of
//! one statement or several (a transaction) that wait for the statement,
//! read every result partition it needs and answer typed rows, cancels, and
//! the catalog (databases, warehouses, schemas, tables and views, a table's
//! columns) through `SHOW` and `DESCRIBE`, which need no warehouse.
//!
//! The host adds the user's programmatic access token as `Authorization:
//! Bearer <token>` after a request leaves the component, so this code never
//! sees it. Snowflake refuses with `{"code", "message", "sqlState"}` (tool
//! errors quote the message and code), and an account identifier it does
//! not know answers a 404 web page on every path.

use std::fmt::Write as _;
use std::io::Read as _;
use std::str::FromStr;
use std::time::Duration;

use mesher_connectors_kit::{
    Failure, HostSettings, HostTransport, MAX_ERROR_CHARS, Settings, Transport, cut, encode,
    finish, structured,
};
use mesher_sdk::http::{Method, Request, Response};
use mesher_sdk::skills::Skills;
use mesher_sdk::{Connector, ConnectorError, ToolRequest, ToolResponse};
use serde_json::{Map, Value};

mod catalog;
mod names;
mod query;
mod statements;
mod values;

mesher_sdk::manifest!("manifest.json");
mesher_sdk::skills!("skills");

/// Where Snowflake is unless the `base_url` input says otherwise:
/// `{account}` stands for the account identifier in the `account` input.
pub const DEFAULT_BASE_URL: &str = "https://{account}.snowflakecomputing.com";

/// What `{account}` in the base URL stands for.
const ACCOUNT_SLOT: &str = "{account}";

/// The domain of Snowflake's account hosts, and of those in China.
const DOMAIN: &str = ".snowflakecomputing.com";
const CHINA_DOMAIN: &str = ".snowflakecomputing.cn";

/// The `User-Agent` every request carries (Snowflake requires one).
pub const USER_AGENT: &str = concat!(
    "mesher-snowflake/",
    env!("CARGO_PKG_VERSION"),
    " (+https://github.com/meshersh/mesher-connectors)"
);

/// The name tool errors give the API.
const PROVIDER: &str = "Snowflake";

/// Where users learn to make a programmatic access token.
const KEY_PAGE: &str = "https://docs.snowflake.com/en/user-guide/programmatic-access-tokens";

/// The connector.
#[derive(Debug)]
pub struct Snowflake;

impl Connector for Snowflake {
    fn call_tool(request: ToolRequest) -> Result<ToolResponse, ConnectorError> {
        finish(run(&request, &mut HostTransport, &HostSettings, &mut Sleep))
    }

    fn skills() -> &'static Skills {
        &SKILLS
    }
}

mesher_sdk::export_connector!(Snowflake);

/// Waits between checks of a running statement.
pub trait Pause {
    /// Waits `seconds`.
    fn pause(&mut self, seconds: u64);
}

/// The real wait, on the component's clock.
#[derive(Debug, Clone, Copy, Default)]
pub struct Sleep;

impl Pause for Sleep {
    fn pause(&mut self, seconds: u64) {
        std::thread::sleep(Duration::from_secs(seconds));
    }
}

/// The tools, by name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tool {
    RunQuery,
    CancelQuery,
    ListObjects,
    DescribeTable,
}

impl FromStr for Tool {
    type Err = ConnectorError;

    fn from_str(name: &str) -> Result<Self, Self::Err> {
        match name {
            "runQuery" => Ok(Self::RunQuery),
            "cancelQuery" => Ok(Self::CancelQuery),
            "listObjects" => Ok(Self::ListObjects),
            "describeTable" => Ok(Self::DescribeTable),
            other => Err(ConnectorError::NotFound(format!("no tool {other}"))),
        }
    }
}

/// Runs the tool `request` names; `pause` waits between checks of a
/// statement.
fn run(
    request: &ToolRequest,
    transport: &mut impl Transport,
    settings: &impl Settings,
    pause: &mut dyn Pause,
) -> Result<ToolResponse, Failure> {
    let tool: Tool = request.tool.parse()?;
    let default = |input: &str| -> Result<Option<String>, Failure> {
        let given = settings.value(input);
        Ok(
            names::single(&format!("the {input} input"), given.as_ref())?
                .map(|part| part.resolved()),
        )
    };
    let mut client = Client {
        base: base(settings)?,
        transport,
        pause,
        waited: 0,
        warehouse: default("warehouse")?,
        role: default("role")?,
    };
    let answer = match tool {
        Tool::RunQuery => query::run_query(&mut client, &request.json()?),
        Tool::CancelQuery => query::cancel_query(&mut client, &request.json()?),
        Tool::ListObjects => catalog::list_objects(&mut client, &request.json()?),
        Tool::DescribeTable => catalog::describe_table(&mut client, &request.json()?),
    }?;
    structured(&Value::Object(answer))
}

/// The account's address: the `base_url` input, else the `account` input
/// filled into it.
///
/// # Errors
///
/// [`Failure::Connector`] when no account is set or it is not an account
/// identifier.
fn base(settings: &impl Settings) -> Result<String, Failure> {
    let base = settings.base_url("base_url", DEFAULT_BASE_URL);
    if !base.contains(ACCOUNT_SLOT) {
        return Ok(base);
    }
    let Some(account) = settings.value("account") else {
        return Err(invalid(
            "the account input is not set: run mesher snowflake auth login and give your account \
             identifier, such as myorg-myaccount",
        ));
    };
    let host = host_of(&account)?;
    Ok(match host.strip_suffix(DOMAIN) {
        Some(identifier) => base.replace(ACCOUNT_SLOT, identifier),
        None => base
            .replace(&format!("{ACCOUNT_SLOT}{DOMAIN}"), &host)
            .replace(
                ACCOUNT_SLOT,
                host.strip_suffix(CHINA_DOMAIN).unwrap_or(&host),
            ),
    })
}

/// The host of the account `given` names: an account identifier
/// (`myorg-myaccount`, `myorg.myaccount`, `myorg_name-my_account`), an
/// account locator with its region (`xy12345.us-east-2.aws`), or the
/// account's host or URL; underscores become hyphens, as in Snowflake's
/// hosts.
///
/// # Errors
///
/// [`Failure::Connector`] for Snowsight's address, a host outside
/// Snowflake's domains or characters an identifier cannot have.
fn host_of(given: &str) -> Result<String, Failure> {
    let lower = given.trim().to_ascii_lowercase();
    let rest = lower
        .strip_prefix("https://")
        .or_else(|| lower.strip_prefix("http://"))
        .unwrap_or(&lower);
    let rest = rest.split(['/', '?', '#']).next().unwrap_or_default();
    let host = rest.strip_suffix(":443").unwrap_or(rest).replace('_', "-");
    if host == "snowflake.com" || host.ends_with(".snowflake.com") {
        return Err(invalid(format!(
            "the account input {given:?} is Snowsight's address, not your account's: give your \
             account identifier, such as myorg-myaccount (Snowsight shows it under your account \
             menu > View account details)"
        )));
    }
    let valid = !host.is_empty()
        && host
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.'))
        && host.split('.').all(|part| !part.is_empty());
    if !valid
        || (host.contains(".snowflakecomputing.")
            && !host.ends_with(DOMAIN)
            && !host.ends_with(CHINA_DOMAIN))
    {
        return Err(invalid(format!(
            "the account input {given:?} is not a Snowflake account identifier: give one such as \
             myorg-myaccount (organization and account name) or xy12345.us-east-2.aws (account \
             locator and region); Snowsight shows it under your account menu > View account \
             details"
        )));
    }
    if host.ends_with(DOMAIN) || host.ends_with(CHINA_DOMAIN) {
        return Ok(host);
    }
    let parts: Vec<&str> = host.split('.').collect();
    let identifier = match parts.as_slice() {
        [organization, account] if !account.contains('-') => format!("{organization}-{account}"),
        _ => host.clone(),
    };
    Ok(format!("{identifier}{DOMAIN}"))
}

/// The account, the transport, the clock and the default context, for one
/// tool call.
pub(crate) struct Client<'a, T: Transport> {
    base: String,
    transport: &'a mut T,
    pause: &'a mut dyn Pause,
    /// Seconds this call has waited for statements so far.
    waited: u64,
    /// The `warehouse` input: the warehouse statements use unless the call
    /// names one.
    warehouse: Option<String>,
    /// The `role` input: the role statements use unless the call names one.
    role: Option<String>,
}

impl<T: Transport> Client<'_, T> {
    /// Sends one request to `path` (under `<account>/api/v2/statements`),
    /// with a JSON `body` when there is one. Every request carries the
    /// headers the SQL API reference requires of all operations.
    ///
    /// # Errors
    ///
    /// [`Failure::Connector`] when the request fails.
    fn send(
        &mut self,
        method: Method,
        path: &str,
        body: Option<&Value>,
    ) -> Result<Response, Failure> {
        let mut request = Request::new(method, format!("{}/api/v2/statements{path}", self.base))
            .header("accept", "application/json")
            .header("content-type", "application/json")
            .header("user-agent", USER_AGENT);
        if let Some(body) = body {
            request = request.body(body.to_string());
        }
        Ok(self.transport.send(request)?)
    }

    /// Waits `seconds`, counting them.
    fn wait(&mut self, seconds: u64) {
        self.pause.pause(seconds);
        self.waited += seconds;
    }
}

/// The JSON of a 2xx answer (gunzipped first when Snowflake gzipped it, as
/// it does result partitions after the first).
///
/// # Errors
///
/// [`Failure::Connector`] when the body is not JSON.
fn json_of(response: &Response) -> Result<Value, Failure> {
    let body = &response.body;
    let mut unzipped = Vec::new();
    let bytes: &[u8] = if body.starts_with(&[0x1f, 0x8b]) {
        flate2::read::GzDecoder::new(body.as_slice())
            .read_to_end(&mut unzipped)
            .map_err(|err| upstream(format!("a gzipped answer that could not be read: {err}")))?;
        &unzipped
    } else {
        body
    };
    serde_json::from_slice(bytes).map_err(|_| {
        let start = String::from_utf8_lossy(bytes);
        upstream(format!(
            "an answer that is not JSON ({}): is the account input your account identifier?",
            cut(start.trim(), 80)
        ))
    })
}

/// What a refusal says: `Snowflake answered <status>: <message> (code
/// <code>)`; a web page instead of the API says the account input names no
/// account, and a refused token says why tokens are refused and how to make
/// another.
fn refused(response: &Response) -> String {
    let status = response.status;
    let body = String::from_utf8_lossy(&response.body);
    let body = body.trim();
    let json = serde_json::from_str::<Value>(body).unwrap_or(Value::Null);
    let mut text = if body.starts_with('<') {
        if status == 404 {
            format!(
                "{PROVIDER} answered 404 with a web page, not its API: no Snowflake account \
                 answers at this address. Check the account input: your account identifier, such \
                 as myorg-myaccount (Snowsight: account menu > View account details)"
            )
        } else {
            format!(
                "{PROVIDER} answered {status} with a web page, not its API: is the account input \
                 your account identifier?"
            )
        }
    } else {
        let message = json["message"]
            .as_str()
            .map(str::trim)
            .filter(|message| !message.is_empty())
            .unwrap_or(if json.is_null() { body } else { "" });
        let mut text = format!("{PROVIDER} answered {status}");
        if !message.is_empty() {
            let _ = write!(text, ": {}", cut(message, MAX_ERROR_CHARS));
        }
        if let Some(code) = json["code"].as_str().filter(|code| !code.is_empty()) {
            let _ = write!(text, " (code {code})");
        }
        text
    };
    match status {
        401 => {
            let _ = write!(
                text,
                ". The token was refused: a programmatic access token expires (after 15 days \
                 unless made for longer, 365 at most) or is revoked, and Snowflake refuses one \
                 whose user is not subject to a network policy that lets mesher in (unless an \
                 authentication policy sets PAT_POLICY = (NETWORK_POLICY_EVALUATION = \
                 ENFORCED_NOT_REQUIRED)). Make a new token in Snowsight (Governance & security > \
                 Users & roles > your user > Programmatic access tokens), then mesher snowflake \
                 auth logout and auth login ({KEY_PAGE})"
            );
        }
        403 => {
            let _ = write!(
                text,
                ". Snowflake refused the request: a network policy that does not let mesher's \
                 address in, or a role without the privilege, answers this"
            );
        }
        429 => {
            let _ = write!(
                text,
                ". Too many requests or statements at once: wait a little and try again"
            );
        }
        _ => {}
    }
    text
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

/// The list in `value`, or none.
fn list(value: &Value) -> &[Value] {
    value.as_array().map_or(&[], Vec::as_slice)
}

/// Sets `key` to `value` unless it is null or an empty string.
fn put(map: &mut Map<String, Value>, key: &str, value: &Value) {
    if !value.is_null() && value.as_str() != Some("") {
        map.insert(key.into(), value.clone());
    }
}

/// `given` trimmed, when it is set and not blank.
fn optional(given: Option<&String>) -> Option<String> {
    given
        .map(|text| text.trim().to_owned())
        .filter(|text| !text.is_empty())
}

/// `given`, else `default`, when it lies in `min..=max`.
///
/// # Errors
///
/// [`Failure::Connector`] when it does not; `field` names it.
fn bounded(
    field: &str,
    given: Option<u64>,
    default: u64,
    min: u64,
    max: u64,
) -> Result<u64, Failure> {
    let value = given.unwrap_or(default);
    if (min..=max).contains(&value) {
        Ok(value)
    } else {
        Err(invalid(format!(
            "{field} must be from {min} to {max}, not {value}"
        )))
    }
}

/// A statement handle as Snowflake writes them (hex digits and hyphens),
/// encoded for a path.
///
/// # Errors
///
/// [`Failure::Connector`] when `given` is not one.
fn handle_of(given: &str) -> Result<String, Failure> {
    let handle = given.trim();
    let valid = (1..=64).contains(&handle.len())
        && handle
            .bytes()
            .all(|byte| byte.is_ascii_hexdigit() || byte == b'-');
    if valid {
        Ok(encode(handle))
    } else {
        Err(invalid(format!(
            "statementHandle must be a handle Snowflake gave, such as \
             01bd2a6e-0001-4b2f-0000-a1b2c3d4e5f6, not {given:?}"
        )))
    }
}

#[cfg(test)]
mod tests;
