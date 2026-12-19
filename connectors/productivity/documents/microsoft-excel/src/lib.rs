// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! Microsoft Excel workbooks in `OneDrive` for Business and `SharePoint`,
//! through the Excel API of Microsoft Graph (`/v1.0`): find workbooks, see
//! a workbook's sheets, tables and named ranges, read and write ranges, add
//! table rows, create workbooks and add, rename or delete worksheets.
//!
//! The host adds the user's token as `Authorization: Bearer <token>` after a
//! request leaves the component, so this code never sees it. Graph refuses
//! with `{"error": {"code", "message", "innerError"}}`; tool errors quote
//! its status, code and message.

use std::fmt::Write as _;
use std::str::FromStr;

use mesher_connectors_kit::media::encode_base64;
use mesher_connectors_kit::{
    Failure, HostSettings, HostTransport, MAX_ERROR_CHARS, Settings, Transport, cut, encode,
    finish, refusal, structured,
};
use mesher_sdk::http::{Method, Request, Response};
use mesher_sdk::skills::Skills;
use mesher_sdk::{Connector, ConnectorError, ToolRequest, ToolResponse};
use serde_json::{Map, Value, json};

mod address;
mod find;
mod ranges;
mod sheets;
mod tables;
mod workbook;
mod xlsx;

mesher_sdk::manifest!("manifest.json");
mesher_sdk::skills!("skills");

/// Where Microsoft Graph is unless the `base_url` input says otherwise.
pub const DEFAULT_BASE_URL: &str = "https://graph.microsoft.com/v1.0";

/// The `User-Agent` every request carries.
pub const USER_AGENT: &str = concat!(
    "mesher-microsoft-excel/",
    env!("CARGO_PKG_VERSION"),
    " (+https://github.com/meshersh/mesher-connectors)"
);

/// The name tool errors give the API.
const PROVIDER: &str = "Microsoft Graph";

/// The header that ties a request to a workbook session.
const SESSION_HEADER: &str = "workbook-session-id";

/// The media type of an `.xlsx` file.
const XLSX_TYPE: &str = "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet";

/// The fields of a drive item the tools read.
const ITEM_FIELDS: &str = "id,name,webUrl,size,lastModifiedDateTime,lastModifiedBy,parentReference";

/// The connector.
#[derive(Debug)]
pub struct MicrosoftExcel;

impl Connector for MicrosoftExcel {
    fn call_tool(request: ToolRequest) -> Result<ToolResponse, ConnectorError> {
        finish(run(&request, &mut HostTransport, &HostSettings))
    }

    fn skills() -> &'static Skills {
        &SKILLS
    }
}

mesher_sdk::export_connector!(MicrosoftExcel);

/// The tools, by name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tool {
    FindWorkbooks,
    GetWorkbook,
    ReadRange,
    WriteRange,
    AddTableRows,
    CreateWorkbook,
    ManageWorksheet,
}

impl FromStr for Tool {
    type Err = ConnectorError;

