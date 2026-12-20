// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! Subscriptions: found by filters or reference, read with components and
//! the next renewal, created, changed, and moved between states.

use mesher_connectors_kit::{Failure, structured};
use mesher_sdk::ToolResponse;
use mesher_sdk::http::Method;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Number, Value, json};

use crate::customers::CustomerFields;
use crate::{
    Api, Query, Ref, Which, after, day, invalid, list, lookup, next_page, paging, pick,
    pick_or_null, tool_error, unwrap, which,
};

/// The fields a subscription's summary copies, after its customer and
/// product.
const SUMMARY: &[&str] = &[
    "product_price_point_id",
    "product_price_in_cents",
    "currency",
    "balance_in_cents",
    "total_revenue_in_cents",
    "payment_collection_method",
    "current_period_started_at",
    "current_period_ends_at",
    "next_assessment_at",
    "trial_ended_at",
    "activated_at",
    "created_at",
    "canceled_at",
    "cancel_at_end_of_period",
    "delayed_cancel_at",
    "scheduled_cancellation_at",
    "on_hold_at",
    "automatically_resume_at",
    "expires_at",
    "next_product_id",
    "next_product_price_point_id",
    "coupon_codes",
];

/// The fields `getSubscription` adds to the summary.
const DETAIL: &[&str] = &[
    "previous_state",
    "current_billing_amount_in_cents",
    "credit_balance_in_cents",
    "prepayment_balance_in_cents",
    "signup_revenue",
    "net_terms",
    "snap_day",
    "receives_invoice_emails",
    "cancellation_message",
    "cancellation_method",
    "reason_code",
];

/// The customer fields a subscription shows.
const CUSTOMER: &[&str] = &[
    "id",
    "first_name",
    "last_name",
    "email",
    "organization",
    "reference",
];

/// The product fields a subscription shows.
const PRODUCT: &[&str] = &["id", "handle", "name", "interval", "interval_unit"];

/// The payment profile fields shown (never vault tokens).
pub(crate) const PROFILE: &[&str] = &[
    "id",
    "payment_type",
    "first_name",
    "last_name",
    "masked_card_number",
    "card_type",
    "expiration_month",
    "expiration_year",
    "masked_bank_account_number",
    "bank_name",
    "bank_account_type",
    "billing_country",
    "current_vault",
];

/// A subscription's component fields.
const COMPONENT: &[&str] = &[
    "component_id",
    "component_handle",
    "name",
    "kind",
    "unit_name",
    "allocated_quantity",
    "unit_balance",
    "enabled",
    "price_point_id",
    "price_point_handle",
    "pricing_scheme",
    "archived_at",
];

/// The renewal preview's totals.
const RENEWAL: &[&str] = &[
    "next_assessment_at",
    "subtotal_in_cents",
    "total_discount_in_cents",
    "total_tax_in_cents",
    "total_in_cents",
    "existing_balance_in_cents",
    "total_amount_due_in_cents",
    "uncalculated_taxes",
];

/// A renewal preview line's fields.
const RENEWAL_LINE: &[&str] = &[
    "kind",
    "memo",
    "amount_in_cents",
    "discount_amount_in_cents",
    "product_handle",
    "component_handle",
    "period_range_start",
    "period_range_end",
];

/// An allocation's fields, as `changeSubscription` answers them.
const ALLOCATION: &[&str] = &[
    "component_id",
    "quantity",
    "previous_quantity",
    "price_point_id",
    "memo",
    "timestamp",
    "payment",
];

/// The states in which a subscription renews, so a renewal preview means
/// something.
const RENEWING: &[&str] = &["active", "trialing", "past_due", "soft_failure", "unpaid"];

/// A subscription as lists and writes answer it.
pub(crate) fn summary(api: &Api<'_>, subscription: &Value) -> Map<String, Value> {
    let mut out = pick(subscription, &["id", "state", "reference"]);
    out.insert(
        "customer".into(),
        Value::Object(pick(&subscription["customer"], CUSTOMER)),
    );
    out.insert(
        "product".into(),
        pick_or_null(&subscription["product"], &["id", "handle", "name"]),
    );
    out.extend(pick(subscription, SUMMARY));
    out.insert(
        "url".into(),
        Value::from(api.url(&format!("/subscriptions/{}", subscription["id"]))),
    );
    out
}

