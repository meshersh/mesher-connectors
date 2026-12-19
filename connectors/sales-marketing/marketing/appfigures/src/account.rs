// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! The account (`/`, `/users`, `/external_accounts`), its products
//! (`/products`) and its annotation events (`/events`).

use mesher_connectors_kit::{Failure, Transport, encode, structured};
use mesher_sdk::ToolResponse;
use mesher_sdk::http::Method;
use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::{
    Client, Query, api_error, day, entries, invalid, pick, product, push, required, upstream,
};

/// The most products `findProducts` opens the installed SDKs of.
const MAX_SDK_PRODUCTS: usize = 5;

/// `getAccount` takes nothing.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct GetAccountInput {}

/// Who the token signs in as, today's request usage, the user's settings
/// and account, and the linked store accounts. The settings and store
/// accounts need the `account:read` scope: when Appfigures refuses one, its
/// refusal goes in `errors` and the rest still answers.
pub(crate) fn get_account(
    client: &mut Client<'_, impl Transport>,
    _input: &GetAccountInput,
) -> Result<ToolResponse, Failure> {
    let root = client.get("", &Query::new())?;
    let mut out = Map::new();
    out.insert(
        "user".to_owned(),
        Value::Object(pick(
            &root["user"],
            &[("id", "userId"), ("name", "name"), ("email", "email")],
        )),
    );
    out.insert(
        "usage".to_owned(),
        Value::Object(pick(
            &root["usage"],
            &[("daily_used", "usedToday"), ("daily_limit", "dailyLimit")],
        )),
    );
    let mut errors = Map::new();
    let user_id = root["user"]["id"]
        .as_u64()
        .ok_or_else(|| upstream("an account without a user id"))?;
    match client.try_get(&format!("users/{user_id}"))? {
        Ok(user) => {
            out.insert(
                "settings".to_owned(),
                Value::Object(pick(
                    &user,
                    &[
                        ("role", "role"),
                        ("is_owner", "isOwner"),
                        ("currency", "currency"),
                        ("timezone", "timezone"),
                        ("region", "region"),
                        ("date_format", "dateFormat"),
                    ],
                )),
            );
            out.insert(
                "account".to_owned(),
                Value::Object(pick(
                    &user["account"],
                    &[
                        ("id", "accountId"),
                        ("name", "name"),
                        ("company", "company"),
                        ("plan", "plan"),
                    ],
                )),
            );
        }
        Err(refusal) => {
            errors.insert("settings".to_owned(), refusal.into());
        }
    }
    match client.try_get("external_accounts")? {
        Ok(linked) => {
            let accounts = entries(&linked)
                .iter()
                .map(|account| {
                    Value::Object(pick(
                        account,
                        &[
                            ("id", "storeAccountId"),
                            ("nickname", "nickname"),
                            ("username", "username"),
                            ("store", "store"),
                            ("auto_import", "autoImport"),
                        ],
                    ))
                })
                .collect::<Vec<_>>();
            out.insert("storeAccounts".to_owned(), accounts.into());
        }
        Err(refusal) => {
            errors.insert("storeAccounts".to_owned(), refusal.into());
        }
    }
    if !errors.is_empty() {
        out.insert("errors".to_owned(), Value::Object(errors));
    }
    structured(&Value::Object(out))
}

/// `listProducts`: the account's own and shared products.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct ListProductsInput {
    store: Option<String>,
    include_inactive: Option<bool>,
    include_inapps: Option<bool>,
    query: Option<String>,
}

/// The products the account tracks (its own and those shared with it):
/// apps, and with `includeInapps` their in-app purchases, optionally of one
/// store and matching text.
pub(crate) fn list_products(
    client: &mut Client<'_, impl Transport>,
    input: &ListProductsInput,
) -> Result<ToolResponse, Failure> {
    let mut query = Query::new();
    if let Some(store) = &input.store {
        push(&mut query, "store", store_slug(store)?);
    }
    if input.include_inactive == Some(true) {
        push(&mut query, "include_inactive", "true");
    }
    let wanted = input
        .query
        .as_deref()
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(str::to_lowercase);
    let inapps = input.include_inapps == Some(true);
    let mine = client.get("products/mine", &query)?;
    let products = entries(&mine)
        .iter()
        .filter(|item| inapps || !is_inapp(item))
        .filter(|item| {
            wanted
                .as_deref()
                .is_none_or(|text| matches_text(item, text))
        })
        .map(|item| Value::Object(product(item)))
        .collect::<Vec<_>>();
    structured(&json!({ "count": products.len(), "products": products }))
}

