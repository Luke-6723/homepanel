//! The typed messages the web service and the root agent exchange.

pub mod areas;
mod frame;
mod message;
mod problem;
mod secret;

pub use frame::{FrameError, read_frame, write_frame};
pub use message::{
    AgentError, AuditAction, AuditEntry, AuditPage, AuditResult, ChangeStep, Reply, Request,
    RequestEnvelope, Response, SessionInfo, SessionSummary, Settings, SettingsChange,
    StreamMessage, Theme,
};
pub use problem::{Problem, ProblemKind, Severity};
pub use secret::{Password, SecretText, SessionToken};

pub const SOCKET_PATH: &str = "/run/homepanel/agent.sock";
