//! Follows the log of one container.

use homepanel_protocol::areas::docker::LogMessage;
use serde::Deserialize;
use tokio::io::AsyncReadExt;

use super::api::{Api, ApiError, OpenAnswer};
use crate::stream::{StreamError, StreamSender};

const FIRST_LINES: u32 = 500;
/// Sent together at most, so that a busy log does not need a message per line.
const MAX_LINES: usize = 200;
const MAX_LINE_BYTES: usize = 16 * 1024;
const READ_BYTES: usize = 16 * 1024;
const FRAME_HEADER_BYTES: usize = 8;

#[derive(Deserialize)]
struct Inspected {
    #[serde(rename = "Config")]
    config: Config,
}

#[derive(Deserialize)]
struct Config {
    #[serde(rename = "Tty")]
    is_terminal: bool,
}

/// Docker sends plain bytes for a container with a terminal, and frames otherwise.
struct LogReader {
    answer: OpenAnswer,
    is_terminal: bool,
}

/// Ends when the container stops.
pub async fn follow(
    api: &Api,
    container: &str,
    sender: &mut StreamSender,
) -> Result<(), StreamError> {
    let mut reader = match open(api, container).await {
        Ok(reader) => reader,
        Err(error) => {
            return sender
                .send_json(&LogMessage::Failed(error.to_string()))
                .await;
        }
    };
    let mut lines = LineSplitter::default();

    while let Some(bytes) = reader.next().await {
        lines.push(&bytes);
        let has_more = !reader.answer.buffer().is_empty();
        if lines.complete.len() < MAX_LINES && has_more {
            continue;
        }
        if !lines.complete.is_empty() {
            let complete = std::mem::take(&mut lines.complete);
            sender.send_json(&LogMessage::Lines(complete)).await?;
        }
    }
    lines.finish();
    if !lines.complete.is_empty() {
        sender.send_json(&LogMessage::Lines(lines.complete)).await?;
    }

    Ok(())
}

async fn open(api: &Api, container: &str) -> Result<LogReader, ApiError> {
    let mut description = String::new();
    api.open(&format!("/containers/{container}/json"))
        .await?
        .read_to_string(&mut description)
        .await?;
    let inspected: Inspected = serde_json::from_str(&description)
        .map_err(|error| ApiError::Unreadable(error.to_string()))?;
    let answer = api
        .open(&format!(
            "/containers/{container}/logs?follow=1&stdout=1&stderr=1&tail={FIRST_LINES}"
        ))
        .await?;

    Ok(LogReader {
        answer,
        is_terminal: inspected.config.is_terminal,
    })
}

impl LogReader {
    async fn next(&mut self) -> Option<Vec<u8>> {
        if self.is_terminal {
            let mut bytes = vec![0; READ_BYTES];
            let length = self.answer.read(&mut bytes).await.ok()?;
            bytes.truncate(length);
            return (length > 0).then_some(bytes);
        }

        let mut header = [0; FRAME_HEADER_BYTES];
        self.answer.read_exact(&mut header).await.ok()?;
        let length = u32::from_be_bytes([header[4], header[5], header[6], header[7]]);
        let mut bytes = Vec::new();
        (&mut self.answer)
            .take(u64::from(length))
            .read_to_end(&mut bytes)
            .await
            .ok()?;

        Some(bytes)
    }
}

/// Cuts a log into lines without colours and other control codes.
#[derive(Default)]
pub struct LineSplitter {
    pub complete: Vec<String>,
    partial: Vec<u8>,
}

impl LineSplitter {
    pub fn push(&mut self, bytes: &[u8]) {
        for byte in bytes {
            if *byte == b'\n' || self.partial.len() >= MAX_LINE_BYTES {
                self.finish_line();
            }
            if *byte != b'\n' {
                self.partial.push(*byte);
            }
        }
    }

    pub fn finish(&mut self) {
        if !self.partial.is_empty() {
            self.finish_line();
        }
    }

    fn finish_line(&mut self) {
        let line = std::mem::take(&mut self.partial);

        self.complete
            .push(without_control_codes(&String::from_utf8_lossy(&line)));
    }
}

fn without_control_codes(line: &str) -> String {
    let mut clean = String::new();
    let mut characters = line.chars().peekable();

    while let Some(character) = characters.next() {
        if character == '\u{1b}' {
            if characters.next_if_eq(&'[').is_some() {
                // A code ends with the first letter or similar mark.
                characters.find(|next| ('@'..='~').contains(next));
            }
            continue;
        }
        if character == '\t' || !character.is_control() {
            clean.push(character);
        }
    }

    clean
}
