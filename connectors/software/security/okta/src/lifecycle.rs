// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! A user's lifecycle: activation, suspension, unlocking, deactivation,
//! password and factor resets, and signing out.

use mesher_connectors_kit::{encode, structured};
use mesher_sdk::ToolResponse;
use mesher_sdk::http::Method;
use serde::Deserialize;
use serde_json::Value;

use crate::{Api, Failure, filled, invalid, pick, text, tool_error, users};

/// What to do to the user.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
enum Action {
    Activate,
    Reactivate,
    Suspend,
    Unsuspend,
    Unlock,
    Deactivate,
    ResetPassword,
    ExpirePassword,
    ResetFactors,
    SignOut,
}

impl Action {
    /// Its name as the input gives it, and its path under
    /// `/users/{id}/lifecycle/` (signing out has none).
    fn names(self) -> (&'static str, &'static str) {
        match self {
            Self::Activate => ("activate", "activate"),
            Self::Reactivate => ("reactivate", "reactivate"),
            Self::Suspend => ("suspend", "suspend"),
            Self::Unsuspend => ("unsuspend", "unsuspend"),
            Self::Unlock => ("unlock", "unlock"),
            Self::Deactivate => ("deactivate", "deactivate"),
            Self::ResetPassword => ("resetPassword", "reset_password"),
            Self::ExpirePassword => ("expirePassword", "expire_password"),
            Self::ResetFactors => ("resetFactors", "reset_factors"),
            Self::SignOut => ("signOut", ""),
        }
    }

    /// Whether it emails the user a link, or answers it instead.
    fn sends_link(self) -> bool {
        matches!(
            self,
            Self::Activate | Self::Reactivate | Self::ResetPassword
        )
    }
}

/// changeUserStatus' input.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct Change {
    user: String,
    action: Action,
    send_email: Option<bool>,
    #[serde(default)]
    sign_out: bool,
}

/// Reads the user, signs them out when asked, takes the action, and reads
/// the user again for the status it left.
///
/// # Errors
///
/// [`Failure`] when an option does not go with the action or Okta refuses;
/// after a sign-out, the error says it was done.
pub(crate) fn change(api: &mut Api<'_>, input: &Change) -> Result<ToolResponse, Failure> {
    let who = filled("user", &input.user)?;
    let (action, step) = input.action.names();
    if input.send_email.is_some() && !input.action.sends_link() {
        return Err(invalid(format!(
            "sendEmail goes with activate, reactivate and resetPassword, not with {action}"
        )));
    }
    let before = api.get(&format!("/users/{}", encode(who)))?.value;
    let path = format!("/users/{}", text(&before["id"]));
    let sign_out = input.sign_out || input.action == Action::SignOut;
    if sign_out {
        api.exchange(
            Method::Delete,
            &format!("{path}/sessions?oauthTokens=true"),
            None,
        )?
        .map_err(tool_error)?;
    }
    let mut link = Value::Null;
    if input.action != Action::SignOut {
        let email = input.send_email.unwrap_or(true);
        let query = if input.action.sends_link() {
            format!("?sendEmail={email}")
        } else {
            String::new()
        };
        let done = api
            .exchange(
                Method::Post,
                &format!("{path}/lifecycle/{step}{query}"),
                None,
            )?
            .map_err(|error| {
                tool_error(if sign_out {
                    format!("{error}. The user was already signed out of Okta, but not changed")
                } else {
                    error
                })
            })?
            .value;
        // Okta answers the link only when it did not email it.
        link = ["activationUrl", "resetPasswordUrl"]
            .iter()
            .map(|key| &done[*key])
            .find(|value| value.is_string())
            .cloned()
            .unwrap_or_default();
    }
    let mut out = pick(&before, &["id"]);
    out.insert("login".into(), before["profile"]["login"].clone());
    out.insert("name".into(), users::name(&before["profile"]));
    out.insert("action".into(), action.into());
    out.insert("signedOut".into(), sign_out.into());
    out.insert("statusBefore".into(), before["status"].clone());
    // The change is made: a refused read-back must not look like a failure.
    let (after, error) = match api.try_get(&path)? {
        Ok(page) => (page.value, Value::Null),
        Err(error) => (Value::Null, error.into()),
    };
    out.insert("status".into(), after["status"].clone());
    out.insert("changingTo".into(), after["transitioningToStatus"].clone());
    out.insert("link".into(), link);
    out.insert("readError".into(), error);
    structured(&out)
}