/// The subscription a `{"subscription": …}` answer holds, summarized.
fn answered(api: &Api<'_>, answer: &Value) -> Value {
    Value::Object(summary(api, &answer["subscription"]))
}

/// A state `findSubscriptions` filters by.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
enum State {
    Active,
    Trialing,
    PastDue,
    Unpaid,
    Canceled,
    Expired,
    OnHold,
    AwaitingSignup,
    AwaitingSignupDate,
    TrialEnded,
    PendingCancellation,
    PendingRenewal,
    Suspended,
    ExpiredCards,
    PrepaidDunning,
}

impl State {
    /// The state as Maxio's filter names it.
    fn as_str(self) -> &'static str {
        match self {
            Self::Active => "active",
            Self::Trialing => "trialing",
            Self::PastDue => "past_due",
            Self::Unpaid => "unpaid",
            Self::Canceled => "canceled",
            Self::Expired => "expired",
            Self::OnHold => "on_hold",
            Self::AwaitingSignup => "awaiting_signup",
            Self::AwaitingSignupDate => "awaiting_signup_date",
            Self::TrialEnded => "trial_ended",
            Self::PendingCancellation => "pending_cancellation",
            Self::PendingRenewal => "pending_renewal",
            Self::Suspended => "suspended",
            Self::ExpiredCards => "expired_cards",
            Self::PrepaidDunning => "prepaid_dunning",
        }
    }
}

/// The date a subscription filter's `since` and `until` apply to.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase")]
#[expect(
    clippy::enum_variant_names,
    reason = "Maxio's date_field values, which all end in _at"
)]
enum DateField {
    CreatedAt,
    UpdatedAt,
    ActivatedAt,
    CanceledAt,
    ExpiresAt,
    CurrentPeriodStartsAt,
    CurrentPeriodEndsAt,
    TrialStartedAt,
    TrialEndedAt,
}

impl DateField {
    /// The field as Maxio names it.
    fn as_str(self) -> &'static str {
        match self {
            Self::CreatedAt => "created_at",
            Self::UpdatedAt => "updated_at",
            Self::ActivatedAt => "activated_at",
            Self::CanceledAt => "canceled_at",
            Self::ExpiresAt => "expires_at",
            Self::CurrentPeriodStartsAt => "current_period_starts_at",
            Self::CurrentPeriodEndsAt => "current_period_ends_at",
            Self::TrialStartedAt => "trial_started_at",
            Self::TrialEndedAt => "trial_ended_at",
        }
    }
}

/// The order of a subscription list.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase")]
enum Sort {
    SignupDate,
    CreatedAt,
    UpdatedAt,
    PeriodEnd,
    NextAssessment,
    ExpiresAt,
    TotalPayments,
    OpenBalance,
}

impl Sort {
    /// The order as Maxio names it.
    fn as_str(self) -> &'static str {
        match self {
            Self::SignupDate => "signup_date",
            Self::CreatedAt => "created_at",
            Self::UpdatedAt => "updated_at",
            Self::PeriodEnd => "period_end",
            Self::NextAssessment => "next_assessment",
            Self::ExpiresAt => "expires_at",
            Self::TotalPayments => "total_payments",
            Self::OpenBalance => "open_balance",
        }
    }
}

/// A sort direction.
#[derive(Debug, Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Direction {
    Asc,
    Desc,
}

impl Direction {
    /// The direction as Maxio names it.
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Asc => "asc",
            Self::Desc => "desc",
        }
    }
}

/// `findSubscriptions`' input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct Find {
    reference: Option<String>,
    state: Option<State>,
    product: Option<Ref>,
    customer_id: Option<u64>,
    query: Option<String>,
    coupon_code: Option<String>,
    date_field: Option<DateField>,
    since: Option<String>,
    until: Option<String>,
    sort: Option<Sort>,
    direction: Option<Direction>,
    limit: Option<u64>,
    page: Option<u64>,
}

