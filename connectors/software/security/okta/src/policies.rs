// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! Policies of one type with the rules they apply, in order.

use mesher_connectors_kit::structured;
use mesher_sdk::ToolResponse;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::{Api, Failure, Query, filled, limit, list as list_of, pick, text};

/// A kind of policy, as Okta names it.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Kind {
    OktaSignOn,
    AccessPolicy,
    Password,
    MfaEnroll,
    ProfileEnrollment,
    IdpDiscovery,
    PostAuthSession,
    EntityRisk,
}

impl Kind {
    fn as_str(self) -> &'static str {
        match self {
            Self::OktaSignOn => "OKTA_SIGN_ON",
            Self::AccessPolicy => "ACCESS_POLICY",
            Self::Password => "PASSWORD",
            Self::MfaEnroll => "MFA_ENROLL",
            Self::ProfileEnrollment => "PROFILE_ENROLLMENT",
            Self::IdpDiscovery => "IDP_DISCOVERY",
            Self::PostAuthSession => "POST_AUTH_SESSION",
            Self::EntityRisk => "ENTITY_RISK",
        }
    }
}

/// listPolicies' input.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct List {
    #[serde(rename = "type")]
    kind: Kind,
    query: Option<String>,
    rules: Option<bool>,
    limit: Option<u64>,
    cursor: Option<String>,
}

/// Lists policies of a type, each with its rules unless told otherwise.
///
/// # Errors
///
/// [`Failure`] when an input cannot be used or Okta refuses.
pub(crate) fn list(api: &mut Api<'_>, input: &List) -> Result<ToolResponse, Failure> {
    let size = limit(input.limit, 10, 20)?;
    let query = match &input.query {
        Some(query) => Some(filled("query", query)?),
        None => None,
    };
    let path = Query::default()
        .text("type", Some(input.kind.as_str()))
        .text("q", query)
        .page(size, input.cursor.as_deref())
        .on("/policies");
    let page = api.get(&path)?;
    let mut policies = Vec::new();
    for policy in list_of(&page.value) {
        let mut out = pick(
            policy,
            &[
                "id",
                "name",
                "description",
                "status",
                "priority",
                "system",
                "lastUpdated",
                "conditions",
                "settings",
            ],
        );
        if input.rules.unwrap_or(true) {
            let id = text(&policy["id"]);
            let rules = api.get(&format!("/policies/{id}/rules"))?.value;
            let rules = list_of(&rules)
                .iter()
                .map(|rule| {
                    Value::Object(pick(
                        rule,
                        &[
                            "id",
                            "name",
                            "status",
                            "priority",
                            "system",
                            "conditions",
                            "actions",
                        ],
                    ))
                })
                .collect();
            out.insert("rules".into(), rules);
        }
        policies.push(Value::Object(out));
    }
    structured(&json!({ "policies": policies, "nextCursor": page.next }))
}
