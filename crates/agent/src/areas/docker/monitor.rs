//! Follows Docker's events, to keep open pages and the list of problems up to date.

use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
    time::{Duration, Instant},
};

use homepanel_protocol::{
    Problem, ProblemKind, Severity,
    areas::docker::{ContainerStatus, Engine},
};
use serde::Deserialize;
use tokio::{io::AsyncBufReadExt, task, time};

use super::{
    Docker,
    api::{ApiError, OpenAnswer},
    engine::{self, KnownContainer},
};

/// Without `exec_*`, which every health check causes.
const EVENTS: &str = "/events?filters=%7B%22event%22%3A%5B%22create%22%2C%22start%22%2C%22die%22%2C\
    %22stop%22%2C%22kill%22%2C%22destroy%22%2C%22rename%22%2C%22pause%22%2C%22unpause%22%2C\
    %22update%22%2C%22health_status%22%2C%22pull%22%2C%22tag%22%2C%22untag%22%2C%22delete%22%2C\
    %22remove%22%2C%22connect%22%2C%22disconnect%22%5D%7D";
const RECONNECT_DELAY: Duration = Duration::from_secs(15);
/// Events come in groups, and a container that restarts cleanly is soon back.
const SETTLE_TIME: Duration = Duration::from_secs(1);
/// How long a container must run after a problem before the problem has ended.
const RECOVERY_TIME: Duration = Duration::from_secs(60);
const RESTARTS_BEFORE_PROBLEM: u32 = 3;
/// Crashes further apart than the recovery time would end and begin the problem each time.
const CRASH_WINDOW: Duration = Duration::from_secs(120);

#[derive(Deserialize)]
struct Event {
    #[serde(rename = "Type")]
    kind: String,
    #[serde(rename = "Action")]
    action: String,
    #[serde(rename = "Actor")]
    actor: EventActor,
}

#[derive(Deserialize)]
struct EventActor {
    #[serde(rename = "ID")]
    id: String,
}

/// What was seen of one container's restarts.
struct Restarts {
    count: u32,
    recent: Vec<Instant>,
}

/// Remembers what Docker itself does not tell about its containers.
#[derive(Default)]
pub struct Watch {
    first_check: Option<Instant>,
    stopped_by_user: HashSet<String>,
    restarts: HashMap<String, Restarts>,
    /// By name, because an update gives a container a new id.
    last_failing: HashMap<String, (Instant, String)>,
    is_unsure: bool,
}

impl Watch {
    /// Docker only sends `stop` when somebody asked for it, never for a crash.
    fn notice(&mut self, event: Event) {
        if event.kind != "container" {
            return;
        }
        match event.action.as_str() {
            "stop" => {
                self.stopped_by_user.insert(event.actor.id);
            }
            "start" | "destroy" => {
                self.stopped_by_user.remove(&event.actor.id);
            }
            _ => {}
        }
    }

    /// Whether to check again soon, even if Docker has nothing to tell.
    fn is_waiting(&self) -> bool {
        self.is_unsure || !self.last_failing.is_empty()
    }

    /// `None` shortly after the agent started, while a container that runs now may be
    /// one that keeps stopping.
    fn problems(&mut self, containers: &[KnownContainer], now: Instant) -> Option<Vec<Problem>> {
        let first_check = *self.first_check.get_or_insert(now);
        let is_new = now.duration_since(first_check) < RECOVERY_TIME;
        let mut problems = Vec::new();
        self.is_unsure = false;

        for container in containers {
            let shown = &container.shown;
            let keeps_stopping = self.keeps_stopping(container, now, first_check);
            let failure = failure(container, keeps_stopping)
                .filter(|_| !self.stopped_by_user.contains(&shown.id));
            if let Some(detail) = failure {
                self.last_failing
                    .insert(shown.name.clone(), (now, detail.clone()));
                problems.push(problem(container, detail));
                continue;
            }

            let is_running = shown.status == ContainerStatus::Running;
            let may_recover = is_running || shown.status == ContainerStatus::Created;
            let recent = self
                .last_failing
                .get(&shown.name)
                .filter(|(at, _)| may_recover && now.duration_since(*at) < RECOVERY_TIME);
            if let Some((_, detail)) = recent {
                problems.push(problem(container, detail.clone()));
                continue;
            }
            self.last_failing.remove(&shown.name);
            self.is_unsure |=
                is_new && is_running && container.restart_count >= RESTARTS_BEFORE_PROBLEM;
        }
        self.last_failing
            .retain(|name, _| containers.iter().any(|known| &known.shown.name == name));
        self.restarts
            .retain(|id, _| containers.iter().any(|known| &known.shown.id == id));

        (!self.is_unsure).then_some(problems)
    }