/// Whether `item` is an in-app purchase or subscription rather than an
/// app: it has a parent, or says so.
fn is_inapp(item: &Value) -> bool {
    !item["parent_id"].is_null() || matches!(item["type"].as_str(), Some("inapp" | "subscription"))
}

/// Whether `item`'s name, developer or store id holds `text` (lower case).
fn matches_text(item: &Value, text: &str) -> bool {
    ["name", "developer", "vendor_identifier"]
        .iter()
        .any(|key| {
            item[*key]
                .as_str()
                .is_some_and(|field| field.to_lowercase().contains(text))
        })
}

/// `store` as a store slug (`apple`, `google_play`, `amazon_appstore`…).
///
/// # Errors
///
/// [`Failure::Connector`] for anything but lower-case letters, digits and
/// underscores.
fn store_slug(store: &str) -> Result<String, Failure> {
    let store = store.trim();
    if !store.is_empty()
        && store
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_')
    {
        Ok(store.to_owned())
    } else {
        Err(invalid(format!(
            "store {store:?} is not a store such as apple, google_play or amazon_appstore"
        )))
    }
}

/// `findProducts`: any product in the stores Appfigures follows.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct FindProductsInput {
    product_id: Option<u64>,
    store: Option<String>,
    store_id: Option<String>,
    query: Option<String>,
    storefronts: Option<Vec<String>>,
    page: Option<u32>,
    count: Option<u32>,
    details: Option<bool>,
    include_sdks: Option<bool>,
}

/// One way to name products: by Appfigures id, by the store's own id, or
/// by a search.
enum Lookup {
    Id(u64),
    InStore(String, String),
    Search(String),
}

/// Products anywhere in the stores: one by its Appfigures id or its id in
/// the store (an Apple id, a package name), or a search by name or
/// developer; with `details` their description and categories, and with
/// `includeSdks` the SDKs each app has installed.
pub(crate) fn find_products(
    client: &mut Client<'_, impl Transport>,
    input: &FindProductsInput,
) -> Result<ToolResponse, Failure> {
    let lookup = lookup(input)?;
    let mut query = Query::new();
    let path = match &lookup {
        Lookup::Id(id) => format!("products/{id}"),
        Lookup::InStore(store, id) => format!("products/{store}/{}", encode(id)),
        Lookup::Search(term) => {
            if let Some(storefronts) = &input.storefronts {
                push(&mut query, "storefronts", storefronts.join(";"));
            }
            push(
                &mut query,
                "page",
                crate::bounded("page", input.page, 1, 1, 1000)?.to_string(),
            );
            push(
                &mut query,
                "count",
                crate::bounded("count", input.count, 25, 1, 100)?.to_string(),
            );
            format!("products/search/{}", encode(term))
        }
    };
    if input.details == Some(true) {
        push(&mut query, "meta", "true");
    }
    let (status, found) = client.call(Method::Get, &path, &query, None)?;
    if status == 202 {
        return structured(&json!({
            "count": 0,
            "products": [],
            "pending": true,
            "note": "Appfigures is still looking the product up in the store: call again in a minute",
        }));
    }
    let items = match lookup {
        Lookup::Search(_) => entries(&found),
        _ => vec![found],
    };
    let mut products = items.iter().map(described).collect::<Vec<_>>();
    if input.include_sdks == Some(true) {
        for item in products.iter_mut().take(MAX_SDK_PRODUCTS) {
            let id = item
                .get("productId")
                .and_then(Value::as_u64)
                .ok_or_else(|| upstream("a product without an id"))?;
            let sdks = client.get(&format!("products/{id}/sdks"), &Query::new())?;
            let sdks = entries(&sdks)
                .iter()
                .map(|sdk| {
                    Value::Object(pick(
                        sdk,
                        &[
                            ("id", "sdkId"),
                            ("active", "active"),
                            ("found_on", "foundOn"),
                            ("last_updated", "lastUpdated"),
                        ],
                    ))
                })
                .collect::<Vec<_>>();
            item.insert("sdks".to_owned(), sdks.into());
        }
    }
    structured(&json!({ "count": products.len(), "products": products }))
}