/// Finds subscriptions by filters, or the one with a reference.
///
/// # Errors
///
/// [`Failure::Connector`] for input Maxio would refuse; else as
/// [`Api::get`].
pub(crate) fn find(api: &mut Api<'_>, input: &Find, today: i64) -> Result<ToolResponse, Failure> {
    let (limit, page) = paging(input.limit, input.page)?;
    if let Some(reference) = &input.reference {
        let filtered = input.state.is_some()
            || input.product.is_some()
            || input.customer_id.is_some()
            || input.query.is_some()
            || input.coupon_code.is_some()
            || input.since.is_some()
            || input.until.is_some();
        if filtered {
            return Err(invalid(
                "reference finds one subscription: leave the other filters out",
            ));
        }
        let path = format!(
            "/subscriptions/lookup.json?reference={}",
            mesher_connectors_kit::encode(reference.trim())
        );
        let found = match api.try_get(&path)? {
            Ok(answer) => vec![answered(api, &answer)],
            Err((404, _)) => Vec::new(),
            Err((_, text)) => return Err(tool_error(text)),
        };
        return structured(&json!({ "subscriptions": found, "nextPage": null }));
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
            .unwrap_or(DateField::CreatedAt)
            .as_str()
            .to_owned()
    });
    let product = input
        .product
        .as_ref()
        .map(|product| match product.resolve() {
            Ok(id) => id.to_string(),
            Err(name) => mesher_connectors_kit::encode(&name),
        });
    let path = Query::default()
        .raw("page", Some(page.to_string()))
        .raw("per_page", Some(limit.to_string()))
        .raw("state", input.state.map(|state| state.as_str().to_owned()))
        .raw("product", product)
        .raw("customer_id", input.customer_id.map(|id| id.to_string()))
        .text("q", input.query.as_deref().map(str::trim))
        .text("coupon_code", input.coupon_code.as_deref().map(str::trim))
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
        .on("/subscriptions.json");
    let answer = api.get(&path)?;
    let found: Vec<Value> = unwrap(&answer, "subscription")
        .iter()
        .map(|subscription| Value::Object(summary(api, subscription)))
        .collect();
    let next = next_page(found.len(), limit, page);
    structured(&json!({ "subscriptions": found, "nextPage": next }))
}

/// `getSubscription`'s input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct Get {
    id: Option<u64>,
    reference: Option<String>,
    renewal: Option<bool>,
}

/// Reads a subscription with its customer, product, payment profile,
/// components and (while it renews) the next renewal's preview.
///
/// # Errors
///
/// As [`Api::get`] for the subscription itself; a refused components list
/// or renewal preview is answered under `errors`.
pub(crate) fn get(api: &mut Api<'_>, input: &Get) -> Result<ToolResponse, Failure> {
    let subscription = match which("subscription", input.id, input.reference.as_deref())? {
        Which::Id(id) => api.get(&format!("/subscriptions/{id}.json"))?["subscription"].take(),
        Which::Reference(reference) => lookup(api, "subscription", &reference)?,
    };
    let id = subscription["id"].clone();
    let mut out = summary(api, &subscription);
    let mut customer = pick(&subscription["customer"], CUSTOMER);
    customer.extend(pick(&subscription["customer"], &["phone", "country"]));
    out.insert("customer".into(), Value::Object(customer));
    out.insert(
        "product".into(),
        pick_or_null(&subscription["product"], PRODUCT),
    );
    out.extend(pick(&subscription, DETAIL));
    let profile = if subscription["credit_card"].is_object() {
        &subscription["credit_card"]
    } else {
        &subscription["bank_account"]
    };
    out.insert("paymentProfile".into(), pick_or_null(profile, PROFILE));
    let mut errors = Map::new();
    let components = match api.try_get(&format!("/subscriptions/{id}/components.json"))? {
        Ok(answer) => unwrap(&answer, "component")
            .iter()
            .map(|component| Value::Object(pick(component, COMPONENT)))
            .collect(),
        Err((_, text)) => {
            errors.insert("components".into(), Value::from(text));
            Vec::new()
        }
    };
    out.insert("components".into(), Value::from(components));
    let state = subscription["state"].as_str().unwrap_or_default();
    let mut renewal = Value::Null;
    if input.renewal.unwrap_or(true) && RENEWING.contains(&state) {
        let path = format!("/subscriptions/{id}/renewals/preview.json");
        match api.try_send(Method::Post, &path, &json!({}))? {
            Ok(answer) => {
                let preview = &answer["renewal_preview"];
                let mut next = pick(preview, RENEWAL);
                let lines: Vec<Value> = list(&preview["line_items"])
                    .iter()
                    .map(|line| Value::Object(pick(line, RENEWAL_LINE)))
                    .collect();
                next.insert("lineItems".into(), Value::from(lines));
                renewal = Value::Object(next);
            }
            Err((_, text)) => {
                errors.insert("nextRenewal".into(), Value::from(text));
            }
        }
    }
    out.insert("nextRenewal".into(), renewal);
    if !errors.is_empty() {
        out.insert("errors".into(), Value::Object(errors));
    }
    structured(&out)
}