    fn from_str(name: &str) -> Result<Self, Self::Err> {
        match name {
            "findWorkbooks" => Ok(Self::FindWorkbooks),
            "getWorkbook" => Ok(Self::GetWorkbook),
            "readRange" => Ok(Self::ReadRange),
            "writeRange" => Ok(Self::WriteRange),
            "addTableRows" => Ok(Self::AddTableRows),
            "createWorkbook" => Ok(Self::CreateWorkbook),
            "manageWorksheet" => Ok(Self::ManageWorksheet),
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
    let mut client = Client {
        base: settings.base_url("base_url", DEFAULT_BASE_URL),
        transport,
        session: None,
    };
    let answer = match tool {
        Tool::FindWorkbooks => find::find_workbooks(&mut client, &request.json()?),
        Tool::GetWorkbook => workbook::get_workbook(&mut client, &request.json()?),
        Tool::ReadRange => ranges::read_range(&mut client, &request.json()?),
        Tool::WriteRange => ranges::write_range(&mut client, &request.json()?),
        Tool::AddTableRows => tables::add_table_rows(&mut client, &request.json()?),
        Tool::CreateWorkbook => workbook::create_workbook(&mut client, &request.json()?),
        Tool::ManageWorksheet => sheets::manage_worksheet(&mut client, &request.json()?),
    }?;
    structured(&Value::Object(answer))
}

/// Graph's address, the transport and the open workbook session, for one
/// tool call.
pub(crate) struct Client<'a, T: Transport> {
    base: String,
    transport: &'a mut T,
    /// The workbook session requests carry, once one is open.
    session: Option<String>,
}

impl<T: Transport> Client<'_, T> {
    /// The answer to a GET of `path` (under `/v1.0`, query included).
    ///
    /// # Errors
    ///
    /// As [`answer`], and [`Failure::Connector`] when the request fails.
    fn get(&mut self, path: &str) -> Result<Value, Failure> {
        self.call(Method::Get, path, None)
    }

    /// The answer to a POST of `path` with a JSON `body`.
    ///
    /// # Errors
    ///
    /// As [`Client::get`].
    fn post(&mut self, path: &str, body: &Value) -> Result<Value, Failure> {
        self.call(Method::Post, path, Some(body))
    }

    /// The answer to a PATCH of `path` with a JSON `body`.
    ///
    /// # Errors
    ///
    /// As [`Client::get`].
    fn patch(&mut self, path: &str, body: &Value) -> Result<Value, Failure> {
        self.call(Method::Patch, path, Some(body))
    }

    /// The answer to a DELETE of `path` (null: Graph answers 204).
    ///
    /// # Errors
    ///
    /// As [`Client::get`].
    fn delete(&mut self, path: &str) -> Result<Value, Failure> {
        self.call(Method::Delete, path, None)
    }

    /// The answer to a PUT of `path` with a file's `bytes` as the body.
    ///
    /// # Errors
    ///
    /// As [`Client::get`].
    fn put_file(&mut self, path: &str, bytes: Vec<u8>) -> Result<Value, Failure> {
        let request = self
            .request(Method::Put, path)
            .header("content-type", XLSX_TYPE)
            .body(bytes);
        let response = self.transport.send(request)?;
        answer(&response)
    }

    /// Sends one request with a JSON `body`, if any, and reads the answer.
    fn call(&mut self, method: Method, path: &str, body: Option<&Value>) -> Result<Value, Failure> {
        let mut request = self.request(method, path);
        if let Some(body) = body {
            request = request
                .header("content-type", "application/json")
                .body(body.to_string());
        }
        let response = self.transport.send(request)?;
        answer(&response)
    }

    /// A request to `path`, with the session header when one is open.
    fn request(&self, method: Method, path: &str) -> Request {
        let mut request = Request::new(method, format!("{}/{path}", self.base))
            .header("accept", "application/json")
            .header("user-agent", USER_AGENT);
        if let Some(session) = &self.session {
            request = request.header(SESSION_HEADER, session.as_str());
        }
        request
    }

    /// Opens a workbook session on `book`, which the next requests carry:
    /// `persist` saves their changes (else they are thrown away).
    ///
    /// # Errors
    ///
    /// As [`Client::get`], and [`Failure::Connector`] for an answer without
    /// a session id.
    fn open_session(&mut self, book: &Book, persist: bool) -> Result<(), Failure> {
        let answer = self.post(
            &book.workbook("createSession"),
            &json!({ "persistChanges": persist }),
        )?;
        let id = text(&answer["id"]);
        if id.is_empty() {
            return Err(upstream("a session without an id"));
        }
        self.session = Some(id);
        Ok(())
    }

    /// Closes the open session. Its answer does not matter: the changes
    /// are saved already, and Excel ends an idle session by itself.
    fn close_session(&mut self, book: &Book) {
        if self.session.is_some() {
            let _ = self.call(Method::Post, &book.workbook("closeSession"), None);
            self.session = None;
        }
    }
}

