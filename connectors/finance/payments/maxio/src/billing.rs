// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! Invoices, the product catalog with its price points, and metered
//! usage.

use mesher_connectors_kit::{Failure, encode, structured};
use mesher_sdk::ToolResponse;
use mesher_sdk::http::Method;
use serde::Deserialize;
use serde_json::{Map, Number, Value, json};

use crate::subscriptions::{Direction, subscription_id};
use crate::{Api, Query, Ref, day, invalid, list, next_page, paging, pick, unwrap};

/// The fields an invoice shows.
const INVOICE: &[&str] = &[
    "uid",
    "number",
    "status",
    "issue_date",
    "due_date",
    "paid_date",
    "subscription_id",
    "customer_id",
    "currency",
    "collection_method",
    "product_name",
    "subtotal_amount",
    "discount_amount",
    "tax_amount",
    "total_amount",
    "credit_amount",
    "paid_amount",
    "refund_amount",
    "due_amount",
    "public_url",
];

/// An invoice line's fields.
const LINE: &[&str] = &[
    "title",
    "description",
    "quantity",
    "unit_price",
    "subtotal_amount",
    "discount_amount",
    "tax_amount",
    "total_amount",
    "period_range_start",
    "period_range_end",
    "product_id",
    "component_id",
    "price_point_id",
];

/// An invoice payment's fields.
const PAYMENT: &[&str] = &[
    "transaction_time",
    "memo",
    "original_amount",
    "applied_amount",
    "transaction_id",
    "prepayment",
];

/// An invoice as answers show it, with its lines and payments when asked.
fn invoice(found: &Value, details: bool) -> Value {
    let mut out = pick(found, INVOICE);
    out.insert(
        "customer".into(),
        Value::Object(pick(
            &found["customer"],
            &["first_name", "last_name", "organization", "email"],
        )),
    );
    if details {
        let lines: Vec<Value> = list(&found["line_items"])
            .iter()
            .map(|line| Value::Object(pick(line, LINE)))
            .collect();
        let payments: Vec<Value> = list(&found["payments"])
            .iter()
            .map(|payment| {
                let mut entry = pick(payment, PAYMENT);
                entry.insert("method".into(), payment["payment_method"]["type"].clone());
                Value::Object(entry)
            })
            .collect();
        out.insert("lineItems".into(), Value::from(lines));
        out.insert("payments".into(), Value::from(payments));
    }
    Value::Object(out)
}

/// An invoice status.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Status {
    Draft,
    Open,
    Pending,
    Paid,
    Voided,
    Canceled,
    Processing,
}

impl Status {
    /// The status as Maxio names it.
    fn as_str(self) -> &'static str {
        match self {
            Self::Draft => "draft",
            Self::Open => "open",
            Self::Pending => "pending",
            Self::Paid => "paid",
            Self::Voided => "voided",
            Self::Canceled => "canceled",
            Self::Processing => "processing",
        }
    }
}

/// The date an invoice filter's `since` and `until` apply to.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase")]
enum InvoiceDate {
    IssueDate,
    DueDate,
    PaidDate,
    CreatedAt,
    UpdatedAt,
}

impl InvoiceDate {
    /// The field as Maxio names it.
    fn as_str(self) -> &'static str {
        match self {
            Self::IssueDate => "issue_date",
            Self::DueDate => "due_date",
            Self::PaidDate => "paid_date",
            Self::CreatedAt => "created_at",
            Self::UpdatedAt => "updated_at",
        }
    }
}

/// The order of an invoice list.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase")]
enum InvoiceSort {
    Number,
    IssueDate,
    DueDate,
    TotalAmount,
    DueAmount,
    Status,
    CreatedAt,
    UpdatedAt,
}

impl InvoiceSort {
    /// The order as Maxio names it.
    fn as_str(self) -> &'static str {
        match self {
            Self::Number => "number",
            Self::IssueDate => "issue_date",
            Self::DueDate => "due_date",
            Self::TotalAmount => "total_amount",
            Self::DueAmount => "due_amount",
            Self::Status => "status",
            Self::CreatedAt => "created_at",
            Self::UpdatedAt => "updated_at",
        }
    }
}

/// `findInvoices`' input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct FindInvoices {
    uid: Option<String>,
    status: Option<Status>,
    subscription_id: Option<u64>,
    customer_id: Option<u64>,
    number: Option<String>,
    date_field: Option<InvoiceDate>,
    since: Option<String>,
    until: Option<String>,
    sort: Option<InvoiceSort>,
    direction: Option<Direction>,
    details: Option<bool>,
    limit: Option<u64>,
    page: Option<u64>,
}

