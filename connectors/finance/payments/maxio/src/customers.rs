// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! Customers: found by search or reference, read with their subscriptions
//! and payment profiles, created and updated.

use mesher_connectors_kit::{Failure, structured};
use mesher_sdk::ToolResponse;
use mesher_sdk::http::Method;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::subscriptions::{Direction, PROFILE, summary};
use crate::{
    Api, Query, Which, day, invalid, lookup, next_page, paging, pick, tool_error, unwrap, which,
};

/// The fields a customer shows.
const CUSTOMER: &[&str] = &[
    "id",
    "first_name",
    "last_name",
    "email",
    "cc_emails",
    "organization",
    "reference",
    "phone",
    "address",
    "address_2",
    "city",
    "state",
    "zip",
    "country",
    "vat_number",
    "tax_exempt",
    "locale",
    "parent_id",
    "created_at",
    "updated_at",
];

/// A customer as answers show it, with where it opens in Maxio's app.
fn shown(api: &Api<'_>, customer: &Value) -> Map<String, Value> {
    let mut out = pick(customer, CUSTOMER);
    out.insert(
        "url".into(),
        Value::from(api.url(&format!("/customers/{}", customer["id"]))),
    );
    out
}

/// The date a customer filter's `since` and `until` apply to.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase")]
enum DateField {
    CreatedAt,
    UpdatedAt,
}

/// `findCustomers`' input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct Find {
    query: Option<String>,
    reference: Option<String>,
    date_field: Option<DateField>,
    since: Option<String>,
    until: Option<String>,
    direction: Option<Direction>,
    limit: Option<u64>,
    page: Option<u64>,
}

/// Finds customers by a search (email, name, organization, reference or
/// id), by dates, or the one with a reference.
///
/// # Errors
///
/// [`Failure::Connector`] for input Maxio would refuse; else as
/// [`Api::get`].
pub(crate) fn find(api: &mut Api<'_>, input: &Find, today: i64) -> Result<ToolResponse, Failure> {
    let (limit, page) = paging(input.limit, input.page)?;
    if let Some(reference) = input.reference.as_deref().map(str::trim) {
        if input.query.is_some() || input.since.is_some() || input.until.is_some() {
            return Err(invalid(
                "reference finds one customer: leave query, since and until out",
            ));
        }
        let path = format!(
            "/customers/lookup.json?reference={}",
            mesher_connectors_kit::encode(reference)
        );
        let found = match api.try_get(&path)? {
            Ok(answer) => vec![Value::Object(shown(api, &answer["customer"]))],
            Err((404, _)) => Vec::new(),
            Err((_, text)) => return Err(tool_error(text)),
        };
        return structured(&json!({ "customers": found, "nextPage": null }));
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
        match input.date_field.unwrap_or(DateField::CreatedAt) {
            DateField::CreatedAt => "created_at",
            DateField::UpdatedAt => "updated_at",
        }
        .to_owned()
    });
    let path = Query::default()
        .raw("page", Some(page.to_string()))
        .raw("per_page", Some(limit.to_string()))
        .text("q", input.query.as_deref().map(str::trim))
        .raw("date_field", date_field)
        .raw("start_date", since)
        .raw("end_date", until)
        .raw(
            "direction",
            input
                .direction
                .map(|direction| direction.as_str().to_owned()),
        )
        .on("/customers.json");
    let answer = api.get(&path)?;
    let found: Vec<Value> = unwrap(&answer, "customer")
        .iter()
        .map(|customer| Value::Object(shown(api, customer)))
        .collect();
    let next = next_page(found.len(), limit, page);
    structured(&json!({ "customers": found, "nextPage": next }))
}

/// `getCustomer`'s input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct Get {
    id: Option<u64>,
    reference: Option<String>,
}

/// Reads a customer with their subscriptions and payment profiles.
///
/// # Errors
///
/// As [`Api::get`] for the customer itself; a refused subscriptions or
/// payment profile list is answered under `errors`.
pub(crate) fn get(api: &mut Api<'_>, input: &Get) -> Result<ToolResponse, Failure> {
    let customer = match which("customer", input.id, input.reference.as_deref())? {
        Which::Id(id) => api.get(&format!("/customers/{id}.json"))?["customer"].take(),
        Which::Reference(reference) => lookup(api, "customer", &reference)?,
    };
    let id = customer["id"].clone();
    let mut out = shown(api, &customer);
    let mut errors = Map::new();
    let sections = [
        (
            "subscriptions",
            format!("/customers/{id}/subscriptions.json"),
            "subscription",
        ),
        (
            "paymentProfiles",
            format!("/payment_profiles.json?customer_id={id}"),
            "payment_profile",
        ),
    ];
    for (name, path, key) in sections {
        let items = match api.try_get(&path)? {
            Ok(answer) => unwrap(&answer, key)
                .iter()
                .map(|item| {
                    Value::Object(if key == "subscription" {
                        summary(api, item)
                    } else {
                        pick(item, PROFILE)
                    })
                })
                .collect(),
            Err((_, text)) => {
                errors.insert(name.into(), Value::from(text));
                Vec::new()
            }
        };
        out.insert(name.into(), Value::from(items));
    }
    if !errors.is_empty() {
        out.insert("errors".into(), Value::Object(errors));
    }
    structured(&out)
}

