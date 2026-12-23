pub mod history;
mod live;
pub mod readings;
pub mod recorder;
pub mod temperature;

use std::{sync::Arc, time::Duration};

use homepanel_protocol::{
    AgentError,
    areas::metrics::{HistoryRange, Request, Response, Retention, StreamRequest},
};
use tokio::{
    task,
    time::{self, MissedTickBehavior},
};

use self::{live::Live, readings::Sources, recorder::Recorder};
use super::{Context, Dependencies, require_confirmation};
use crate::{
    database::Database,
    problems::ProblemBoard,
    service::unix_time,
    stream::{StreamChannel, StreamError, StreamSender},
};

const RECORD_INTERVAL: Duration = Duration::from_secs(10);

pub struct Metrics {
    database: Arc<Database>,
    problems: Arc<ProblemBoard>,
    live: Live,
}

impl Metrics {
    pub fn new(dependencies: &Dependencies) -> Self {
        let database = Arc::clone(&dependencies.database);
        if let Err(error) = database.migrate_area("metrics", history::MIGRATIONS) {
            tracing::error!("could not prepare the metrics tables: {error}");
        }

        Self {
            database,
            problems: Arc::clone(&dependencies.problems),
            live: Live::default(),
        }
    }

    /// Starts background work. Called once, inside the async runtime.
    pub fn start(self: &Arc<Self>) {
        let recorder = Recorder::new(
            Arc::clone(&self.database),
            Arc::clone(&self.problems),
            Sources::default(),
        );
        tokio::spawn(record(recorder));

        let metrics = Arc::clone(self);
        tokio::spawn(async move { metrics.live.run(Sources::default()).await });
    }

    /// Runs on a thread that may block.
    pub fn handle(&self, context: &Context<'_>, request: Request) -> Result<Response, AgentError> {
        match request {
            Request::Problems => Ok(Response::Problems(self.problems.all())),
            Request::History { range } => self.history(range),
            Request::Retention => {
                let days = history::retention_days(&self.database.lock())?;
                Ok(Response::Retention(Retention { days }))
            }
            Request::ChangeRetention { days, confirmation } => {
                self.change_retention(context, days, confirmation.as_deref())
            }
        }
    }

    fn history(&self, range: HistoryRange) -> Result<Response, AgentError> {
        let history = history::load(&self.database.lock(), range, unix_time())?;

        Ok(Response::History(history))
    }

    fn change_retention(
        &self,
        context: &Context<'_>,
        days: u32,
        confirmation: Option<&str>,
    ) -> Result<Response, AgentError> {
        if !(1..=history::MAX_RETENTION_DAYS).contains(&days) {
            return Err(AgentError::InvalidInput(format!(
                "Choose between 1 and {} days.",
                history::MAX_RETENTION_DAYS
            )));
        }
        let now = unix_time();
        let period = in_words(days);
        if history::loses_history(&self.database.lock(), days, now)? {
            require_confirmation(confirmation.unwrap_or_default(), &period)?;
        }

        let outcome = history::change_retention(&mut self.database.lock(), days, now)
            .map_err(AgentError::from);
        context.record(&format!("keep readings for {period}"), &outcome);
        outcome?;

        Ok(Response::Retention(Retention { days }))
    }

    /// Dropped as soon as the browser leaves or the session ends.
    pub async fn stream(
        &self,
        _username: &str,
        request: StreamRequest,
        channel: StreamChannel,
    ) -> Result<(), StreamError> {
        let StreamChannel { sender, receiver } = channel;

        tokio::select! {
            result = self.send_updates(request, sender) => result,
            () = receiver.closed() => Ok(()),
        }
    }

    async fn send_updates(
        &self,
        request: StreamRequest,
        sender: StreamSender,
    ) -> Result<(), StreamError> {
        match request {
            StreamRequest::Problems => self.send_problems(sender).await,
            StreamRequest::Live => self.send_live(sender).await,
        }
    }

    async fn send_problems(&self, mut sender: StreamSender) -> Result<(), StreamError> {
        let mut updates = self.problems.updates();
        sender.send_json(&self.problems.all()).await?;

        while let Some(problems) = updates.next().await {
            sender.send_json(&problems).await?;
        }

        Ok(())
    }

    async fn send_live(&self, mut sender: StreamSender) -> Result<(), StreamError> {
        let mut latest = self.live.watch();
        latest.mark_changed();

        while latest.changed().await.is_ok() {
            let readings = latest.borrow_and_update().clone();
            if let Some(readings) = readings {
                sender.send_json(&readings).await?;
            }
        }

        Ok(())
    }
}

fn in_words(days: u32) -> String {
    if days == 1 {
        return "1 day".to_owned();
    }

    format!("{days} days")
}

async fn record(mut recorder: Recorder) {
    let mut ticks = time::interval(RECORD_INTERVAL);
    ticks.set_missed_tick_behavior(MissedTickBehavior::Delay);

    loop {
        ticks.tick().await;
        let work = task::spawn_blocking(move || {
            if let Err(error) = recorder.tick(unix_time()) {
                tracing::error!("could not record readings: {error}");
            }
            recorder
        });
        let Ok(returned) = work.await else {
            return;
        };
        recorder = returned;
    }
}
