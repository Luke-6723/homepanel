use std::{env, net::SocketAddr, path::PathBuf};

use axum::http::Uri;
use homepanel_protocol::SOCKET_PATH;

const ORIGIN: &str = "HOMEPANEL_ORIGIN";
const LISTEN: &str = "HOMEPANEL_LISTEN";
const SOCKET: &str = "HOMEPANEL_SOCKET";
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
    pub socket: PathBuf,
}

impl Config {
    pub fn from_environment() -> Result<Self, ConfigError> {
        let origin = env::var(ORIGIN).map_err(|_| ConfigError::Origin)?;
        let listen = env::var(LISTEN).unwrap_or_else(|_| DEFAULT_LISTEN.to_owned());
        let socket = env::var(SOCKET).unwrap_or_else(|_| SOCKET_PATH.to_owned());

        Self::parse(&origin, &listen, &socket)
    }

    pub fn parse(origin: &str, listen: &str, socket: &str) -> Result<Self, ConfigError> {
        let uri: Uri = origin.parse().map_err(|_| ConfigError::Origin)?;
        let authority = uri.authority().ok_or(ConfigError::Origin)?;
        let scheme = uri.scheme_str().ok_or(ConfigError::Origin)?;
        let origin = format!("{scheme}://{}", authority.as_str().to_lowercase());
        // Browsers treat localhost as secure, so development works without TLS.
        let is_secure = scheme == "https" || (scheme == "http" && authority.host() == "localhost");
        if !is_secure || uri.path() != "/" || uri.query().is_some() {
            return Err(ConfigError::Origin);
        }

        let listen: SocketAddr = listen.parse().map_err(|_| ConfigError::Listen)?;
        if !listen.ip().is_loopback() {
            return Err(ConfigError::Listen);
        }

        Ok(Self {
            origin,
            listen,
            socket: socket.into(),
        })
    }
}
