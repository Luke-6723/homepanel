use std::sync::Arc;

use homepanel_protocol::{
    AgentError,
    areas::terminal::{Request, Response, StreamRequest},
};

use super::{Context, Dependencies};
use crate::{
    sessions::Session,
    stream::{StreamChannel, StreamError},
};

pub struct Terminal {}

impl Terminal {
    pub fn new(_dependencies: &Dependencies) -> Self {
        Self {}
    }

    /// Starts background work. Called once, inside the async runtime.
    pub fn start(self: &Arc<Self>) {}

    /// Runs on a thread that may block.
    pub fn handle(&self, _context: &Context<'_>, request: Request) -> Result<Response, AgentError> {
        match request {}
    }

    /// Dropped as soon as the browser leaves or the session ends.
    pub async fn stream(
        &self,
        _session: &Session,
        request: StreamRequest,
        _channel: StreamChannel,
    ) -> Result<(), StreamError> {
        match request {}
    }
}
