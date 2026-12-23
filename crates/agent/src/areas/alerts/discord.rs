use std::{sync::Arc, time::Duration};

use homepanel_protocol::{AgentError, SecretText};
use serde::{Deserialize, Serialize};
use serde_json::json;
use ureq::{
    Agent,
    tls::{RootCerts, TlsConfig},
};

use super::{delivery::DeliveryError, text::Message};

const TIMEOUT: Duration = Duration::from_secs(30);
const MAX_ANSWER_BYTES: u64 = 64 * 1024;
const TOO_MANY_REQUESTS: u16 = 429;
const DEFAULT_WAIT_SECONDS: f64 = 60.0;
const MAX_WAIT_SECONDS: f64 = 3600.0;
/// Discord then shows no preview for an address in the text.
const SUPPRESS_EMBEDS: u32 = 1 << 2;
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

#[derive(Default, Deserialize)]
struct Answer {
    message: Option<String>,
    retry_after: Option<f64>,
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
            "{base_address}/api/webhooks/{}/{}?wait=true",
            self.id,
            self.token.expose()
        );
        let body = json!({
            "content": message.for_discord(),
            "allowed_mentions": { "parse": [] },
            "flags": SUPPRESS_EMBEDS,
        });
        let mut response = client()
            .post(&address)
            .send_json(&body)
            .map_err(|error| DeliveryError::new(format!("Discord cannot be reached: {error}")))?;
        let status = response.status();
        if status.is_success() {
            return Ok(());
        }

        let answer: Answer = response
            .body_mut()
            .with_config()
            .limit(MAX_ANSWER_BYTES)
            .read_json()
            .unwrap_or_default();

        Err(refusal(status.as_u16(), answer))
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

fn client() -> Agent {
    let tls = TlsConfig::builder()
        .root_certs(RootCerts::PlatformVerifier)
        .unversioned_rustls_crypto_provider(Arc::new(rustls::crypto::aws_lc_rs::default_provider()))
        .build();

    Agent::config_builder()
        .tls_config(tls)
        .timeout_global(Some(TIMEOUT))
        .http_status_as_error(false)
        .max_redirects(0)
        .proxy(None)
        .user_agent(concat!("homepanel/", env!("CARGO_PKG_VERSION")))
        .build()
        .into()
}

fn refusal(status: u16, answer: Answer) -> DeliveryError {
    let mut text = format!("Discord answered with status {status}");
    if let Some(message) = answer.message {
        text.push_str(": ");
        text.push_str(&message);
    }
    if status != TOO_MANY_REQUESTS {
        return DeliveryError::new(text);
    }

    let seconds = answer.retry_after.unwrap_or(DEFAULT_WAIT_SECONDS);
    DeliveryError {
        message: text,
        retry_after_seconds: Some(seconds.clamp(1.0, MAX_WAIT_SECONDS).ceil() as i64),
    }
}