/// How a subscription's payments are collected.
#[derive(Debug, Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
enum Collection {
    Automatic,
    Remittance,
    Prepaid,
    Invoice,
}

/// A component and its quantity on a new subscription.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct NewComponent {
    component: Ref,
    quantity: Option<Number>,
    enabled: Option<bool>,
    price_point: Option<Ref>,
}

/// `createSubscription`'s input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct Create {
    product: Option<Ref>,
    price_point: Option<Ref>,
    customer_id: Option<u64>,
    customer_reference: Option<String>,
    customer: Option<CustomerFields>,
    payment_profile_id: Option<u64>,
    components: Option<Vec<NewComponent>>,
    coupon_codes: Option<Vec<String>>,
    reference: Option<String>,
    payment_collection_method: Option<Collection>,
    net_terms: Option<u64>,
    next_billing_at: Option<String>,
    currency: Option<String>,
    metafields: Option<Map<String, Value>>,
}

/// The body of a new subscription, checked.
///
/// # Errors
///
/// [`Failure::Connector`] for input Maxio would refuse.
fn creation(input: &Create) -> Result<Map<String, Value>, Failure> {
    let components = input.components.as_deref().unwrap_or_default();
    if input.product.is_none() && components.is_empty() {
        return Err(invalid(
            "give the product (its handle or id), or the components a product-less \
             subscription is built from",
        ));
    }
    if input.price_point.is_some() && input.product.is_none() {
        return Err(invalid("pricePoint needs the product"));
    }
    let customers = [
        input.customer_id.is_some(),
        input.customer_reference.is_some(),
        input.customer.is_some(),
    ];
    if customers.iter().filter(|given| **given).count() != 1 {
        return Err(invalid(
            "give one customer: customerId or customerReference for an existing customer, or \
             customer (firstName, lastName, email) for a new one",
        ));
    }
    let mut body = Map::new();
    if let Some(product) = &input.product {
        product.put(&mut body, "product");
    }
    if let Some(price_point) = &input.price_point {
        price_point.put(&mut body, "product_price_point");
    }
    if let Some(id) = input.customer_id {
        body.insert("customer_id".into(), Value::from(id));
    }
    if let Some(reference) = &input.customer_reference {
        body.insert("customer_reference".into(), Value::from(reference.trim()));
    }
    if let Some(customer) = &input.customer {
        customer.require_new()?;
        body.insert("customer_attributes".into(), customer.body());
    }
    let wanted: Vec<Value> = components
        .iter()
        .map(|item| {
            let mut entry = Map::new();
            entry.insert("component_id".into(), item.component.component());
            if let Some(quantity) = &item.quantity {
                entry.insert("allocated_quantity".into(), Value::Number(quantity.clone()));
            }
            if let Some(enabled) = item.enabled {
                entry.insert("enabled".into(), Value::from(enabled));
            }
            if let Some(price_point) = &item.price_point {
                entry.insert("price_point_id".into(), price_point.value());
            }
            Value::Object(entry)
        })
        .collect();
    if !wanted.is_empty() {
        body.insert("components".into(), Value::from(wanted));
    }
    body.extend(drop_nulls(&json!({
        "payment_profile_id": input.payment_profile_id,
        "coupon_codes": input.coupon_codes,
        "reference": input.reference,
        "payment_collection_method": input.payment_collection_method,
        "net_terms": input.net_terms,
        "next_billing_at": input.next_billing_at,
        "currency": input.currency,
        "metafields": input.metafields,
    })));
    Ok(body)
}

/// Creates a subscription for an existing or new customer.
///
/// # Errors
///
/// [`Failure::Connector`] for input Maxio would refuse; else as
/// [`Api::send`].
pub(crate) fn create(api: &mut Api<'_>, input: &Create) -> Result<ToolResponse, Failure> {
    let body = creation(input)?;
    let answer = api.send(
        Method::Post,
        "/subscriptions.json",
        &json!({ "subscription": body }),
    )?;
    structured(&json!({ "subscription": answered(api, &answer) }))
}

