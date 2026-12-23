use serde::{Deserialize, Serialize};

use crate::AgentError;

#[derive(Debug, Deserialize, Serialize)]
#[serde(tag = "type", content = "value", rename_all = "snake_case")]
pub enum Request {}

#[derive(Debug, Deserialize, Serialize)]
#[serde(tag = "type", content = "value", rename_all = "snake_case")]
pub enum Response {}

/// Requests whose answer keeps coming until one side stops.
#[derive(Debug, Deserialize, Serialize)]
#[serde(tag = "type", content = "value", rename_all = "snake_case")]
pub enum StreamRequest {
    /// One `PageResult`, newest first. It is a stream because a search can take long, and
    /// closing a stream stops it.
    Page {
        filter: LogFilter,
        before: Option<String>,
    },
    /// Lists of new `LogEntry`, oldest first.
    Follow {
        filter: LogFilter,
        after: Option<String>,
    },
}

pub type PageResult = Result<LogPage, AgentError>;

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub struct LogFilter {
    pub unit: Option<String>,
    /// This priority and everything more severe.
    pub priority: Option<Priority>,
    /// Seconds since 1970, like `until`. Following ignores both.
    pub since: Option<i64>,
    pub until: Option<i64>,
    pub text: Option<String>,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Priority {
    Emergency,
    Alert,
    Critical,
    Error,
    Warning,
    Notice,
    Info,
    Debug,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct LogPage {
    pub entries: Vec<LogEntry>,
    pub has_more: bool,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct LogEntry {
    /// The journal's own name for this entry. Continue before or after it.
    pub cursor: String,
    pub at: i64,
    pub priority: Priority,
    /// The program that wrote it.
    pub source: String,
    pub unit: Option<String>,
    pub message: String,
    pub is_shortened: bool,
}