/// Finds invoices by status, subscription, customer, number or dates, or
/// reads one by its uid with its lines and payments.
///
/// # Errors
///
/// [`Failure::Connector`] for input Maxio would refuse; else as
/// [`Api::get`].
pub(crate) fn find_invoices(
    api: &mut Api<'_>,
    input: &FindInvoices,
    today: i64,
) -> Result<ToolResponse, Failure> {
    let (limit, page) = paging(input.limit, input.page)?;
    if let Some(uid) = input.uid.as_deref().map(str::trim) {
        let filtered = input.status.is_some()
            || input.subscription_id.is_some()
            || input.customer_id.is_some()
            || input.number.is_some()
            || input.since.is_some()
            || input.until.is_some();
        if filtered {
            return Err(invalid("uid reads one invoice: leave the filters out"));
        }
        let found = api.get(&format!("/invoices/{}.json", encode(uid)))?;
        return structured(&json!({ "invoices": [invoice(&found, true)], "nextPage": null }));
    }
    if input.date_field.is_some() && input.since.is_none() && input.until.is_none() {
        return Err(invalid("dateField needs since or until"));
    }
    let since = input
        .since
        .as_deref()
        .map(|value| day("since", value, today))
        .transpose()?;
    let until = input
        .until
        .as_deref()
        .map(|value| day("until", value, today))
        .transpose()?;
    let date_field = (since.is_some() || until.is_some()).then(|| {
        input
            .date_field
            .unwrap_or(InvoiceDate::IssueDate)
            .as_str()
            .to_owned()
    });
    let details = input.details.unwrap_or(false);
    let path = Query::default()
        .raw("page", Some(page.to_string()))
        .raw("per_page", Some(limit.to_string()))
        .raw(
            "status",
            input.status.map(|status| status.as_str().to_owned()),
        )
        .raw(
            "subscription_id",
            input.subscription_id.map(|id| id.to_string()),
        )
        .raw("customer_ids", input.customer_id.map(|id| id.to_string()))
        .text("number", input.number.as_deref().map(str::trim))
        .raw("date_field", date_field)
        .raw("start_date", since)
        .raw("end_date", until)
        .raw("sort", input.sort.map(|sort| sort.as_str().to_owned()))
        .raw(
            "direction",
            input
                .direction
                .map(|direction| direction.as_str().to_owned()),
        )
        .raw("line_items", details.then(|| "true".to_owned()))
        .raw("payments", details.then(|| "true".to_owned()))
        .on("/invoices.json");
    let answer = api.get(&path)?;
    let found: Vec<Value> = list(&answer["invoices"])
        .iter()
        .map(|found| invoice(found, details))
        .collect();
    let next = next_page(found.len(), limit, page);
    structured(&json!({ "invoices": found, "nextPage": next }))
}

/// The site fields `listCatalog` shows.
const SITE: &[&str] = &[
    "id",
    "name",
    "subdomain",
    "currency",
    "test",
    "default_payment_collection_method",
    "schedule_subscription_cancellation_enabled",
    "relationship_invoicing_enabled",
];

/// A product's fields.
const PRODUCT: &[&str] = &[
    "id",
    "handle",
    "name",
    "description",
    "price_in_cents",
    "interval",
    "interval_unit",
    "default_product_price_point_id",
    "archived_at",
];

/// A product price point's fields.
const PRODUCT_PRICE: &[&str] = &[
    "id",
    "handle",
    "name",
    "type",
    "price_in_cents",
    "interval",
    "interval_unit",
    "trial_price_in_cents",
    "trial_interval",
    "trial_interval_unit",
    "initial_charge_in_cents",
    "archived_at",
];

/// A component's fields.
const COMPONENT: &[&str] = &[
    "id",
    "handle",
    "name",
    "kind",
    "unit_name",
    "pricing_scheme",
    "unit_price",
    "product_family_id",
    "product_family_handle",
    "default_price_point_id",
    "recurring",
    "archived",
];

/// A component price point's fields.
const COMPONENT_PRICE: &[&str] = &[
    "id",
    "handle",
    "name",
    "type",
    "default",
    "pricing_scheme",
    "interval",
    "interval_unit",
    "archived_at",
];

/// The pages of 200 a catalog list reads at most.
const MAX_PAGES: u64 = 5;

/// A part of the catalog.
#[derive(Debug, Clone, Copy, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
enum Part {
    Products,
    Components,
}

/// `listCatalog`'s input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct ListCatalog {
    include: Option<Vec<Part>>,
    include_archived: Option<bool>,
}

/// Every item of a paged list, 200 a page, up to [`MAX_PAGES`] pages, and
/// whether more were left.
///
/// # Errors
///
/// As [`Api::get`].
fn every(
    api: &mut Api<'_>,
    path: &str,
    items: &dyn Fn(&Value) -> Vec<Value>,
) -> Result<(Vec<Value>, bool), Failure> {
    let mut all = Vec::new();
    for page in 1..=MAX_PAGES {
        let separator = if path.contains('?') { '&' } else { '?' };
        let answer = api.get(&format!("{path}{separator}per_page=200&page={page}"))?;
        let found = items(&answer);
        let full = found.len() >= 200;
        all.extend(found);
        if !full {
            return Ok((all, false));
        }
    }
    Ok((all, true))
}