/// When a product or price point change takes effect.
#[derive(Debug, Clone, Copy, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
enum When {
    Renewal,
    Now,
}

/// A component quantity to set.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct Allocation {
    component_id: u64,
    quantity: Number,
    price_point: Option<Ref>,
}

/// `changeSubscription`'s input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct Change {
    id: Option<u64>,
    reference: Option<String>,
    product: Option<Ref>,
    price_point: Option<Ref>,
    when: Option<When>,
    preserve_period: Option<bool>,
    #[expect(
        clippy::struct_field_names,
        reason = "the input's name, cancelProductChange, as the manifest gives it"
    )]
    cancel_product_change: Option<bool>,
    components: Option<Vec<Allocation>>,
    memo: Option<String>,
    payment_profile_id: Option<u64>,
    next_billing_at: Option<String>,
    payment_collection_method: Option<Collection>,
    net_terms: Option<u64>,
    new_reference: Option<String>,
    receives_invoice_emails: Option<bool>,
    expires_at: Option<String>,
}

/// The settings a change writes with one update, and the migration it
/// makes (if any).
type Plan = (Map<String, Value>, Option<Map<String, Value>>);

/// The settings a change writes with one update, and the migration it
/// makes, checked.
///
/// # Errors
///
/// [`Failure::Connector`] for input Maxio would refuse.
fn plan(input: &Change) -> Result<Plan, Failure> {
    let switching = input.product.is_some() || input.price_point.is_some();
    let when = input.when.unwrap_or(When::Renewal);
    let mut problems = Vec::new();
    if !switching && input.when.is_some() {
        problems.push("when applies to a product or pricePoint change");
    }
    if input.preserve_period.is_some() && (when != When::Now || !switching) {
        problems.push("preservePeriod applies to a product change with when now");
    }
    if when == When::Now && input.price_point.is_some() && input.product.is_none() {
        problems.push("a change now migrates the subscription: give the product too");
    }
    if input.cancel_product_change == Some(true) && switching {
        problems.push("cancelProductChange cancels a scheduled change: give no product with it");
    }
    if input.memo.is_some() && input.components.is_none() {
        problems.push("memo goes with components");
    }
    if !problems.is_empty() {
        return Err(invalid(problems.join("; ")));
    }
    let mut settings = Map::new();
    let mut migration = None;
    if switching {
        let mut target = Map::new();
        if let Some(product) = &input.product {
            product.put(&mut target, "product");
        }
        if let Some(price_point) = &input.price_point {
            price_point.put(&mut target, "product_price_point");
        }
        if when == When::Now {
            target.insert(
                "preserve_period".into(),
                Value::from(input.preserve_period.unwrap_or(true)),
            );
            migration = Some(target);
        } else {
            settings.extend(target);
            settings.insert("product_change_delayed".into(), Value::from(true));
        }
    }
    if input.cancel_product_change == Some(true) {
        settings.insert("next_product_id".into(), Value::from(""));
    }
    settings.extend(drop_nulls(&json!({
        "next_billing_at": input.next_billing_at,
        "payment_collection_method": input.payment_collection_method,
        "net_terms": input.net_terms,
        "reference": input.new_reference,
        "receives_invoice_emails": input.receives_invoice_emails,
        "expires_at": input.expires_at,
    })));
    let nothing = settings.is_empty()
        && migration.is_none()
        && input.components.as_deref().unwrap_or_default().is_empty()
        && input.payment_profile_id.is_none();
    if nothing {
        return Err(invalid(
            "nothing to change: give a product or pricePoint, components, paymentProfileId, \
             cancelProductChange or a setting",
        ));
    }
    Ok((settings, migration))
}

/// The id of the subscription `id` or `reference` names.
///
/// # Errors
///
/// As [`which`] and [`lookup`].
pub(crate) fn subscription_id(
    api: &mut Api<'_>,
    id: Option<u64>,
    reference: Option<&str>,
) -> Result<u64, Failure> {
    match which("subscription", id, reference)? {
        Which::Id(id) => Ok(id),
        Which::Reference(reference) => Ok(lookup(api, "subscription", &reference)?["id"]
            .as_u64()
            .unwrap_or_default()),
    }
}

