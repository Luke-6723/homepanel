use std::{env, net::SocketAddr};

use axum::http::Uri;

const ORIGIN: &str = "HOMEPANEL_ORIGIN";
const LISTEN: &str = "HOMEPANEL_LISTEN";
const DEFAULT_LISTEN: &str = "127.0.0.1:9180";

#[derive(Debug, Eq, PartialEq, thiserror::Error)]
pub enum ConfigError {
    #[error("{ORIGIN} must be the panel's address, for example https://panel.example.com")]
    Origin,
    #[error("{LISTEN} must be a loopback address and port, for example {DEFAULT_LISTEN}")]
    Listen,
}

#[derive(Debug)]
pub struct Config {
    pub origin: String,
    pub listen: SocketAddr,
}

impl Config {
    pub fn from_environment() -> Result<Self, ConfigError> {
        let origin = env::var(ORIGIN).map_err(|_| ConfigError::Origin)?;
        let listen = env::var(LISTEN).unwrap_or_else(|_| DEFAULT_LISTEN.to_owned());

        Self::parse(&origin, &listen)
    }

    pub fn parse(origin: &str, listen: &str) -> Result<Self, ConfigError> {
        let uri: Uri = origin.parse().map_err(|_| ConfigError::Origin)?;
        let authority = uri.authority().ok_or(ConfigError::Origin)?;
        let origin = format!("https://{}", authority.as_str().to_lowercase());
        if uri.scheme_str() != Some("https") || uri.path() != "/" || uri.query().is_some() {
            return Err(ConfigError::Origin);
        }

        let listen: SocketAddr = listen.parse().map_err(|_| ConfigError::Listen)?;
        if !listen.ip().is_loopback() {
            return Err(ConfigError::Listen);
        }

        Ok(Self { origin, listen })
    }
}