/// The price points of `owner` (`product_id` or `component_id`) `id`.
fn prices_of(prices: &[Value], owner: &str, id: &Value, fields: &[&str]) -> Vec<Value> {
    prices
        .iter()
        .filter(|price| &price[owner] == id)
        .map(|price| {
            let mut out = pick(price, fields);
            if owner == "component_id" {
                let tiers: Vec<Value> = list(&price["prices"])
                    .iter()
                    .map(|tier| {
                        Value::Object(pick(
                            tier,
                            &["starting_quantity", "ending_quantity", "unit_price"],
                        ))
                    })
                    .collect();
                out.insert("prices".into(), Value::from(tiers));
            }
            Value::Object(out)
        })
        .collect()
}

/// Lists the site, its products and components, each with its price
/// points (catalog ones; a subscription's custom prices are left out).
///
/// # Errors
///
/// As [`Api::get`].
pub(crate) fn list_catalog(
    api: &mut Api<'_>,
    input: &ListCatalog,
) -> Result<ToolResponse, Failure> {
    let parts = input
        .include
        .clone()
        .unwrap_or_else(|| vec![Part::Products, Part::Components]);
    if parts.is_empty() {
        return Err(invalid(
            "include lists products, components or both: leave it out for both",
        ));
    }
    let archived = input.include_archived.unwrap_or(false);
    let archived_query = (!archived).then(|| "&filter[archived_at]=null".to_owned());
    let site = api.get("/site.json")?;
    let mut out = Map::new();
    out.insert("site".into(), Value::Object(pick(&site["site"], SITE)));
    let mut truncated = false;
    let tables = [
        (
            Part::Products,
            "products",
            "/products.json",
            "product",
            "/products_price_points.json",
            "product_id",
            PRODUCT,
            PRODUCT_PRICE,
        ),
        (
            Part::Components,
            "components",
            "/components.json",
            "component",
            "/components_price_points.json",
            "component_id",
            COMPONENT,
            COMPONENT_PRICE,
        ),
    ];
    for (part, name, path, key, prices_path, owner, fields, price_fields) in tables {
        if !parts.contains(&part) {
            continue;
        }
        let items_path = if archived {
            format!("{path}?include_archived=true")
        } else {
            path.to_owned()
        };
        let (items, more) = every(api, &items_path, &|answer| unwrap(answer, key))?;
        let prices_path = format!(
            "{prices_path}?filter[type]=catalog,default{}",
            archived_query.as_deref().unwrap_or_default()
        );
        let (prices, more_prices) = every(api, &prices_path, &|answer| {
            list(&answer["price_points"]).to_vec()
        })?;
        truncated = truncated || more || more_prices;
        let shown: Vec<Value> = items
            .iter()
            .map(|item| {
                let mut entry = pick(item, fields);
                if part == Part::Products {
                    entry.insert(
                        "family".into(),
                        Value::Object(pick(&item["product_family"], &["id", "handle", "name"])),
                    );
                }
                entry.insert(
                    "pricePoints".into(),
                    Value::from(prices_of(&prices, owner, &item["id"], price_fields)),
                );
                Value::Object(entry)
            })
            .collect();
        out.insert(name.into(), Value::from(shown));
    }
    out.insert("truncated".into(), Value::from(truncated));
    structured(&out)
}

/// `recordUsage`'s input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct RecordUsage {
    id: Option<u64>,
    reference: Option<String>,
    component: Ref,
    quantity: Number,
    memo: Option<String>,
    price_point: Option<Ref>,
}

/// The usage fields answered.
const USAGE: &[&str] = &[
    "id",
    "subscription_id",
    "component_id",
    "component_handle",
    "quantity",
    "memo",
    "price_point_id",
    "created_at",
];

/// Records metered or prepaid usage of a component on a subscription (a
/// negative quantity deducts).
///
/// # Errors
///
/// [`Failure::Connector`] for input Maxio would refuse; else as
/// [`Api::send`].
pub(crate) fn record_usage(
    api: &mut Api<'_>,
    input: &RecordUsage,
) -> Result<ToolResponse, Failure> {
    if input
        .quantity
        .as_f64()
        .is_some_and(|quantity| quantity == 0.0)
    {
        return Err(invalid(
            "quantity must not be 0: a negative quantity deducts usage",
        ));
    }
    let component = input.component.component_path();
    let id = subscription_id(api, input.id, input.reference.as_deref())?;
    let mut usage = Map::new();
    usage.insert("quantity".into(), Value::Number(input.quantity.clone()));
    if let Some(memo) = &input.memo {
        usage.insert("memo".into(), Value::from(memo.as_str()));
    }
    if let Some(price_point) = &input.price_point {
        usage.insert("price_point_id".into(), price_point.value());
    }
    let answer = api.send(
        Method::Post,
        &format!("/subscriptions/{id}/components/{component}/usages.json"),
        &json!({ "usage": usage }),
    )?;
    structured(&json!({ "usage": pick(&answer["usage"], USAGE) }))
}
