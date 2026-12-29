pub mod jobs;
pub mod units;

use std::{sync::Arc, thread, time::Duration};

use homepanel_protocol::{
    AgentError,
    areas::runners::{
        Job, JobResult, Request, Response, Runner, RunnerStatus, State, StreamRequest,
    },
};
use tokio::{task, time};

use self::{jobs::RunnerLog, units::Usage};
use super::{Context, Dependencies};
use crate::{
    service::unix_time,
    stream::{StreamChannel, StreamError, StreamSender},
};

const INTERVAL: Duration = Duration::from_secs(2);
const MAX_JOBS: usize = 25;

/// The GitHub Actions runners that GitHub's own `svc.sh` has set up as services. This area
/// only reads, because a runner that is restarted ends its job.
pub struct Runners {}

impl Runners {
    pub fn new(_dependencies: &Dependencies) -> Self {
        Self {}
    }

    /// Nothing runs in the background: the runners are only read while somebody looks.
    pub fn start(self: &Arc<Self>) {}

    pub fn has_runners(&self) -> bool {
        !units::find().is_empty()
    }

    /// Runs on a thread that may block.
    pub fn handle(&self, _context: &Context<'_>, request: Request) -> Result<Response, AgentError> {
        match request {}
    }

    /// Dropped as soon as the browser leaves or the session ends.
    pub async fn stream(
        &self,
        _username: &str,
        request: StreamRequest,
        channel: StreamChannel,
    ) -> Result<(), StreamError> {
        match request {
            StreamRequest::Live => tokio::select! {
                () = channel.receiver.closed() => Ok(()),
                result = send_states(channel.sender) => result,
            },
        }
    }
}

async fn send_states(mut sender: StreamSender) -> Result<(), StreamError> {
    let mut ticks = time::interval(INTERVAL);
    ticks.set_missed_tick_behavior(time::MissedTickBehavior::Delay);
    // Processor use is the difference between two readings.
    let mut previous = Vec::new();

    loop {
        ticks.tick().await;
        let before = std::mem::take(&mut previous);
        let read = task::spawn_blocking(move || read_state(&before)).await;

        // The page shows a closed stream as an error, and tries again.
        match read {
            Ok(Ok((state, usages))) => {
                sender.send_json(&state).await?;
                previous = usages;
            }
            Ok(Err(error)) => {
                tracing::error!("could not read the runners: {error}");
                return Ok(());
            }
            Err(error) => {
                tracing::error!("reading the runners failed: {error}");
                return Ok(());
            }
        }
    }
}

fn read_state(previous: &[Usage]) -> Result<(State, Vec<Usage>), String> {
    let units = units::find();
    let usages = units::read_usages(&units)?;
    let logs = jobs::read(&units)?;

    let state = to_state(previous, &usages, logs, unix_time());

    Ok((state, usages))
}

/// `usages` and `logs` are in the same order.
pub fn to_state(previous: &[Usage], usages: &[Usage], logs: Vec<RunnerLog>, now: i64) -> State {
    let mut runners = Vec::new();
    let mut jobs = Vec::new();

    for (usage, mut log) in usages.iter().zip(logs) {
        if !usage.is_active {
            log.interrupt(None);
        }
        let before = previous.iter().find(|before| before.unit == usage.unit);
        runners.push(to_runner(usage, before, &log));
        jobs.extend(log.jobs);
    }
    jobs.sort_by_key(|job: &Job| std::cmp::Reverse(job.started_at));
    jobs.truncate(MAX_JOBS);

    State {
        now,
        processor_threads: thread::available_parallelism().map_or(1, usize::from),
        runners,
        jobs,
    }
}

fn to_runner(usage: &Usage, before: Option<&Usage>, log: &RunnerLog) -> Runner {
    let job = log.jobs.last().cloned();

    Runner {
        unit: usage.unit.clone(),
        name: units::runner_name(&usage.unit).to_owned(),
        status: status_of(usage, log, job.as_ref()),
        job,
        memory_bytes: usage.memory_bytes,
        memory_peak_bytes: usage.memory_peak_bytes,
        memory_limit_bytes: usage.memory_limit_bytes,
        busy_threads: before.and_then(|before| usage.busy_threads_since(before)),
        memory_kills: usage.memory_kills,
    }
}

fn status_of(usage: &Usage, log: &RunnerLog, job: Option<&Job>) -> RunnerStatus {
    if !usage.is_active {
        return RunnerStatus::Stopped;
    }
    if !log.is_connected {
        return RunnerStatus::Offline;
    }
    if job.is_some_and(|job| job.result == JobResult::Running) {
        return RunnerStatus::Busy;
    }

    RunnerStatus::Idle
}
