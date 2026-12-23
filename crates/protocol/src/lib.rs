//! The typed messages the web service and the root agent exchange.

mod frame;
mod message;
mod secret;

pub use frame::{FrameError, read_frame, write_frame};
pub use message::{
    AgentError, AuditAction, AuditEntry, AuditPage, AuditResult, ChangeStep, Reply, Request,
    RequestEnvelope, Response, SessionInfo, SessionSummary, Settings, SettingsChange, Theme,
};
pub use secret::{Password, SessionToken};

pub const SOCKET_PATH: &str = "/run/homepanel/agent.sock";
