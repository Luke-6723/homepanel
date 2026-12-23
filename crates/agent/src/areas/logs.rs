pub mod entry;
pub mod journal;

use std::sync::Arc;

use homepanel_protocol::{
    AgentError,
    areas::logs::{LogFilter, Request, Response, StreamRequest},
};

use super::{Context, Dependencies};
use crate::stream::{StreamChannel, StreamError, StreamSender};

pub struct Logs {}

impl Logs {
    pub fn new(_dependencies: &Dependencies) -> Self {
        Self {}
    }

    /// Starts background work. Called once, inside the async runtime.
    pub fn start(self: &Arc<Self>) {}

    /// Runs on a thread that may block.
    pub fn handle(&self, _context: &Context<'_>, request: Request) -> Result<Response, AgentError> {
        match request {}
    }

    /// Dropped as soon as the browser leaves or the session ends, which also stops
    /// `journalctl`.
    pub async fn stream(
        &self,
        _username: &str,
        request: StreamRequest,
        channel: StreamChannel,
    ) -> Result<(), StreamError> {
        let StreamChannel { sender, receiver } = channel;

        tokio::select! {
            () = receiver.closed() => Ok(()),
            result = answer(request, sender) => result,
        }
    }
}

async fn answer(request: StreamRequest, mut sender: StreamSender) -> Result<(), StreamError> {
    match request {
        StreamRequest::Page { filter, before } => {
            let page = journal::read_page(&filter, before.as_deref()).await;
            sender.send_json(&page).await
        }
        StreamRequest::Follow { filter, after } => follow(&filter, after.as_deref(), sender).await,
    }
}

async fn follow(
    filter: &LogFilter,
    after: Option<&str>,
    mut sender: StreamSender,
) -> Result<(), StreamError> {
    let mut follower = match journal::follow(filter, after) {
        Ok(follower) => follower,
        Err(error) => {
            tracing::warn!("could not follow the journal: {error:?}");
            return Ok(());
        }
    };

    while let Some(entries) = follower.next().await {
        sender.send_json(&entries).await?;
    }

    Ok(())
}