/// Changes a subscription: settings and a scheduled product change in one
/// update, a migration now, component quantities, the default payment
/// profile; then reads it back.
///
/// # Errors
///
/// [`Failure::Connector`] for input Maxio would refuse; a refusal after
/// some steps names what was already done.
pub(crate) fn change(api: &mut Api<'_>, input: &Change) -> Result<ToolResponse, Failure> {
    let (settings, migration) = plan(input)?;
    let id = subscription_id(api, input.id, input.reference.as_deref())?;
    let mut done: Vec<&str> = Vec::new();
    let base = format!("/subscriptions/{id}");
    if !settings.is_empty() {
        let label = if settings.contains_key("product_change_delayed") {
            "settings and the product change at renewal"
        } else {
            "settings"
        };
        step(
            api,
            label,
            (Method::Put, format!("{base}.json")),
            &json!({ "subscription": settings }),
            &mut done,
        )?;
    }
    if let Some(migration) = migration {
        step(
            api,
            "the product change now",
            (Method::Post, format!("{base}/migrations.json")),
            &json!({ "migration": migration }),
            &mut done,
        )?;
    }
    let mut allocations = Value::Null;
    let wanted = input.components.as_deref().unwrap_or_default();
    if !wanted.is_empty() {
        let entries: Vec<Value> = wanted
            .iter()
            .map(|item| {
                let mut entry = Map::new();
                entry.insert("component_id".into(), Value::from(item.component_id));
                entry.insert("quantity".into(), Value::Number(item.quantity.clone()));
                if let Some(price_point) = &item.price_point {
                    entry.insert("price_point_id".into(), price_point.value());
                }
                if let Some(memo) = &input.memo {
                    entry.insert("memo".into(), Value::from(memo.as_str()));
                }
                Value::Object(entry)
            })
            .collect();
        let answer = step(
            api,
            "the component quantities",
            (Method::Post, format!("{base}/allocations.json")),
            &json!({ "allocations": entries }),
            &mut done,
        )?;
        allocations = Value::from(
            unwrap(&answer, "allocation")
                .iter()
                .map(|allocation| Value::Object(pick(allocation, ALLOCATION)))
                .collect::<Vec<_>>(),
        );
    }
    if let Some(profile) = input.payment_profile_id {
        step(
            api,
            "the default payment profile",
            (
                Method::Post,
                format!("{base}/payment_profiles/{profile}/change_payment_profile.json"),
            ),
            &json!({}),
            &mut done,
        )?;
    }
    let mut out = Map::new();
    match api.try_get(&format!("{base}.json"))? {
        Ok(answer) => {
            out.insert("subscription".into(), answered(api, &answer));
        }
        Err((_, text)) => {
            out.insert("subscription".into(), json!({ "id": id }));
            out.insert("readError".into(), Value::from(text));
        }
    }
    out.insert("done".into(), Value::from(done));
    out.insert("allocations".into(), allocations);
    structured(&out)
}

/// A move between states.
#[derive(Debug, Clone, Copy, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
enum Action {
    CancelNow,
    CancelAtPeriodEnd,
    StopCancellation,
    Pause,
    Resume,
    Reactivate,
}

impl Action {
    /// The action as inputs name it.
    fn as_str(self) -> &'static str {
        match self {
            Self::CancelNow => "cancelNow",
            Self::CancelAtPeriodEnd => "cancelAtPeriodEnd",
            Self::StopCancellation => "stopCancellation",
            Self::Pause => "pause",
            Self::Resume => "resume",
            Self::Reactivate => "reactivate",
        }
    }
}

/// `setSubscriptionState`'s input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct SetState {
    id: Option<u64>,
    reference: Option<String>,
    action: Action,
    message: Option<String>,
    reason_code: Option<String>,
    resume_at: Option<String>,
    include_trial: Option<bool>,
    preserve_balance: Option<bool>,
    coupon_code: Option<String>,
    resume_period: Option<bool>,
}

