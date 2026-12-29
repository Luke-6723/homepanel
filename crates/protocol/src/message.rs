use std::net::IpAddr;

use serde::{Deserialize, Serialize};

use crate::{
    Password, SessionToken,
    areas::{AreaRequest, AreaResponse, AreaStreamRequest},
};

/// One request per connection. Every request except `SignIn` needs a session.
/// After `OpenStream` succeeds, both sides send `StreamMessage` until one closes.
#[derive(Debug, Deserialize, Serialize)]
pub struct RequestEnvelope {
    pub session: Option<SessionToken>,
    pub client_address: IpAddr,
    /// Sent by the page itself, not by the user, so it does not keep the session alive.
    pub is_background: bool,
    pub request: Request,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(tag = "type", content = "value", rename_all = "snake_case")]
pub enum Request {
    SignIn {
        username: String,
        password: Password,
    },
    SignOut,
    CurrentSession,
    ListSessions,
    EndSession {
        id: i64,
    },
    GetSettings,
    ChangeSettings(SettingsChange),
    ListAudit {
        before: Option<i64>,
    },
    Area(AreaRequest),
    OpenStream(AreaStreamRequest),
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "type", content = "value", rename_all = "snake_case")]
pub enum StreamMessage {
    Text(String),
    Binary(Vec<u8>),
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(tag = "type", content = "value", rename_all = "snake_case")]
pub enum Response {
    SignedIn {
        token: SessionToken,
        session: SessionInfo,
    },
    Session(SessionInfo),
    Sessions(Vec<SessionSummary>),
    Settings(Settings),
    Audit(AuditPage),
    Area(AreaResponse),
    StreamOpened,
    Done,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Reply {
    Ok(Response),
    Error(AgentError),
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentError {
    SignInFailed,
    TooManyAttempts {
        retry_after_seconds: i64,
    },
    SessionRequired,
    InvalidInput(String),
    NotFound(String),
    ChangedOutside {
        path: String,
        difference: String,
    },
    ChangeFailed {
        step: ChangeStep,
        path: String,
        message: String,
        restore_error: Option<String>,
    },
    /// A program on the server refused. `detail` is its own error, shown as it is.
    ToolFailed {
        message: String,
        detail: String,
    },
    /// The change was made, but the audit log could not be written.
    NotRecorded {
        path: String,
    },
    Internal,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ChangeStep {
    Validate,
    BackUp,
    Write,
    Apply,
    HealthCheck,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct SessionInfo {
    pub username: String,
    pub server_name: String,
    /// Only then the navigation has the graphics card.
    pub has_graphics_card: bool,
    /// Only then the navigation has the lights.
    pub has_lights: bool,
    /// Only then the navigation has the GitHub Actions runners.
    pub has_runners: bool,
    pub version: String,
    pub theme: Theme,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct SessionSummary {
    pub id: i64,
    pub username: String,
    pub client_address: String,
    pub created_at: i64,
    pub last_used_at: i64,
    pub is_current: bool,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Theme {
    Dark,
    Light,
    System,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct Settings {
    pub session_idle_hours: u32,
    pub theme: Theme,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            session_idle_hours: 12,
            theme: Theme::Dark,
        }
    }
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct SettingsChange {
    pub session_idle_hours: Option<u32>,
    pub theme: Option<Theme>,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AuditAction {
    SignIn,
    SignOut,
    EndSession,
    ChangeSetting,
    ChangeFile,
    /// Any other change. The entry's target is a phrase such as "restart nginx.service".
    Perform,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AuditResult {
    Succeeded,
    Failed,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct AuditEntry {
    pub id: i64,
    pub at: i64,
    pub username: Option<String>,
    pub client_address: String,
    pub action: AuditAction,
    pub target: String,
    pub result: AuditResult,
    pub detail: String,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct AuditPage {
    pub entries: Vec<AuditEntry>,
    pub has_more: bool,
    pub failures_last_day: i64,
}
