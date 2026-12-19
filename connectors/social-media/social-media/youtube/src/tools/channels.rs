// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! `listChannels`: the user's channel, or any channel by id, handle or
//! link, with its statistics and uploads playlist.

use mesher_connectors_kit::{Failure, Transport, structured};
use mesher_sdk::ToolResponse;
use serde::Deserialize;
use serde_json::{Value, json};

use super::{channel, channel_out, channels};
use crate::wire::Client;

/// `listChannels`' input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ListChannels {
    channel: Option<String>,
}

/// The channel the call names, else the user's own (1 unit).
pub fn list<T: Transport>(
    client: &mut Client<'_, T>,
    input: &ListChannels,
) -> Result<ToolResponse, Failure> {
    let wanted = input.channel.as_deref().map(channel).transpose()?;
    let found: Vec<Value> = channels(client, wanted.as_ref())?
        .iter()
        .map(channel_out)
        .collect();
    structured(&json!({ "channels": found, "quotaUnits": client.units }))
}
