use serde::{Deserialize, Serialize};

#[derive(Debug, Deserialize, Serialize)]
#[serde(tag = "type", content = "value", rename_all = "snake_case")]
pub enum Request {
    /// Starts a login shell of the signed-in user. Only this session can use it.
    Open(TerminalSize),
    Close {
        id: String,
    },
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(tag = "type", content = "value", rename_all = "snake_case")]
pub enum Response {
    Opened { id: String },
    Closed,
}

/// Requests whose answer keeps coming until one side stops.
#[derive(Debug, Deserialize, Serialize)]
#[serde(tag = "type", content = "value", rename_all = "snake_case")]
pub enum StreamRequest {
    /// Connects to an open terminal. The agent sends `TerminalEvent` as text and output
    /// as bytes. The browser sends `TerminalControl` as text and input as bytes.
    Attach { id: String, size: TerminalSize },
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct TerminalSize {
    pub columns: u16,
    pub rows: u16,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum TerminalEvent {
    /// Always first. The next `replay_bytes` bytes are output from before.
    Attached { replay_bytes: usize },
    /// The shell has ended, for example with `exit`.
    Ended,
    /// The same terminal was opened on another page.
    Taken,
    /// There is no such terminal, or it belongs to another session.
    Gone,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum TerminalControl {
    Resize(TerminalSize),
    /// The page has shown this much output. The agent does not send far ahead of it.
    Received {
        bytes: usize,
    },
    /// The user typed something, which keeps the session alive. Input alone does not
    /// say so, because terminals also answer programs by themselves.
    Used,
}