/// A customer's fields as agents give them, sent as Maxio names them.
#[derive(Debug, Default, Deserialize, Serialize)]
#[serde(
    deny_unknown_fields,
    rename_all(deserialize = "camelCase", serialize = "snake_case")
)]
pub(crate) struct CustomerFields {
    #[serde(skip_serializing_if = "Option::is_none")]
    first_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    last_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    email: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    cc_emails: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    organization: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    reference: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    phone: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    address: Option<String>,
    #[serde(
        rename(deserialize = "address2", serialize = "address_2"),
        skip_serializing_if = "Option::is_none"
    )]
    address2: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    city: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    state: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    zip: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    country: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    vat_number: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    tax_exempt: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    locale: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    parent_id: Option<u64>,
}

impl CustomerFields {
    /// The fields as Maxio's `customer` object takes them.
    pub(crate) fn body(&self) -> Value {
        serde_json::to_value(self).unwrap_or_default()
    }

    /// Checks a new customer has what Maxio requires.
    ///
    /// # Errors
    ///
    /// [`Failure::Connector`] naming the missing fields.
    pub(crate) fn require_new(&self) -> Result<(), Failure> {
        let missing: Vec<&str> = [
            ("firstName", &self.first_name),
            ("lastName", &self.last_name),
            ("email", &self.email),
        ]
        .iter()
        .filter(|(_, value)| value.as_deref().is_none_or(|text| text.trim().is_empty()))
        .map(|(name, _)| *name)
        .collect();
        if missing.is_empty() {
            Ok(())
        } else {
            Err(invalid(format!(
                "a new customer needs firstName, lastName and email: {} missing",
                missing.join(", ")
            )))
        }
    }
}

/// `saveCustomer`'s input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct Save {
    id: Option<u64>,
    first_name: Option<String>,
    last_name: Option<String>,
    email: Option<String>,
    cc_emails: Option<String>,
    organization: Option<String>,
    reference: Option<String>,
    phone: Option<String>,
    address: Option<String>,
    address2: Option<String>,
    city: Option<String>,
    state: Option<String>,
    zip: Option<String>,
    country: Option<String>,
    vat_number: Option<String>,
    tax_exempt: Option<bool>,
    locale: Option<String>,
    parent_id: Option<u64>,
}

impl Save {
    /// The fields to write.
    fn fields(&self) -> CustomerFields {
        CustomerFields {
            first_name: self.first_name.clone(),
            last_name: self.last_name.clone(),
            email: self.email.clone(),
            cc_emails: self.cc_emails.clone(),
            organization: self.organization.clone(),
            reference: self.reference.clone(),
            phone: self.phone.clone(),
            address: self.address.clone(),
            address2: self.address2.clone(),
            city: self.city.clone(),
            state: self.state.clone(),
            zip: self.zip.clone(),
            country: self.country.clone(),
            vat_number: self.vat_number.clone(),
            tax_exempt: self.tax_exempt,
            locale: self.locale.clone(),
            parent_id: self.parent_id,
        }
    }
}

/// Updates the customer with `id`, or the one with the `reference`, or
/// creates one when no customer has it (or neither is given).
///
/// # Errors
///
/// [`Failure::Connector`] for input Maxio would refuse; else as
/// [`Api::send`].
pub(crate) fn save(api: &mut Api<'_>, input: &Save) -> Result<ToolResponse, Failure> {
    let fields = input.fields();
    let body = fields.body();
    let given = body.as_object().map_or(0, Map::len);
    let only_reference = given == 1 && input.reference.is_some();
    if given == 0 || (input.id.is_none() && only_reference) {
        return Err(invalid(
            "nothing to save: give the fields to set (firstName, lastName and email for a new \
             customer)",
        ));
    }
    let existing = match (input.id, input.reference.as_deref().map(str::trim)) {
        (Some(id), _) => Some(id),
        (None, Some(reference)) => {
            let path = format!(
                "/customers/lookup.json?reference={}",
                mesher_connectors_kit::encode(reference)
            );
            match api.try_get(&path)? {
                Ok(found) => Some(found["customer"]["id"].as_u64().unwrap_or_default()),
                Err((404, _)) => None,
                Err((_, text)) => return Err(tool_error(text)),
            }
        }
        (None, None) => None,
    };
    let wrapped = json!({ "customer": body });
    let answer = if let Some(id) = existing {
        api.send(Method::Put, &format!("/customers/{id}.json"), &wrapped)?
    } else {
        fields.require_new()?;
        api.send(Method::Post, "/customers.json", &wrapped)?
    };
    structured(&json!({
        "created": existing.is_none(),
        "customer": shown(api, &answer["customer"]),
    }))
}
