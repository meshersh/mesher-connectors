// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! Getting a feed or a page: over https only (an `http://` address is read
//! as `https://`), from a host name on port 443 (all the host's allowlist
//! reaches), following redirects here because the host does not, with
//! conditional GET (RFC 9110 `If-None-Match`, `If-Modified-Since`), and
//! decoding the body by its byte-order mark, the `Content-Type` charset or
//! the document's own declaration, as RFC 7303 orders them.

use encoding_rs::{Encoding, UTF_8, UTF_16BE, UTF_16LE};
use mesher_connectors_kit::{Transport, cut, header_value, refusal};
use mesher_sdk::http::{HttpError, Request, Response};
use url::{Host, Url};

use crate::html;

/// The `User-Agent` every request carries.
pub const USER_AGENT: &str = concat!(
    "mesher-rss-feeds/",
    env!("CARGO_PKG_VERSION"),
    " (+https://github.com/meshersh/mesher-connectors)"
);

/// What a request accepts: feeds first, then any XML or JSON, then pages.
pub const ACCEPT: &str = "application/rss+xml, application/atom+xml, application/feed+json, \
                          application/rdf+xml;q=0.9, application/xml;q=0.9, text/xml;q=0.9, \
                          application/json;q=0.8, text/html;q=0.7, */*;q=0.5";

/// The most redirects one address may take.
pub(crate) const MAX_REDIRECTS: usize = 5;

/// The most characters of a refusal's body a tool error repeats.
const REFUSAL_CHARS: usize = 300;

/// Why there is no answer to show.
#[derive(Debug)]
pub(crate) enum Problem {
    /// The site refused or sent something else than asked: a tool error.
    Refused(String),
    /// No answer came: an error of the call.
    Lost(HttpError),
}

impl From<HttpError> for Problem {
    fn from(err: HttpError) -> Self {
        Self::Lost(err)
    }
}

/// The validators of a conditional GET: what an earlier answer's `ETag`
/// and `Last-Modified` said.
#[derive(Debug, Clone, Default)]
pub(crate) struct Validators {
    pub(crate) etag: Option<String>,
    pub(crate) last_modified: Option<String>,
}

/// An answer and the address it came from, after redirects.
#[derive(Debug)]
pub(crate) struct Fetched {
    pub(crate) url: Url,
    pub(crate) response: Response,
}

impl Fetched {
    /// Whether the site said the feed has not changed (304).
    pub(crate) fn not_modified(&self) -> bool {
        self.response.status == 304
    }

    /// The value of header `name` (lowercase).
    pub(crate) fn header(&self, name: &str) -> Option<String> {
        self.response.header(name).map(str::to_owned)
    }

    /// Whether the answer says it is HTML.
    pub(crate) fn is_html(&self) -> bool {
        self.response
            .header("content-type")
            .is_some_and(|mime| mime.to_ascii_lowercase().contains("html"))
    }

    /// The body as text.
    pub(crate) fn text(&self) -> String {
        decode(&self.response)
    }
}

/// The address an agent wrote, checked: `feed:` and a missing scheme are
/// read as `https://`, as is `http://`.
///
/// # Errors
///
/// Why the address cannot be read.
pub(crate) fn target(text: &str) -> Result<Url, String> {
    let text = text.trim();
    let bare = text
        .strip_prefix("feed:")
        .map_or(text, |rest| rest.strip_prefix("//").unwrap_or(rest));
    let full = if bare.contains("://") {
        bare.to_owned()
    } else {
        format!("https://{bare}")
    };
    let url = Url::parse(&full).map_err(|err| format!("{text:?} is not a URL ({err})"))?;
    checked(url)
}

/// `url` if the connector can reach it, read over https.
///
/// # Errors
///
/// Why it cannot: another scheme, a user name, an IP address or a port.
pub(crate) fn checked(mut url: Url) -> Result<Url, String> {
    match url.scheme() {
        "https" => {}
        "http" => {
            let _ = url.set_scheme("https");
        }
        other => {
            return Err(format!(
                "{url} uses {other}:, and feeds are read over https"
            ));
        }
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err(format!(
            "{url} carries a user name or password, which mesher does not send"
        ));
    }
    if !matches!(url.host(), Some(Host::Domain(_))) {
        return Err(format!(
            "{url} names no host name: an IP address cannot be reached"
        ));
    }
    if let Some(port) = url.port() {
        return Err(format!(
            "{url} names port {port}: only https on port 443 can be reached"
        ));
    }
    url.set_fragment(None);
    Ok(url)
}

