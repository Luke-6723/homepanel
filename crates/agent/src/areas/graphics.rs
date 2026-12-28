pub mod card;
pub mod controller;
pub mod fan;
pub mod history;
pub mod nvidia;
pub mod programs;

use std::{
    path::PathBuf,
    sync::{
        Arc, Condvar, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

use homepanel_protocol::{
    AgentError,
    areas::graphics::{Control, Plan, Request, Response, State, StreamRequest},
};
use tokio::{
    sync::{mpsc, watch},
    task,
};

pub use self::controller::release;
use self::{card::Finder, controller::Controller, history::Minute};
use super::{Context, Dependencies};
use crate::{
    database::{Database, DatabaseError},
    service::unix_time,
    settings,
    stream::{StreamChannel, StreamError, StreamSender},
};

const PLAN: &str = "graphics.plan";
const TICK_INTERVAL: Duration = Duration::from_secs(1);
/// A driver that hangs must not keep the agent from stopping.
const STOP_TIMEOUT: Duration = Duration::from_secs(5);

pub struct Graphics {
    database: Arc<Database>,
    find: Finder,
    proc: PathBuf,
    state_directory: PathBuf,
    shared: Arc<Shared>,
}

#[derive(Clone, Copy, Eq, PartialEq)]
enum Loop {
    Idle,
    Running,
    Stopping,
}

/// Between the loop that owns the card and everything else.
struct Shared {
    plan: Mutex<Plan>,
    latest: watch::Sender<Option<State>>,
    has_card: AtomicBool,
    phase: Mutex<Loop>,
    phase_changed: Condvar,
}

/// Until the user chooses a curve, the card keeps its fan.
fn first_plan() -> Plan {
    Plan {
        control: Control::Card,
        curve: fan::default_curve(),
        stops_when_cool: true,
    }
}

/// A stored plan that is no longer allowed counts as none.
fn load_plan(database: &Database) -> Result<Plan, DatabaseError> {
    let stored: Option<Plan> = settings::read(&database.lock(), PLAN)?;

    Ok(stored
        .filter(|plan| fan::validate(&plan.curve, &fan::limits(None)).is_ok())
        .unwrap_or_else(first_plan))
}

/// The locks only guard whole values, so a panic elsewhere leaves nothing half done.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Shared {
    fn change_phase(&self, phase: Loop) {
        *lock(&self.phase) = phase;
        self.phase_changed.notify_all();
    }

    /// Waits until the time is over or the phase is no longer `phase`.
    fn wait_while(&self, phase: Loop, timeout: Duration) {
        let waiting =
            self.phase_changed
                .wait_timeout_while(lock(&self.phase), timeout, |current| *current == phase);
        drop(waiting);
    }
}

impl Graphics {
    pub fn new(dependencies: &Dependencies) -> Self {
        let database = Arc::clone(&dependencies.database);
        if let Err(error) = database.migrate_area("graphics", history::MIGRATIONS) {
            tracing::error!("could not prepare the graphics card's table: {error}");
        }
        let plan = load_plan(&database).unwrap_or_else(|error| {
            tracing::error!("could not read the graphics card's fan curve: {error}");
            first_plan()
        });

        Self {
            database,
            find: Arc::clone(&dependencies.find_graphics_card),
            proc: dependencies.sources.proc.clone(),
            state_directory: dependencies.state_directory.clone(),
            shared: Arc::new(Shared {
                plan: Mutex::new(plan),
                latest: watch::Sender::default(),
                has_card: AtomicBool::new(false),
                phase: Mutex::new(Loop::Idle),
                phase_changed: Condvar::new(),
            }),
        }
    }

    /// Starts background work. Called once, inside the async runtime.
    pub fn start(self: &Arc<Self>) {
        let (sender, receiver) = mpsc::unbounded_channel();
        tokio::spawn(save_minutes(Arc::clone(&self.database), receiver));

        let find = Arc::clone(&self.find);
        let proc = self.proc.clone();
        let state_directory = self.state_directory.clone();
        let shared = Arc::clone(&self.shared);
        self.shared.change_phase(Loop::Running);
        // A thread of its own. A driver that hangs only holds up this area, never the
        // processor's fan.
        let started = thread::Builder::new()
            .name("graphics".to_owned())
            .spawn(move || {
                let plan = lock(&shared.plan).clone();
                let controller = Controller::new(find, proc, state_directory, plan);
                run(controller, &shared, &sender);
                shared.change_phase(Loop::Idle);
            });
        if let Err(error) = started {
            self.shared.change_phase(Loop::Idle);
            tracing::error!("could not start reading the graphics card: {error}");
        }
    }

    /// Gives the fan back before the agent ends. After an update of the driver only a
    /// program that already uses the card can still do that.
    pub fn stop(&self) {
        if *lock(&self.shared.phase) == Loop::Idle {
            return;
        }

        self.shared.change_phase(Loop::Stopping);
        self.shared.wait_while(Loop::Stopping, STOP_TIMEOUT);
    }

    pub fn has_card(&self) -> bool {
        self.shared.has_card.load(Ordering::Relaxed)
    }

    /// Runs on a thread that may block.
    pub fn handle(&self, context: &Context<'_>, request: Request) -> Result<Response, AgentError> {
        match request {
            Request::History { range } => {
                let history = history::load(&self.database.lock(), range, unix_time())?;
                Ok(Response::History(history))
            }
            Request::ChangePlan(plan) => self.change_plan(context, plan),
        }
    }

    fn change_plan(&self, context: &Context<'_>, plan: Plan) -> Result<Response, AgentError> {
        let phrase = match plan.control {
            Control::Card => "let the graphics card control its fan",
            Control::Curve => "control the graphics card's fan with a curve",
        };
        let outcome = self.save_plan(plan);
        context.record(phrase, &outcome);

        outcome.map(Response::Plan)
    }

    /// The card's own limit is checked too, when it is known.
    fn save_plan(&self, plan: Plan) -> Result<Plan, AgentError> {
        let limits = self
            .shared
            .latest
            .borrow()
            .as_ref()
            .map_or_else(|| fan::limits(None), |state| state.limits.clone());
        fan::validate(&plan.curve, &limits).map_err(AgentError::InvalidInput)?;

        settings::write(&self.database.lock(), PLAN, &plan)?;
        lock(&self.shared.plan).clone_from(&plan);

        Ok(plan)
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

fn run(mut controller: Controller, shared: &Shared, minutes: &mpsc::UnboundedSender<Minute>) {
    let mut minute = Minute::start(unix_time());
    let mut last_tick = Instant::now();

    while *lock(&shared.phase) == Loop::Running {
        let elapsed = last_tick.elapsed();
        last_tick = Instant::now();
        let plan = lock(&shared.plan).clone();
        controller.change_plan(plan);
        let now = unix_time();
        if !minute.has(now) {
            let finished = std::mem::replace(&mut minute, Minute::start(now));
            if !finished.is_empty() && minutes.send(finished).is_err() {
                tracing::debug!("the agent is stopping, so the minute is not saved");
            }
        }

        if let Some(reading) = controller.tick(elapsed) {
            minute.add(reading);
        }
        shared
            .has_card
            .store(controller.has_card(), Ordering::Relaxed);
        if shared.latest.receiver_count() > 0 {
            shared.latest.send_replace(Some(controller.state()));
        }

        let rest = TICK_INTERVAL.saturating_sub(last_tick.elapsed());
        shared.wait_while(Loop::Running, rest);
    }

    controller.release();
}

async fn save_minutes(database: Arc<Database>, mut minutes: mpsc::UnboundedReceiver<Minute>) {
    while let Some(minute) = minutes.recv().await {
        let database = Arc::clone(&database);
        let saved = task::spawn_blocking(move || history::save(&database.lock(), &minute)).await;
        match saved {
            Ok(Ok(())) => {}
            Ok(Err(error)) => tracing::error!("could not save the graphics card's minute: {error}"),
            Err(error) => tracing::error!("saving the graphics card's minute failed: {error}"),
        }
    }
}
