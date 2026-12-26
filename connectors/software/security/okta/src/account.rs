// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! Who the token acts as, with their admin roles, and the org.

use mesher_connectors_kit::structured;
use mesher_sdk::ToolResponse;
use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::{Api, Failure, list, pick, text, users};

/// getAccount's input: nothing.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Nothing {}

/// Reads the admin behind the token, their roles and the org's settings; a
/// section Okta refuses is answered under `errors`.
///
/// # Errors
///
/// [`Failure`] when Okta refuses the token or a request fails.
pub(crate) fn get(api: &mut Api<'_>, _input: &Nothing) -> Result<ToolResponse, Failure> {
    let me = api.get("/users/me")?.value;
    let roles = api.try_get(&format!("/users/{}/roles", text(&me["id"])))?;
    let org = api.try_get("/org")?;
    let mut out = Map::new();
    let mut errors = Map::new();
    out.insert(
        "me".into(),
        json!({
            "id": me["id"], "login": me["profile"]["login"],
            "name": users::name(&me["profile"]), "status": me["status"],
        }),
    );
    match roles {
        Ok(page) => {
            let roles = list(&page.value).iter().map(users::role).collect();
            out.insert("roles".into(), roles);
        }
        Err(error) => {
            errors.insert("roles".into(), error.into());
        }
    }
    match org {
        Ok(page) => {
            let fields = ["id", "companyName", "subdomain", "status", "created"];
            let org = Value::Object(pick(&page.value, &fields));
            out.insert("org".into(), org);
        }
        Err(error) => {
            errors.insert("org".into(), error.into());
        }
    }
    out.insert("errors".into(), errors.into());
    structured(&out)
}