/// GETs `url`, following redirects, with `validators` as a conditional
/// GET. A 2xx or a 304 is an answer; any other status is refused.
///
/// # Errors
///
/// [`Problem::Refused`] when the site refuses, redirects too often or
/// somewhere the connector cannot go; [`Problem::Lost`] when no answer
/// comes.
pub(crate) fn get(
    transport: &mut impl Transport,
    url: Url,
    validators: &Validators,
) -> Result<Fetched, Problem> {
    let mut url = url;
    for _ in 0..=MAX_REDIRECTS {
        let mut request = Request::get(url.as_str())
            .header("user-agent", USER_AGENT)
            .header("accept", ACCEPT);
        if let Some(etag) = &validators.etag {
            request = request.header("if-none-match", header_value(etag));
        }
        if let Some(since) = &validators.last_modified {
            request = request.header("if-modified-since", header_value(since));
        }
        let response = transport.send(request)?;
        let location = response
            .header("location")
            .filter(|_| matches!(response.status, 301 | 302 | 303 | 307 | 308));
        let Some(location) = location else {
            if (200..300).contains(&response.status) || response.status == 304 {
                return Ok(Fetched { url, response });
            }
            return Err(Problem::Refused(refused(&url, &response)));
        };
        let next = url
            .join(location)
            .map_err(|_| format!("{url} redirected to {location:?}, which is not a URL"))
            .and_then(|next| checked(next).map_err(|why| format!("{url} redirected: {why}")))
            .map_err(Problem::Refused)?;
        url = next;
    }
    Err(Problem::Refused(format!(
        "{url} is where {MAX_REDIRECTS} redirects in a row led: stopped there"
    )))
}

/// What a site's refusal says: `<host> answered <status>: <text>` (the
/// text of an HTML error page), and the address.
fn refused(url: &Url, response: &Response) -> String {
    let text = decode(response);
    let html = response
        .header("content-type")
        .is_some_and(|mime| mime.contains("html"));
    let text = if html { html::to_text(&text) } else { text };
    let shown = Response {
        status: response.status,
        headers: Vec::new(),
        body: cut(&text, REFUSAL_CHARS).into_bytes(),
    };
    let host = url.host_str().unwrap_or_default();
    format!("{} (GET {url})", refusal(host, &shown))
}

/// The body of `response` as text, in the encoding its byte-order mark,
/// its `Content-Type` charset or its own declaration names (UTF-8 when
/// none does; a byte that does not decode becomes U+FFFD).
pub(crate) fn decode(response: &Response) -> String {
    let body = response.body.as_slice();
    if let Some((encoding, bom)) = Encoding::for_bom(body) {
        return encoding
            .decode_without_bom_handling(&body[bom..])
            .0
            .into_owned();
    }
    let label = response
        .header("content-type")
        .and_then(|mime| charset(mime, "charset="))
        .or_else(|| {
            let head = String::from_utf8_lossy(&body[..body.len().min(1024)]);
            charset(&head, "encoding=").or_else(|| charset(&head, "charset="))
        });
    let encoding = label
        .and_then(|label| Encoding::for_label(label.as_bytes()))
        .filter(|encoding| *encoding != UTF_16LE && *encoding != UTF_16BE)
        .unwrap_or(UTF_8);
    encoding.decode_without_bom_handling(body).0.into_owned()
}

/// The value after `key` in `text` (any case), quoted or not.
fn charset(text: &str, key: &str) -> Option<String> {
    let lower = text.to_ascii_lowercase();
    let at = lower.find(key)? + key.len();
    let value: String = lower[at..]
        .trim_start_matches(['"', '\''])
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | ':'))
        .collect();
    Some(value).filter(|value| !value.is_empty())
}
