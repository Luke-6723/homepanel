use homepanel_protocol::{AgentError, SecretText};
use serde::{Deserialize, Serialize};

use super::{delivery::DeliveryError, discord_api, text::Message};

const HOSTS: &[&str] = &[
    "discord.com",
    "discordapp.com",
    "ptb.discord.com",
    "canary.discord.com",
];
const EXPECTED_ADDRESS: &str = "This is not a Discord webhook address. It looks like \
     https://discord.com/api/webhooks/NUMBER/TOKEN. Copy it in Discord under Server settings, \
     Integrations, Webhooks.";

/// Only the two parts that differ, so that a message can never go to another site.
#[derive(Clone, Deserialize, Serialize)]
pub struct Discord {
    id: String,
    token: SecretText,
}

impl Discord {
    pub fn from_address(address: &SecretText) -> Result<Self, AgentError> {
        parse(address.expose().trim())
            .ok_or_else(|| AgentError::InvalidInput(EXPECTED_ADDRESS.to_owned()))
    }

    pub fn secrets(&self) -> Vec<String> {
        vec![self.token.expose().to_owned()]
    }

    pub fn send(&self, base_address: &str, message: &Message) -> Result<(), DeliveryError> {
        // `wait` makes Discord answer only after the message is stored.
        let address = format!(
            "{base_address}/api/webhooks/{}/{}?wait=true&with_components=true",
            self.id,
            self.token.expose()
        );
        let request = discord_api::client().post(&address);
        discord_api::read(request.send_json(message.for_discord()))?;

        Ok(())
    }
}

fn parse(address: &str) -> Option<Discord> {
    let (host, path) = address.strip_prefix("https://")?.split_once('/')?;
    if !HOSTS.contains(&host) {
        return None;
    }

    let mut parts: Vec<_> = path.trim_end_matches('/').split('/').collect();
    if parts.len() == 5 && is_version(parts[1]) {
        parts.remove(1);
    }
    let ["api", "webhooks", id, token] = parts[..] else {
        return None;
    };
    let is_id = !id.is_empty() && id.bytes().all(|byte| byte.is_ascii_digit());
    let is_token = !token.is_empty()
        && token
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"-_".contains(&byte));

    (is_id && is_token).then(|| Discord {
        id: id.to_owned(),
        token: SecretText::new(token.to_owned()),
    })
}

fn is_version(part: &str) -> bool {
    part.strip_prefix('v')
        .is_some_and(|number| number.parse::<u8>().is_ok())
}