/// The one lookup `input` asks for.
///
/// # Errors
///
/// [`Failure::Connector`] unless it names exactly one of `productId`,
/// `storeId` (with `store`) or `query`.
fn lookup(input: &FindProductsInput) -> Result<Lookup, Failure> {
    let search_only = input.storefronts.is_some() || input.page.is_some() || input.count.is_some();
    match (&input.product_id, &input.store_id, &input.query) {
        (Some(id), None, None) if input.store.is_none() && !search_only => Ok(Lookup::Id(*id)),
        (None, Some(id), None) if !search_only => {
            let store = input
                .store
                .as_deref()
                .ok_or_else(|| invalid("storeId needs store (apple, google_play…)"))?;
            Ok(Lookup::InStore(
                store_slug(store)?,
                required("storeId", id)?,
            ))
        }
        (None, None, Some(term)) if input.store.is_none() && input.include_sdks != Some(true) => {
            Ok(Lookup::Search(required("query", term)?))
        }
        _ => Err(invalid(
            "name one of productId, storeId with store, or query (storefronts, page and count \
             go with query; includeSdks with productId or storeId)",
        )),
    }
}

/// A product with its price, and with `meta=true` its categories and its
/// listing in English (else its first language).
fn described(item: &Value) -> Map<String, Value> {
    let mut out = product(item);
    if let Some(categories) = item["categories"].as_array() {
        let categories = categories
            .iter()
            .map(|category| {
                let mut out = pick(category, &crate::CATEGORY_FIELDS);
                out.extend(pick(category, &[("main", "main")]));
                Value::Object(out)
            })
            .collect::<Vec<_>>();
        out.insert("categories".to_owned(), categories.into());
    }
    if let Some(Value::Object(languages)) = item.get("meta") {
        let listing = languages
            .get("en")
            .or_else(|| languages.values().next())
            .and_then(Value::as_array)
            .map_or_default(|pairs| {
                pairs
                    .iter()
                    .filter_map(|pair| {
                        Some((pair["key"].as_str()?.to_owned(), pair["value"].clone()))
                    })
                    .collect::<Map<_, _>>()
            });
        out.insert("details".to_owned(), Value::Object(listing));
        out.insert(
            "languages".to_owned(),
            languages.keys().cloned().collect::<Vec<_>>().into(),
        );
    }
    out
}

/// `updateProduct`: whether a product is tracked and shown.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct UpdateProductInput {
    product_id: u64,
    active: Option<bool>,
    hidden: Option<bool>,
}

/// Turns importing of one of the account's products on or off (`active`)
/// or hides it from the product list (`hidden`). Appfigures takes both
/// together, so the one left out is read from the product first.
pub(crate) fn update_product(
    client: &mut Client<'_, impl Transport>,
    input: &UpdateProductInput,
) -> Result<ToolResponse, Failure> {
    let id = input.product_id;
    let path = format!("products/{id}");
    let (active, hidden) = match (input.active, input.hidden) {
        (None, None) => return Err(invalid("give active, hidden or both")),
        (Some(active), Some(hidden)) => (active, hidden),
        (active, hidden) => {
            let current = client.get(&path, &Query::new())?;
            let source = &current["source"];
            let (Some(was_active), Some(was_hidden)) =
                (source["active"].as_bool(), source["hidden"].as_bool())
            else {
                return Err(api_error(format!(
                    "product {id} is not one of your account's (only your own products can be \
                     changed; listProducts lists them)"
                )));
            };
            (active.unwrap_or(was_active), hidden.unwrap_or(was_hidden))
        }
    };
    let body = json!({ "id": id, "source": { "active": active, "hidden": hidden } });
    let (_, updated) = client.call(Method::Put, &path, &Query::new(), Some(&body))?;
    let mut out = product(&updated);
    out.insert("productId".to_owned(), id.into());
    out.insert("active".to_owned(), active.into());
    out.insert("hidden".to_owned(), hidden.into());
    structured(&Value::Object(out))
}

/// What `manageEvents` does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum EventAction {
    List,
    Create,
    Update,
    Delete,
}

impl EventAction {
    /// The action's name.
    fn as_str(self) -> &'static str {
        match self {
            Self::List => "list",
            Self::Create => "create",
            Self::Update => "update",
            Self::Delete => "delete",
        }
    }
}

/// `manageEvents`: the notes Appfigures shows on its charts.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct ManageEventsInput {
    action: EventAction,
    event_id: Option<u64>,
    caption: Option<String>,
    date: Option<String>,
    details: Option<String>,
    products: Option<Vec<u64>>,
    start: Option<String>,
    end: Option<String>,
}

/// The fields agents read about an event.
const EVENT_FIELDS: [(&str, &str); 6] = [
    ("id", "eventId"),
    ("caption", "caption"),
    ("date", "date"),
    ("details", "details"),
    ("products", "products"),
    ("origin", "origin"),
];