/// The request an action sends: method, path under the subscription and
/// body, checked.
///
/// # Errors
///
/// [`Failure::Connector`] naming the fields the action does not take.
fn transition(input: &SetState) -> Result<(Method, &'static str, Value), Failure> {
    let cancels = matches!(input.action, Action::CancelNow | Action::CancelAtPeriodEnd);
    let fields = [
        ("message", input.message.is_some(), cancels),
        ("reasonCode", input.reason_code.is_some(), cancels),
        (
            "resumeAt",
            input.resume_at.is_some(),
            input.action == Action::Pause,
        ),
        (
            "includeTrial",
            input.include_trial.is_some(),
            input.action == Action::Reactivate,
        ),
        (
            "preserveBalance",
            input.preserve_balance.is_some(),
            input.action == Action::Reactivate,
        ),
        (
            "couponCode",
            input.coupon_code.is_some(),
            input.action == Action::Reactivate,
        ),
        (
            "resumePeriod",
            input.resume_period.is_some(),
            input.action == Action::Reactivate,
        ),
    ];
    let stray: Vec<&str> = fields
        .iter()
        .filter(|(_, given, allowed)| *given && !allowed)
        .map(|(name, _, _)| *name)
        .collect();
    if !stray.is_empty() {
        return Err(invalid(format!(
            "{} {} not apply to {}",
            stray.join(", "),
            if stray.len() == 1 { "does" } else { "do" },
            input.action.as_str()
        )));
    }
    let cancellation = drop_nulls(&json!({
        "cancellation_message": input.message,
        "reason_code": input.reason_code,
    }));
    let wrapped = if cancellation.is_empty() {
        Value::Null
    } else {
        json!({ "subscription": cancellation })
    };
    Ok(match input.action {
        Action::CancelNow => (Method::Delete, ".json", wrapped),
        Action::CancelAtPeriodEnd => (
            Method::Post,
            "/delayed_cancel.json",
            if wrapped.is_null() {
                json!({})
            } else {
                wrapped
            },
        ),
        Action::StopCancellation => (Method::Delete, "/delayed_cancel.json", Value::Null),
        Action::Pause => (
            Method::Post,
            "/hold.json",
            input.resume_at.as_ref().map_or_else(
                || json!({}),
                |at| json!({ "hold": { "automatically_resume_at": at } }),
            ),
        ),
        Action::Resume => (Method::Post, "/resume.json", json!({})),
        Action::Reactivate => (
            Method::Put,
            "/reactivate.json",
            Value::Object(drop_nulls(&json!({
                "include_trial": input.include_trial,
                "preserve_balance": input.preserve_balance,
                "coupon_code": input.coupon_code,
                "resume": input.resume_period,
            }))),
        ),
    })
}

/// The fields of `value` (an object) that are not null.
fn drop_nulls(value: &Value) -> Map<String, Value> {
    value
        .as_object()
        .into_iter()
        .flatten()
        .filter(|(_, field)| !field.is_null())
        .map(|(key, field)| (key.clone(), field.clone()))
        .collect()
}

/// Sends one step of a change and notes it as done; a refusal names the
/// steps done before it.
///
/// # Errors
///
/// As [`Api::try_send`]; a refusal as a tool error naming `done`.
fn step(
    api: &mut Api<'_>,
    label: &'static str,
    (method, path): (Method, String),
    body: &Value,
    done: &mut Vec<&'static str>,
) -> Result<Value, Failure> {
    let answer = api
        .try_send(method, &path, body)?
        .map_err(|(_, text)| tool_error(after(done, &text)))?;
    done.push(label);
    Ok(answer)
}

/// Cancels (now or at the period's end), stops a scheduled cancellation,
/// pauses, resumes or reactivates a subscription, and answers its state.
///
/// # Errors
///
/// [`Failure::Connector`] for input Maxio would refuse; else as
/// [`Api::send`].
pub(crate) fn set_state(api: &mut Api<'_>, input: &SetState) -> Result<ToolResponse, Failure> {
    let (method, suffix, body) = transition(input)?;
    let id = subscription_id(api, input.id, input.reference.as_deref())?;
    let base = format!("/subscriptions/{id}");
    let answer = api.send(method, &format!("{base}{suffix}"), &body)?;
    let (message, subscription) = if answer.get("subscription").is_some() {
        (Value::Null, answered(api, &answer))
    } else {
        let read = api
            .try_get(&format!("{base}.json"))?
            .map_err(|(_, text)| tool_error(after(&[input.action.as_str()], &text)))?;
        (answer["message"].clone(), answered(api, &read))
    };
    structured(&json!({
        "action": input.action.as_str(),
        "message": message,
        "subscription": subscription,
    }))
}
