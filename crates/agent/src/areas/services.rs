pub mod access;
pub mod change;
pub mod list;
pub mod watch;

use std::sync::Arc;

use homepanel_protocol::{
    AgentError,
    areas::services::{Request, Response, StreamRequest, Unit},
};
use tokio::{sync::watch as channel, task};

use super::{Context, Dependencies};
use crate::{
    database::Database,
    problems::ProblemBoard,
    stream::{StreamChannel, StreamError, StreamSender},
};

pub struct Services {
    database: Arc<Database>,
    problems: Arc<ProblemBoard>,
    unit_files: list::UnitFileCache,
    /// Goes up whenever the service manager reports a change.
    changes: channel::Sender<u64>,
}

impl Services {
    pub fn new(dependencies: &Dependencies) -> Self {
        Self {
            database: Arc::clone(&dependencies.database),
            problems: Arc::clone(&dependencies.problems),
            unit_files: list::UnitFileCache::default(),
            changes: channel::Sender::new(0),
        }
    }

    /// Starts background work. Called once, inside the async runtime.
    pub fn start(self: &Arc<Self>) {
        tokio::spawn(watch::follow_service_manager(Arc::clone(self)));
    }

    /// Runs on a thread that may block.
    pub fn handle(&self, context: &Context<'_>, request: Request) -> Result<Response, AgentError> {
        match request {
            Request::Change(request) => {
                change::change(context, &self.database, &request).map(Response::Changed)
            }
        }
    }

    /// Dropped as soon as the browser leaves or the session ends.
    pub async fn stream(
        self: &Arc<Self>,
        _username: &str,
        request: StreamRequest,
        channel: StreamChannel,
    ) -> Result<(), StreamError> {
        match request {
            StreamRequest::Units => tokio::select! {
                () = channel.receiver.closed() => Ok(()),
                result = self.send_units(channel.sender) => result,
            },
        }
    }

    async fn send_units(self: &Arc<Self>, mut sender: StreamSender) -> Result<(), StreamError> {
        let mut changes = self.changes.subscribe();
        let mut sent = None;

        loop {
            changes.mark_unchanged();
            // The page shows a closed stream as an error, and tries again.
            let Some(units) = self.list().await else {
                return Ok(());
            };
            if sent.as_ref() != Some(&units) {
                sender.send_json(&units).await?;
                sent = Some(units);
            }
            if changes.changed().await.is_err() {
                return Ok(());
            }
        }
    }

    async fn list(self: &Arc<Self>) -> Option<Vec<Unit>> {
        let services = Arc::clone(self);
        let listed = task::spawn_blocking(move || list::list(&services.unit_files)).await;

        match listed {
            Ok(Ok(units)) => Some(units),
            Ok(Err(error)) => {
                tracing::error!("could not list units: {error}");
                None
            }
            Err(error) => {
                tracing::error!("listing units failed: {error}");
                None
            }
        }
    }
}
