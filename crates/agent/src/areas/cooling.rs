pub mod controller;
pub mod curve;
pub mod hardware;
pub mod history;
mod watchdog;

use std::{
    path::{Path, PathBuf},
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    thread,
    time::{Duration, Instant},
};

use homepanel_protocol::{
    AgentError,
    areas::cooling::{
        Control, History, HistoryRange, Plan, Request, Response, State, StreamRequest,
    },
};
use tokio::{
    sync::{mpsc, watch},
    task,
};

use self::{
    controller::Controller,
    hardware::FanError,
    history::{Minute, Recent},
    watchdog::Watchdog,
};
use super::{
    Context, Dependencies,
    metrics::{self, readings::Sources},
};
use crate::{
    database::{Database, DatabaseError},
    service::unix_time,
    settings,
    stream::{StreamChannel, StreamError, StreamSender},
};

const PLAN: &str = "cooling.plan";
const TICK_INTERVAL: Duration = Duration::from_secs(1);

pub struct Cooling {
    database: Arc<Database>,
    sources: Sources,
    state_directory: PathBuf,
    shared: Arc<Shared>,
}

/// Between the control loop and everything else.
struct Shared {
    plan: Mutex<Plan>,
    recent: Mutex<Recent>,
    latest: watch::Sender<Option<State>>,
}

/// Until the user chooses a curve, the firmware keeps the fan.
fn first_plan() -> Plan {
    Plan {
        control: Control::Firmware,
        curve: curve::default_curve(),
        fan_id: None,
    }
}

/// A stored plan that is no longer allowed counts as none.
fn load_plan(database: &Database) -> Result<Plan, DatabaseError> {
    let stored: Option<Plan> = settings::read(&database.lock(), PLAN)?;

    Ok(stored
        .filter(|plan| curve::validate(&plan.curve).is_ok())
        .unwrap_or_else(first_plan))
}

/// The locks only guard whole values, so a panic elsewhere leaves nothing half done.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Gives the fan back after the agent ended, however that happened.
pub fn release(sys: &Path, state_directory: &Path) -> Result<bool, FanError> {
    hardware::release(sys, state_directory)
}

impl Cooling {
    pub fn new(dependencies: &Dependencies) -> Self {
        let database = Arc::clone(&dependencies.database);
        if let Err(error) = database.migrate_area("cooling", history::MIGRATIONS) {
            tracing::error!("could not prepare the cooling tables: {error}");
        }
        let plan = load_plan(&database).unwrap_or_else(|error| {
            tracing::error!("could not read the fan curve: {error}");
            first_plan()
        });

        Self {
            database,
            sources: dependencies.sources.clone(),
            state_directory: dependencies.state_directory.clone(),
            shared: Arc::new(Shared {
                plan: Mutex::new(plan),
                recent: Mutex::default(),
                latest: watch::Sender::default(),
            }),
        }
    }

    /// Starts background work. Called once, inside the async runtime.
    pub fn start(self: &Arc<Self>) {
        let (sender, receiver) = mpsc::unbounded_channel();
        tokio::spawn(save_minutes(Arc::clone(&self.database), receiver));

        let sources = self.sources.clone();
        let state_directory = self.state_directory.clone();
        let shared = Arc::clone(&self.shared);
        // A thread of its own, so that no other work can delay the fan.
        let started = thread::Builder::new()
            .name("fan".to_owned())
            .spawn(move || {
                let plan = lock(&shared.plan).clone();
                let controller = Controller::new(sources, state_directory, plan);
                run(controller, &shared, &sender);
            });
        if let Err(error) = started {
            tracing::error!("could not start the fan control: {error}");
        }
    }

    /// Runs on a thread that may block.
    pub fn handle(&self, context: &Context<'_>, request: Request) -> Result<Response, AgentError> {
        match request {
            Request::History { range } => Ok(Response::History(self.history(range)?)),
            Request::ChangePlan(plan) => self.change_plan(context, plan),
        }
    }

