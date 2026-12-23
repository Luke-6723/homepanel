use std::sync::Arc;

use homepanel_protocol::{
    AgentError,
    areas::metrics::{Request, Response, StreamRequest},
};

use super::{Context, Dependencies};
use crate::{
    problems::ProblemBoard,
    stream::{StreamChannel, StreamError},
};

pub struct Metrics {
    problems: Arc<ProblemBoard>,
}

impl Metrics {
    pub fn new(dependencies: &Dependencies) -> Self {
        Self {
            problems: Arc::clone(&dependencies.problems),
        }
    }

    /// Starts background work. Called once, inside the async runtime.
    pub fn start(self: &Arc<Self>) {}

    /// Runs on a thread that may block.
    pub fn handle(&self, _context: &Context<'_>, request: Request) -> Result<Response, AgentError> {
        match request {
            Request::Problems => Ok(Response::Problems(self.problems.all())),
        }
    }

    /// Dropped as soon as the browser leaves or the session ends.
    pub async fn stream(
        &self,
        _username: &str,
        request: StreamRequest,
        channel: StreamChannel,
    ) -> Result<(), StreamError> {
        match request {
            StreamRequest::Problems => self.stream_problems(channel).await,
        }
    }

    async fn stream_problems(&self, mut channel: StreamChannel) -> Result<(), StreamError> {
        let mut updates = self.problems.updates();
        channel.sender.send_json(&self.problems.all()).await?;

        while let Some(problems) = updates.next().await {
            channel.sender.send_json(&problems).await?;
        }

        Ok(())
    }
}