/// What Graph answered: its JSON (null for an empty body), or the refusal
/// in it.
///
/// # Errors
///
/// [`Failure::Api`] for a status outside 2xx, quoting Graph, and
/// [`Failure::Connector`] when the body is not JSON.
fn answer(response: &Response) -> Result<Value, Failure> {
    if !(200..300).contains(&response.status) {
        return Err(api_error(refused(response)));
    }
    if response.body.iter().all(u8::is_ascii_whitespace) {
        return Ok(Value::Null);
    }
    serde_json::from_slice(&response.body).map_err(|_| {
        let start = String::from_utf8_lossy(&response.body);
        upstream(format!(
            "an answer that is not JSON ({})",
            cut(start.trim(), 80)
        ))
    })
}

/// What a refusal says: `Microsoft Graph answered <status>: <code>:
/// <message>`, with Excel's detailed code when it has one, how long to wait
/// when Graph says, and what to do about a refused token.
fn refused(response: &Response) -> String {
    let status = response.status;
    let body: Value = serde_json::from_slice(&response.body).unwrap_or_default();
    let error = &body["error"];
    let code = text(&error["code"]);
    let message = text(&error["message"]);
    let message = message.trim_end().trim_end_matches('.');
    let mut out = match (code.is_empty(), message.is_empty()) {
        (false, false) => format!(
            "{PROVIDER} answered {status}: {code}: {}",
            cut(message, MAX_ERROR_CHARS)
        ),
        (false, true) => format!("{PROVIDER} answered {status}: {code}"),
        (true, _) => refusal(PROVIDER, response),
    };
    let detail = text(&error["innerError"]["code"]);
    if !detail.is_empty() && !detail.eq_ignore_ascii_case(&code) {
        let _ = write!(out, " ({detail})");
    }
    if let Some(seconds) = response.header("retry-after") {
        let _ = write!(out, ". Retry after {} seconds", seconds.trim());
    }
    if status == 401 {
        out.push_str(
            ". The sign-in was refused or has expired: sign in again (mesher microsoft-excel tools \
             auth login) with a work or school account",
        );
    }
    if detail == "unsupportedWorkbook" {
        out.push_str(
            ". The Excel API opens .xlsx workbooks in OneDrive for Business and SharePoint only",
        );
    }
    out
}

/// A workbook, as the paths of its drive item and of its Excel API.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Book {
    /// The drive item: `drives/<drive>/items/<item>`, `me/drive/items/<item>`
    /// or `me/drive/root:/<path>`.
    item: String,
    /// The same, as a prefix of the item's own paths: a path-addressed
    /// item ends with `:`.
    prefix: String,
}

impl Book {
    /// The workbook of `item` in `drive`.
    fn of(drive: &str, item: &str) -> Self {
        let item = if drive.is_empty() {
            format!("me/drive/items/{}", encode(item))
        } else {
            format!("drives/{}/items/{}", encode(drive), encode(item))
        };
        Self {
            prefix: item.clone(),
            item,
        }
    }

    /// The path of `rest` under the workbook's Excel API.
    pub(crate) fn workbook(&self, rest: &str) -> String {
        format!("{}/workbook/{rest}", self.prefix)
    }

    /// The path of the worksheet `sheet`, then `rest` when given.
    pub(crate) fn sheet(&self, sheet: &str, rest: &str) -> String {
        let mut path = self.workbook(&format!("worksheets/{}", encode(sheet)));
        if !rest.is_empty() {
            let _ = write!(path, "/{rest}");
        }
        path
    }

    /// The path of the table `table`, then `rest`.
    pub(crate) fn table(&self, table: &str, rest: &str) -> String {
        self.workbook(&format!("tables/{}/{rest}", encode(table)))
    }
}

/// How agents name a workbook, and the drive item it is, read: `Book` and
/// what Graph said about the item when finding it took a request.
pub(crate) type Found = (Book, Option<Value>);