    /// A container that runs for a while before each crash is hardly ever seen while it
    /// is down, so this goes by how often Docker started it again.
    fn keeps_stopping(
        &mut self,
        container: &KnownContainer,
        now: Instant,
        first_check: Instant,
    ) -> bool {
        let count = container.restart_count;
        let restarts = self
            .restarts
            .entry(container.shown.id.clone())
            .or_insert_with(|| {
                let mut recent = Vec::new();
                // It may have been stopping before the agent started: one more is enough.
                if now == first_check && count >= RESTARTS_BEFORE_PROBLEM {
                    recent = vec![now; RESTARTS_BEFORE_PROBLEM as usize - 1];
                }
                Restarts { count, recent }
            });

        let new = count
            .saturating_sub(restarts.count)
            .min(RESTARTS_BEFORE_PROBLEM);
        restarts.count = count;
        restarts.recent.extend((0..new).map(|_| now));
        restarts
            .recent
            .retain(|at| now.duration_since(*at) <= CRASH_WINDOW);

        new > 0 && restarts.recent.len() >= RESTARTS_BEFORE_PROBLEM as usize
    }
}

fn problem(container: &KnownContainer, detail: String) -> Problem {
    let name = &container.shown.name;

    Problem {
        kind: ProblemKind::StoppedContainer,
        subject: name.clone(),
        severity: Severity::Failed,
        title: format!("Container {name} is not running"),
        detail,
    }
}

/// Why a container that should be running is not. Docker itself starts one with a
/// restart policy again after a crash, so one that stays down without an error was
/// stopped on purpose.
fn failure(container: &KnownContainer, keeps_stopping: bool) -> Option<String> {
    let policy = &container.restart_policy;
    let shown = &container.shown;
    let should_run = matches!(
        policy.name.as_str(),
        "always" | "unless-stopped" | "on-failure"
    );
    if !should_run {
        return None;
    }

    let has_given_up = policy.name == "on-failure"
        && policy.maximum_retry_count > 0
        && container.restart_count >= policy.maximum_retry_count;
    match shown.status {
        ContainerStatus::Running if keeps_stopping => {
            Some("It keeps stopping, and Docker keeps starting it again.".to_owned())
        }
        ContainerStatus::Restarting if container.restart_count >= RESTARTS_BEFORE_PROBLEM => {
            Some(format!(
                "It keeps stopping with exit code {}, and Docker keeps starting it again.",
                shown.exit_code
            ))
        }
        ContainerStatus::Created | ContainerStatus::Exited | ContainerStatus::Dead
            if !shown.error.is_empty() =>
        {
            Some("Docker could not start it. The Docker page has the reason.".to_owned())
        }
        ContainerStatus::Exited if has_given_up && shown.exit_code != 0 => Some(format!(
            "It stopped with exit code {} and Docker gave up after {} attempts.",
            shown.exit_code, policy.maximum_retry_count
        )),
        _ => None,
    }
}

/// Never ends. Without Docker, it looks for it again from time to time.
pub async fn run(docker: Arc<Docker>) {
    let mut watch = Watch::default();
    let mut last_engine = None;

    loop {
        if let Ok(events) = docker.api.open(EVENTS).await
            && let Err(error) = follow(&docker, &mut watch, events).await
        {
            tracing::debug!("lost Docker's events: {error}");
        }

        // While Docker is only stopped, nobody knows how its containers are.
        let engine = docker.engine();
        if engine == Engine::Missing {
            docker.problems.publish("docker", Vec::new());
        }
        if last_engine.replace(engine) != Some(engine) {
            docker.changed();
        }
        time::sleep(RECONNECT_DELAY).await;
    }
}

async fn follow(
    docker: &Arc<Docker>,
    watch: &mut Watch,
    events: OpenAnswer,
) -> Result<(), ApiError> {
    let mut lines = events.lines();

    loop {
        docker.changed();
        check(docker, watch).await?;

        let first = tokio::select! {
            line = lines.next_line() => line?,
            () = time::sleep(RECOVERY_TIME), if watch.is_waiting() => continue,
        };
        let Some(first) = first else {
            return Ok(());
        };
        notice(watch, &first);
        docker.changed();

        let settled = time::sleep(SETTLE_TIME);
        tokio::pin!(settled);
        loop {
            tokio::select! {
                () = &mut settled => break,
                line = lines.next_line() => match line? {
                    Some(line) => notice(watch, &line),
                    None => return Ok(()),
                },
            }
        }
    }
}

fn notice(watch: &mut Watch, line: &str) {
    match serde_json::from_str(line) {
        Ok(event) => watch.notice(event),
        Err(error) => tracing::warn!("could not read an event of Docker: {error}"),
    }
}

async fn check(docker: &Arc<Docker>, watch: &mut Watch) -> Result<(), ApiError> {
    let api = docker.api.clone();
    let containers = task::spawn_blocking(move || engine::containers(&api))
        .await
        .map_err(|error| ApiError::Unreadable(error.to_string()))??;

    if let Some(problems) = watch.problems(&containers, Instant::now()) {
        docker.problems.publish("docker", problems);
    }
    Ok(())
}
