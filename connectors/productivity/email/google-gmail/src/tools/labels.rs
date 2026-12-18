// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! `manageLabels` and `getProfile`: the mailbox's labels and who it is.

use mesher_connectors_kit::{Failure, Transport, encode, fetch, structured};
use mesher_sdk::ToolResponse;
use mesher_sdk::http::Method;
use serde::{Deserialize, Serialize};

use super::id;
use crate::{Api, PROVIDER, invalid, send_empty, user};

/// What `manageLabels` does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Action {
    List,
    Create,
    Update,
    Delete,
}

/// Where a label shows in the message list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
enum MessageListVisibility {
    Show,
    Hide,
}

/// Whether a label shows in the label list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
#[expect(clippy::enum_variant_names, reason = "the API's values")]
enum LabelListVisibility {
    LabelShow,
    LabelShowIfUnread,
    LabelHide,
}

/// A label's colours, from the palette Gmail takes.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Color {
    text_color: String,
    background_color: String,
}

/// `manageLabels`' input.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ManageLabels {
    user_id: Option<String>,
    action: Action,
    label_id: Option<String>,
    name: Option<String>,
    message_list_visibility: Option<MessageListVisibility>,
    label_list_visibility: Option<LabelListVisibility>,
    color: Option<Color>,
}

/// A label as the API gives it and the tool returns it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
#[expect(clippy::struct_field_names, reason = "the API's field names")]
struct Label {
    id: String,
    name: String,
    #[serde(rename = "type", default, skip_serializing_if = "Option::is_none")]
    kind: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    message_list_visibility: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    label_list_visibility: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    color: Option<Color>,
}

#[derive(Debug, Deserialize)]
struct LabelList {
    #[serde(default)]
    labels: Vec<Label>,
}

/// The fields a create or update sends.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct LabelFields<'a> {
    #[serde(skip_serializing_if = "Option::is_none")]
    name: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    message_list_visibility: Option<MessageListVisibility>,
    #[serde(skip_serializing_if = "Option::is_none")]
    label_list_visibility: Option<LabelListVisibility>,
    #[serde(skip_serializing_if = "Option::is_none")]
    color: Option<&'a Color>,
}

/// `manageLabels`' answer: the field the action fills.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct Answer {
    #[serde(skip_serializing_if = "Option::is_none")]
    labels: Option<Vec<Label>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    label: Option<Label>,
    #[serde(skip_serializing_if = "Option::is_none")]
    deleted: Option<String>,
}

/// Lists, creates, updates (renames, shows or hides, colours) or deletes
/// labels.
pub fn manage_labels(
    api: &Api,
    transport: &mut impl Transport,
    input: &ManageLabels,
) -> Result<ToolResponse, Failure> {
    let user = user(input.user_id.as_deref());
    let name = input.name.as_deref().map(str::trim);
    if name.is_some_and(|name| name.is_empty() || name.chars().any(char::is_control)) {
        return Err(invalid("name must be one line of text"));
    }
    let fields = LabelFields {
        name,
        message_list_visibility: input.message_list_visibility,
        label_list_visibility: input.label_list_visibility,
        color: input.color.as_ref(),
    };
    let label_id = || {
        input
            .label_id
            .as_deref()
            .map(|label| id("labelId", label))
            .transpose()?
            .ok_or_else(|| invalid("give the labelId (from list) to update or delete"))
    };
    let answer = match input.action {
        Action::List => {
            let list: LabelList = fetch(transport, PROVIDER, api.get(user, "labels", []))?;
            Answer {
                labels: Some(list.labels),
                label: None,
                deleted: None,
            }
        }
        Action::Create => {
            if name.is_none() {
                return Err(invalid("create needs a name"));
            }
            // The API asks for both visibilities on create: Gmail's own
            // defaults unless the call says.
            let fields = LabelFields {
                message_list_visibility: fields
                    .message_list_visibility
                    .or(Some(MessageListVisibility::Show)),
                label_list_visibility: fields
                    .label_list_visibility
                    .or(Some(LabelListVisibility::LabelShow)),
                ..fields
            };
            let label = fetch(
                transport,
                PROVIDER,
                api.send_json(Method::Post, user, "labels", &fields),
            )?;
            Answer {
                labels: None,
                label: Some(label),
                deleted: None,
            }
        }
        Action::Update => {
            let label_id = label_id()?;
            if fields.name.is_none()
                && fields.message_list_visibility.is_none()
                && fields.label_list_visibility.is_none()
                && fields.color.is_none()
            {
                return Err(invalid(
                    "update needs a name, messageListVisibility, labelListVisibility or color",
                ));
            }
            let label = fetch(
                transport,
                PROVIDER,
                api.send_json(
                    Method::Patch,
                    user,
                    &format!("labels/{}", encode(label_id)),
                    &fields,
                ),
            )?;
            Answer {
                labels: None,
                label: Some(label),
                deleted: None,
            }
        }
        Action::Delete => {
            let label_id = label_id()?;
            send_empty(
                transport,
                api.delete(user, &format!("labels/{}", encode(label_id))),
            )?;
            Answer {
                labels: None,
                label: None,
                deleted: Some(label_id.to_owned()),
            }
        }
    };
    structured(&answer)
}

/// `getProfile`'s input.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct GetProfile {
    user_id: Option<String>,
}

/// The mailbox's profile, as the API gives it and the tool returns it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Profile {
    pub email_address: String,
    #[serde(default)]
    messages_total: u64,
    #[serde(default)]
    threads_total: u64,
    #[serde(default)]
    history_id: String,
}

/// Who the mailbox belongs to, and how much it holds.
pub fn get_profile(
    api: &Api,
    transport: &mut impl Transport,
    input: &GetProfile,
) -> Result<ToolResponse, Failure> {
    let profile: Profile = fetch(
        transport,
        PROVIDER,
        api.get(user(input.user_id.as_deref()), "profile", []),
    )?;
    structured(&profile)
}