/// The workbook `given` names: `<driveId>/<itemId>` (as `findWorkbooks`
/// answers), an item id in your `OneDrive`, a path in your `OneDrive`
/// (`/Reports/Q3.xlsx`), or a sharing link or the address Excel shows
/// (looked up through `/shares`).
///
/// # Errors
///
/// [`Failure::Connector`] for a reference that is none of those, and as
/// [`Client::get`] when looking up a link.
pub(crate) fn find_book<T: Transport>(
    client: &mut Client<'_, T>,
    given: &str,
) -> Result<Found, Failure> {
    let given = given.trim();
    let lower = given.to_ascii_lowercase();
    if lower.starts_with("https://") {
        let item = shared_item(client, given, ITEM_FIELDS)?;
        let book = Book::of(
            &text(&item["parentReference"]["driveId"]),
            &text(&item["id"]),
        );
        return Ok((book, Some(item)));
    }
    Ok((book_of(given)?, None))
}

/// The workbook a reference without a link names.
///
/// # Errors
///
/// [`Failure::Connector`] when it is not one.
fn book_of(given: &str) -> Result<Book, Failure> {
    if given.is_empty() {
        return Err(invalid(
            "workbook is empty: give the workbook findWorkbooks answers, a path in your OneDrive \
             such as /Reports/Q3.xlsx, or a link to it",
        ));
    }
    if given.to_ascii_lowercase().starts_with("http://") {
        return Err(invalid(format!(
            "workbook {given:?} is a plain http link: give the https link OneDrive or SharePoint \
             shows"
        )));
    }
    if let Some(path) = given.strip_prefix('/') {
        let path = drive_path("workbook", path)?;
        if !path.to_ascii_lowercase().ends_with(".xlsx") {
            return Err(invalid(format!(
                "workbook {given:?} is not an .xlsx file: give the file's whole name, such as \
                 /Reports/Q3.xlsx (the Excel API opens .xlsx workbooks only)"
            )));
        }
        let item = format!("me/drive/root:/{path}");
        return Ok(Book {
            prefix: format!("{item}:"),
            item,
        });
    }
    let parts: Vec<&str> = given.split('/').collect();
    let well_formed = parts.len() <= 2
        && parts.iter().all(|part| {
            !part.is_empty()
                && part
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '!' | '-' | '_' | '.'))
        });
    if !well_formed {
        return Err(invalid(format!(
            "workbook {given:?} is not a workbook reference: give the workbook findWorkbooks \
             answers (<driveId>/<itemId>), a path in your OneDrive starting with /, or a link"
        )));
    }
    Ok(match parts.as_slice() {
        [drive, item] => Book::of(drive, item),
        _ => Book::of("", given),
    })
}

/// `path` (a `/`-separated path in a drive, without its leading `/`) with
/// each part percent-encoded.
///
/// # Errors
///
/// [`Failure::Connector`] for an empty part or a character `OneDrive` does
/// not allow in names; `field` names the input.
fn drive_path(field: &str, path: &str) -> Result<String, Failure> {
    let path = path.trim_end_matches('/');
    let mut out = Vec::new();
    for part in path.split('/') {
        let part = part.trim();
        if part.is_empty() || part.contains(['"', '*', ':', '<', '>', '?', '\\', '|']) {
            return Err(invalid(format!(
                "{field} /{path} is not a path in your OneDrive: give folder and file names \
                 separated by /, without \" * : < > ? \\ |"
            )));
        }
        out.push(encode(part));
    }
    Ok(out.join("/"))
}

/// The `fields` of the drive item a sharing link or an item's address
/// names.
///
/// # Errors
///
/// As [`Client::get`].
fn shared_item<T: Transport>(
    client: &mut Client<'_, T>,
    url: &str,
    fields: &str,
) -> Result<Value, Failure> {
    let token = encode_base64(url.as_bytes())
        .trim_end_matches('=')
        .replace('/', "_")
        .replace('+', "-");
    client.get(&format!("shares/u!{token}/driveItem?$select={fields}"))
}

