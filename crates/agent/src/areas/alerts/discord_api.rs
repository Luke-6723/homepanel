use std::{sync::Arc, time::Duration};

use serde::Deserialize;
use serde_json::Value;
use ureq::{
    Agent, Body,
    http::Response,
    tls::{RootCerts, TlsConfig},
};

use super::delivery::DeliveryError;

const TIMEOUT: Duration = Duration::from_secs(20);
const MAX_ANSWER_BYTES: u64 = 64 * 1024;
const TOO_MANY_REQUESTS: u16 = 429;
const DEFAULT_WAIT_SECONDS: f64 = 60.0;
const MAX_WAIT_SECONDS: f64 = 3600.0;
/// The user blocks messages, or shares no server with the app and has not added it.
const CANNOT_MESSAGE_USER: [i64; 2] = [50007, 50278];
/// Discord prescribes this form. The address says nothing about who runs the panel.
const USER_AGENT: &str = concat!(
    "DiscordBot (https://example.com, ",
    env!("CARGO_PKG_VERSION"),
    ")"
);

/// The messages of the API and of the sign-in differ in their names.
#[derive(Default, Deserialize)]
struct Refusal {
    message: Option<String>,
    error_description: Option<String>,
    error: Option<String>,
    code: Option<i64>,
    retry_after: Option<f64>,
}

pub fn client() -> Agent {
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
        .user_agent(USER_AGENT)
        .build()
        .into()
}

/// Returns the answer, or what Discord says is wrong.
pub fn read(result: Result<Response<Body>, ureq::Error>) -> Result<Value, DeliveryError> {
    let mut response = result
        .map_err(|error| DeliveryError::new(format!("Discord cannot be reached: {error}")))?;
    let status = response.status();
    let answer: Value = response
        .body_mut()
        .with_config()
        .limit(MAX_ANSWER_BYTES)
        .read_json()
        .unwrap_or_default();
    if status.is_success() {
        return Ok(answer);
    }

    let refusal = serde_json::from_value(answer).unwrap_or_default();
    Err(to_error(status.as_u16(), refusal))
}

fn to_error(status: u16, refusal: Refusal) -> DeliveryError {
    let mut text = format!("Discord answered with status {status}");
    let reason = refusal
        .message
        .or(refusal.error_description)
        .or(refusal.error);
    if let Some(reason) = reason {
        text.push_str(": ");
        text.push_str(&reason);
    }
    if refusal
        .code
        .is_some_and(|code| CANNOT_MESSAGE_USER.contains(&code))
    {
        text.push_str(
            "\nAllow direct messages from the app, or add it to a server that you are in.",
        );
    }
    if status != TOO_MANY_REQUESTS {
        return DeliveryError::new(text);
    }

    let seconds = refusal.retry_after.unwrap_or(DEFAULT_WAIT_SECONDS);
    DeliveryError {
        message: text,
        retry_after_seconds: Some(seconds.clamp(1.0, MAX_WAIT_SECONDS).ceil() as i64),
    }
}
