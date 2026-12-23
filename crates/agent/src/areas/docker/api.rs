//! A small client for the Docker API. HTTP 1.0 keeps it simple: an answer ends when
//! Docker closes the connection, and is never sent in chunks.

use std::{
    io::{self, Read, Write},
    os::unix::net::UnixStream,
    path::{Path, PathBuf},
    time::Duration,
};

use homepanel_protocol::AgentError;
use serde::{Deserialize, de::DeserializeOwned};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};

/// The oldest version that the Docker of Ubuntu 24.04 and current ones both have.
const API: &str = "/v1.43";
/// Shorter than the web service waits, so that the user sees this error.
const TIMEOUT: Duration = Duration::from_secs(110);
const NOT_FOUND: u16 = 404;

#[derive(Debug, thiserror::Error)]
pub enum ApiError {
    #[error("Docker cannot be reached: {0}")]
    Unreachable(#[from] io::Error),
    #[error("{message}")]
    Refused { status: u16, message: String },
    #[error("Docker sent an answer that cannot be read: {0}")]
    Unreadable(String),
}

impl ApiError {
    pub fn is_not_found(&self) -> bool {
        matches!(
            self,
            Self::Refused {
                status: NOT_FOUND,
                ..
            }
        )
    }
}

impl From<ApiError> for AgentError {
    fn from(error: ApiError) -> Self {
        if error.is_not_found() {
            return Self::NotFound("Docker no longer has this.".to_owned());
        }

        Self::ToolFailed {
            message: "Docker could not do this.".to_owned(),
            detail: error.to_string(),
        }
    }
}

#[derive(Deserialize)]
struct Refusal {
    message: String,
}

#[derive(Clone)]
pub struct Api {
    socket: PathBuf,
}

/// An answer that keeps coming.
pub type OpenAnswer = BufReader<tokio::net::UnixStream>;

impl Api {
    pub fn new(socket: &Path) -> Self {
        Self {
            socket: socket.to_owned(),
        }
    }

    pub fn is_reachable(&self) -> bool {
        UnixStream::connect(&self.socket).is_ok()
    }

    pub fn get<T: DeserializeOwned>(&self, path: &str) -> Result<T, ApiError> {
        let body = self.send("GET", path)?;

        serde_json::from_slice(&body).map_err(|error| ApiError::Unreadable(error.to_string()))
    }

    pub fn post(&self, path: &str) -> Result<(), ApiError> {
        self.send("POST", path).map(|_| ())
    }

    pub fn delete(&self, path: &str) -> Result<(), ApiError> {
        self.send("DELETE", path).map(|_| ())
    }

    fn send(&self, method: &str, path: &str) -> Result<Vec<u8>, ApiError> {
        let mut stream = UnixStream::connect(&self.socket)?;
        stream.set_read_timeout(Some(TIMEOUT))?;
        stream.write_all(request(method, path).as_bytes())?;
        let mut answer = Vec::new();
        stream.read_to_end(&mut answer)?;

        let head_length = answer
            .windows(4)
            .position(|window| window == b"\r\n\r\n")
            .ok_or_else(|| ApiError::Unreadable("it has no headers".to_owned()))?;
        let body = answer.split_off(head_length + 4);
        let status = read_status(&String::from_utf8_lossy(&answer))?;

        check(status, &body)?;
        Ok(body)
    }

    /// Leaves the answer open, for events and logs.
    pub async fn open(&self, path: &str) -> Result<OpenAnswer, ApiError> {
        let stream = tokio::net::UnixStream::connect(&self.socket).await?;
        let mut stream = BufReader::new(stream);
        stream.write_all(request("GET", path).as_bytes()).await?;

        let mut line = String::new();
        stream.read_line(&mut line).await?;
        let status = read_status(&line)?;
        while !line.trim_end().is_empty() {
            line.clear();
            stream.read_line(&mut line).await?;
        }

        if !is_success(status) {
            let mut body = Vec::new();
            stream.read_to_end(&mut body).await?;
            check(status, &body)?;
        }
        Ok(stream)
    }
}

fn request(method: &str, path: &str) -> String {
    format!("{method} {API}{path} HTTP/1.0\r\nHost: docker\r\nContent-Length: 0\r\n\r\n")
}

fn read_status(head: &str) -> Result<u16, ApiError> {
    head.split(' ')
        .nth(1)
        .and_then(|status| status.parse().ok())
        .ok_or_else(|| ApiError::Unreadable("it has no status".to_owned()))
}

/// Docker answers 304 when a container is already started or stopped.
fn is_success(status: u16) -> bool {
    (200..300).contains(&status) || status == 304
}

fn check(status: u16, body: &[u8]) -> Result<(), ApiError> {
    if is_success(status) {
        return Ok(());
    }
    let message = serde_json::from_slice::<Refusal>(body).map_or_else(
        |_| format!("Docker answered with status {status}."),
        |refusal| refusal.message,
    );

    Err(ApiError::Refused { status, message })
}