/// The reference `findWorkbooks` and `createWorkbook` answer for a drive
/// item: `<driveId>/<itemId>`, or the id alone without a drive.
fn reference(item: &Value) -> String {
    let drive = text(&item["parentReference"]["driveId"]);
    let id = text(&item["id"]);
    if drive.is_empty() {
        id
    } else {
        format!("{drive}/{id}")
    }
}

/// What the tools say about a drive item.
fn item_summary(item: &Value) -> Map<String, Value> {
    let mut out = Map::new();
    out.insert("workbook".into(), json!(reference(item)));
    put(&mut out, "name", &item["name"]);
    put(&mut out, "webUrl", &item["webUrl"]);
    put(&mut out, "size", &item["size"]);
    put(&mut out, "modifiedAt", &item["lastModifiedDateTime"]);
    put(
        &mut out,
        "modifiedBy",
        &item["lastModifiedBy"]["user"]["displayName"],
    );
    out
}

/// A cell value as agents give it: a string, number, boolean or null.
///
/// # Errors
///
/// [`Failure::Connector`] for an array or object; `field` names the input.
fn scalar(field: &str, value: &Value) -> Result<(), Failure> {
    if value.is_array() || value.is_object() {
        return Err(invalid(format!(
            "{field} holds {value}: a cell takes text, a number, true or false, or null"
        )));
    }
    Ok(())
}

/// The rows of values `rows` holds, checked: at least one row, every row as
/// long as the first and at most `max` cells.
///
/// # Errors
///
/// [`Failure::Connector`] when they are not; `field` names the input.
fn grid(field: &str, rows: &[Vec<Value>], max: usize) -> Result<(usize, usize), Failure> {
    let width = rows.first().map_or(0, Vec::len);
    if width == 0 {
        return Err(invalid(format!(
            "{field} is empty: give rows of cell values, such as [[\"Name\", \"Total\"]]"
        )));
    }
    if let Some(at) = rows.iter().position(|row| row.len() != width) {
        return Err(invalid(format!(
            "{field} row {} has {} cells but row 1 has {width}: every row must be as long",
            at + 1,
            rows[at].len()
        )));
    }
    if rows.len() * width > max {
        return Err(invalid(format!(
            "{field} has {} cells: write at most {max} in one call, in parts",
            rows.len() * width
        )));
    }
    for (at, row) in rows.iter().enumerate() {
        for value in row {
            scalar(&format!("{field} row {}", at + 1), value)?;
        }
    }
    Ok((rows.len(), width))
}

/// `given` trimmed, when it is not blank.
///
/// # Errors
///
/// [`Failure::Connector`] when it is; `field` names it.
fn required(field: &str, given: &str) -> Result<String, Failure> {
    let given = given.trim();
    if given.is_empty() {
        Err(invalid(format!("{field} is empty")))
    } else {
        Ok(given.to_owned())
    }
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

/// The text of a JSON string or number (numbers as Excel shows them),
/// else empty.
fn text(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Number(number) => number.to_string(),
        Value::Bool(flag) => flag.to_string(),
        _ => String::new(),
    }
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

/// A refusal's text, from the tool error `result` carries; any other
/// failure stays one.
///
/// # Errors
///
/// The [`Failure::Connector`] it is.
fn soft<V>(result: Result<V, Failure>) -> Result<Result<V, String>, Failure> {
    match result {
        Ok(value) => Ok(Ok(value)),
        Err(Failure::Api(response)) => Ok(Err(text_of(&response))),
        Err(failure) => Err(failure),
    }
}

/// The text of a tool answer.
fn text_of(response: &ToolResponse) -> String {
    serde_json::from_str::<Value>(&response.content)
        .ok()
        .and_then(|blocks| blocks[0]["text"].as_str().map(str::to_owned))
        .unwrap_or_default()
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
