use std::sync::Arc;

use homepanel_protocol::{
    AgentError,
    areas::remote_access::{Request, Response, StreamRequest},
};

use super::{Context, Dependencies};
use crate::stream::{StreamChannel, StreamError};

pub struct RemoteAccess {}

impl RemoteAccess {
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
        _username: &str,
        request: StreamRequest,
        _channel: StreamChannel,
    ) -> Result<(), StreamError> {
        match request {}
    }
}