    fn history(&self, range: HistoryRange) -> Result<History, DatabaseError> {
        let now = unix_time();
        if let Some(range) = history::stored_range(range) {
            return history::load(&self.database.lock(), range, now);
        }

        // The fan loop needs the recent history too, so never hold it during a query.
        let retention_days = metrics::history::retention_days(&self.database.lock())?;

        Ok(lock(&self.shared.recent).history(now, retention_days))
    }

    fn change_plan(&self, context: &Context<'_>, plan: Plan) -> Result<Response, AgentError> {
        let phrase = match plan.control {
            Control::Firmware => "let the firmware control the fan",
            Control::Curve => "control the fan with a curve",
        };
        let outcome = self.save_plan(plan);
        context.record(phrase, &outcome);

        outcome.map(Response::Plan)
    }

    fn save_plan(&self, mut plan: Plan) -> Result<Plan, AgentError> {
        curve::validate(&plan.curve).map_err(AgentError::InvalidInput)?;
        if plan.control == Control::Curve {
            plan.fan_id = Some(self.choose_fan(plan.fan_id)?);
        }

        settings::write(&self.database.lock(), PLAN, &plan)?;
        lock(&self.shared.plan).clone_from(&plan);

        Ok(plan)
    }

    fn choose_fan(&self, wanted: Option<String>) -> Result<String, AgentError> {
        let channels = hardware::find(&self.sources.sys);
        let refuse = |message: &str| Err(AgentError::InvalidInput(message.to_owned()));
        if channels.is_empty() {
            return refuse("No supported fan controller was found.");
        }

        match wanted {
            Some(id) if channels.iter().any(|channel| channel.id == id) => Ok(id),
            Some(_) => refuse("This fan no longer exists. Reload the page."),
            None => controller::only_turning(&channels)
                .map(|channel| channel.id.clone())
                .map_or_else(|| refuse("Choose the fan that cools the processor."), Ok),
        }
    }

    /// Dropped as soon as the browser leaves or the session ends.
    pub async fn stream(
        &self,
        _username: &str,
        request: StreamRequest,
        channel: StreamChannel,
    ) -> Result<(), StreamError> {
        let StreamChannel { sender, receiver } = channel;

        match request {
            StreamRequest::Live => tokio::select! {
                result = self.send_live(sender) => result,
                () = receiver.closed() => Ok(()),
            },
        }
    }

    async fn send_live(&self, mut sender: StreamSender) -> Result<(), StreamError> {
        let mut latest = self.shared.latest.subscribe();

        while latest.changed().await.is_ok() {
            let state = latest.borrow_and_update().clone();
            if let Some(state) = state {
                sender.send_json(&state).await?;
            }
        }

        Ok(())
    }
}

/// Only reads and writes the kernel's files, so that no slow disk can hold up the fan.
fn run(mut controller: Controller, shared: &Shared, minutes: &mpsc::UnboundedSender<Minute>) {
    let watchdog = Watchdog::from_environment();
    let mut minute = Minute::start(unix_time());
    let mut last_tick = Instant::now();

    loop {
        let elapsed = last_tick.elapsed();
        last_tick = Instant::now();
        let plan = lock(&shared.plan).clone();
        controller.change_plan(plan);
        let sample = controller.tick(elapsed);
        let now = unix_time();

        if !minute.has(now) {
            let finished = std::mem::replace(&mut minute, Minute::start(now));
            if minutes.send(finished).is_err() {
                tracing::debug!("the agent is stopping, so the minute is not saved");
            }
        }
        minute.add(&sample);
        lock(&shared.recent).add(now, &sample);
        if shared.latest.receiver_count() > 0 {
            shared.latest.send_replace(Some(controller.state()));
        }

        watchdog.report();
        thread::sleep(TICK_INTERVAL.saturating_sub(last_tick.elapsed()));
    }
}

async fn save_minutes(database: Arc<Database>, mut minutes: mpsc::UnboundedReceiver<Minute>) {
    while let Some(minute) = minutes.recv().await {
        let database = Arc::clone(&database);
        let saved = task::spawn_blocking(move || history::save(&database.lock(), &minute)).await;
        match saved {
            Ok(Ok(())) => {}
            Ok(Err(error)) => tracing::error!("could not save the fan speed: {error}"),
            Err(error) => tracing::error!("saving the fan speed failed: {error}"),
        }
    }
}