/// Lists the account's events (launches, campaigns, outages marked on its
/// charts), optionally between two days, or creates, changes or deletes
/// one. A change writes every field back, the ones not given as they were.
pub(crate) fn manage_events(
    client: &mut Client<'_, impl Transport>,
    input: &ManageEventsInput,
    today: i64,
) -> Result<ToolResponse, Failure> {
    let action = input.action;
    let date = input
        .date
        .as_deref()
        .map(|date| day("date", date, today))
        .transpose()?;
    if input
        .caption
        .as_deref()
        .is_some_and(|text| text.trim().is_empty())
    {
        return Err(invalid("caption must not be blank"));
    }
    let writes = input.caption.is_some()
        || input.date.is_some()
        || input.details.is_some()
        || input.products.is_some();
    match (action, input.event_id) {
        (EventAction::List, None) if !writes => list_events(client, input, today),
        (EventAction::Create, None) if input.start.is_none() && input.end.is_none() => {
            let (Some(caption), Some(date)) = (&input.caption, date) else {
                return Err(invalid("create needs caption and date"));
            };
            let body = event_body(
                caption,
                &date,
                input.details.as_ref(),
                input.products.as_deref(),
            );
            let (_, created) = client.call(Method::Post, "events/", &Query::new(), Some(&body))?;
            changed(action, &created)
        }
        (EventAction::Update, Some(id))
            if writes && input.start.is_none() && input.end.is_none() =>
        {
            let all = client.get("events/", &Query::new())?;
            let Some(current) = entries(&all)
                .into_iter()
                .find(|event| event["id"].as_u64() == Some(id))
            else {
                return Err(api_error(format!(
                    "there is no event {id} (action list lists them)"
                )));
            };
            let caption = input
                .caption
                .clone()
                .or_else(|| current["caption"].as_str().map(str::to_owned))
                .unwrap_or_default();
            let date = date.unwrap_or_else(|| {
                current["date"]
                    .as_str()
                    .unwrap_or_default()
                    .chars()
                    .take(10)
                    .collect()
            });
            let details = input
                .details
                .clone()
                .or_else(|| current["details"].as_str().map(str::to_owned));
            let mut body = event_body(&caption, &date, details.as_ref(), input.products.as_deref());
            if input.products.is_none() {
                body["products"] = current["products"].clone();
            }
            let (_, updated) = client.call(
                Method::Put,
                &format!("events/{id}"),
                &Query::new(),
                Some(&body),
            )?;
            changed(action, &updated)
        }
        (EventAction::Delete, Some(id))
            if !writes && input.start.is_none() && input.end.is_none() =>
        {
            client.call(Method::Delete, &format!("events/{id}"), &Query::new(), None)?;
            structured(&json!({ "action": action.as_str(), "eventId": id, "deleted": true }))
        }
        _ => Err(invalid(
            "list takes start and end; create takes caption, date, details and products; update \
             takes eventId and the fields to change; delete takes eventId",
        )),
    }
}

/// The body of an event Appfigures creates or changes: `products` its
/// product ids, else every product.
fn event_body(
    caption: &str,
    date: &str,
    details: Option<&String>,
    products: Option<&[u64]>,
) -> Value {
    let products = match products {
        Some(ids) if !ids.is_empty() => json!(ids),
        _ => json!(["all"]),
    };
    let mut body = json!({ "caption": caption.trim(), "date": date, "products": products });
    if let Some(details) = details {
        body["details"] = json!(details);
    }
    body
}

/// The answer to a create or an update: the event as Appfigures saved it.
fn changed(action: EventAction, event: &Value) -> Result<ToolResponse, Failure> {
    structured(&json!({ "action": action.as_str(), "event": pick(event, &EVENT_FIELDS) }))
}

/// The account's events, newest first, from `start` to `end` when given.
fn list_events(
    client: &mut Client<'_, impl Transport>,
    input: &ManageEventsInput,
    today: i64,
) -> Result<ToolResponse, Failure> {
    let start = input
        .start
        .as_deref()
        .map(|start| day("start", start, today))
        .transpose()?;
    let end = input
        .end
        .as_deref()
        .map(|end| day("end", end, today))
        .transpose()?;
    let all = client.get("events/", &Query::new())?;
    let mut events = entries(&all)
        .iter()
        .filter(|event| {
            let date = event["date"].as_str().unwrap_or_default();
            let date = date.get(..10).unwrap_or(date);
            start.as_deref().is_none_or(|start| date >= start)
                && end.as_deref().is_none_or(|end| date <= end)
        })
        .map(|event| pick(event, &EVENT_FIELDS))
        .collect::<Vec<_>>();
    events.sort_by(|a, b| {
        let date = |event: &Map<String, Value>| {
            event
                .get("date")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned()
        };
        date(b).cmp(&date(a))
    });
    structured(
        &json!({ "action": EventAction::List.as_str(), "count": events.len(), "events": events }),
    )
}
