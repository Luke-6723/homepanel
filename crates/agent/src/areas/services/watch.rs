use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
    time::Duration,
};

use futures_util::StreamExt;
use homepanel_protocol::{Problem, ProblemKind, Severity};
use tokio::{task, time};
use zbus::{Connection, MatchRule, MessageStream, OwnedObjectPath, message};

use super::Services;
use crate::{database::DatabaseError, settings};

const AREA: &str = "services";
/// The names of the failed units, so that a restart of the agent ends no problem early.
const FAILED_UNITS: &str = "services.failed_units";
const SUCCESS: &str = "success";
const RECONNECT_DELAY: Duration = Duration::from_secs(10);
/// One start or stop gives many signals, so they are handled together.
const SETTLE_TIME: Duration = Duration::from_secs(1);

/// Name, description, load state, active state, sub state, followed unit, path, job id,
/// job type and job path.
type UnitRow = (
    String,
    String,
    String,
    String,
    String,
    String,
    OwnedObjectPath,
    u32,
    String,
    OwnedObjectPath,
);

#[zbus::proxy(
    interface = "org.freedesktop.systemd1.Manager",
    default_service = "org.freedesktop.systemd1",
    default_path = "/org/freedesktop/systemd1"
)]
trait Manager {
    fn subscribe(&self) -> zbus::Result<()>;
    fn list_units_filtered(&self, states: &[&str]) -> zbus::Result<Vec<UnitRow>>;
    fn list_units_by_names(&self, names: &[&str]) -> zbus::Result<Vec<UnitRow>>;
}

enum Signal {
    Units,
    UnitFiles,
    Unrelated,
}

/// Publishes failed units, and tells open pages about changes, without polling.
pub async fn follow_service_manager(services: Arc<Services>) {
    let mut failed_units = load_failed_units(&services).await;

    loop {
        if let Err(error) = follow(&services, &mut failed_units).await {
            tracing::warn!("lost the connection to the service manager: {error}");
        }
        time::sleep(RECONNECT_DELAY).await;
    }
}

async fn follow(services: &Arc<Services>, failed_units: &mut BTreeSet<String>) -> zbus::Result<()> {
    // Signals need a connection of their own. While they wait to be read, nothing behind
    // them arrives, so an answer on the same connection might never come.
    let signal_connection = Connection::system().await?;
    ManagerProxy::new(&signal_connection)
        .await?
        .subscribe()
        .await?;
    let rule = MatchRule::builder()
        .msg_type(message::Type::Signal)
        .sender("org.freedesktop.systemd1")
        .build()?;
    let mut signals = MessageStream::for_match_rule(rule, &signal_connection, None).await?;

    let connection = Connection::system().await?;
    let manager = ManagerProxy::new(&connection).await?;
    services.unit_files.clear();

    loop {
        let problems = find_problems(&connection, &manager, failed_units).await?;
        remember(services, failed_units, problems.keys().cloned().collect()).await;
        services
            .problems
            .publish(AREA, problems.into_values().collect());
        services.changes.send_modify(|count| *count += 1);
        if !wait_for_change(services, &mut signals).await? {
            return Ok(());
        }
    }
}

/// Returns after a change and a short quiet time, or `false` when the bus has gone.
async fn wait_for_change(services: &Services, signals: &mut MessageStream) -> zbus::Result<bool> {
    let mut deadline = None;

    loop {
        let next = match deadline {
            None => signals.next().await,
            Some(deadline) => match time::timeout_at(deadline, signals.next()).await {
                Ok(next) => next,
                Err(_) => return Ok(true),
            },
        };
        let Some(message) = next else {
            return Ok(false);
        };

        match classify(&message?) {
            Signal::Unrelated => continue,
            Signal::UnitFiles => services.unit_files.clear(),
            Signal::Units => {}
        }
        if deadline.is_none() {
            deadline = Some(time::Instant::now() + SETTLE_TIME);
        }
    }
}

fn classify(message: &zbus::Message) -> Signal {
    let header = message.header();
    let Some(member) = header.member() else {
        return Signal::Unrelated;
    };

    match member.as_str() {
        "PropertiesChanged" | "UnitRemoved" => Signal::Units,
        "UnitFilesChanged" | "Reloading" => Signal::UnitFiles,
        _ => Signal::Unrelated,
    }
}

/// The problems by unit: every failed one, and every one of `failed_before` that has not
/// recovered yet.
async fn find_problems(
    connection: &Connection,
    manager: &ManagerProxy<'_>,
    failed_before: &BTreeSet<String>,
) -> zbus::Result<BTreeMap<String, Problem>> {
    let mut problems = BTreeMap::new();
    for (name, description, ..) in manager.list_units_filtered(&["failed"]).await? {
        problems.insert(name.clone(), to_problem(name, &description));
    }

    let others: Vec<_> = failed_before
        .iter()
        .filter(|name| !problems.contains_key(*name))
        .map(String::as_str)
        .collect();
    if others.is_empty() {
        return Ok(problems);
    }

    for (name, description, load, active, _, _, path, ..) in
        manager.list_units_by_names(&others).await?
    {
        let mut result = None;
        if active == "inactive" && load != "not-found" {
            result = last_result(connection, &name, &path).await?;
        }
        if !has_recovered(&load, &active, result.as_deref()) {
            problems.insert(name.clone(), to_problem(name, &description));
        }
    }

    Ok(problems)
}

/// Whether the problem of a unit that failed before is over. A unit that is only being
/// started again may well fail again. `result` is that of its last run, if it has one.
pub fn has_recovered(load: &str, active: &str, result: Option<&str>) -> bool {
    match active {
        "active" => true,
        "inactive" => load == "not-found" || result.is_none_or(|result| result == SUCCESS),
        _ => false,
    }
}

/// Units that run nothing, such as targets, have no result.
async fn last_result(
    connection: &Connection,
    name: &str,
    path: &OwnedObjectPath,
) -> zbus::Result<Option<String>> {
    let interface = match name.rsplit_once('.') {
        Some((_, "service")) => "org.freedesktop.systemd1.Service",
        Some((_, "socket")) => "org.freedesktop.systemd1.Socket",
        Some((_, "timer")) => "org.freedesktop.systemd1.Timer",
        Some((_, "mount")) => "org.freedesktop.systemd1.Mount",
        Some((_, "automount")) => "org.freedesktop.systemd1.Automount",
        Some((_, "swap")) => "org.freedesktop.systemd1.Swap",
        Some((_, "path")) => "org.freedesktop.systemd1.Path",
        Some((_, "scope")) => "org.freedesktop.systemd1.Scope",
        _ => return Ok(None),
    };
    // Without the cache this only asks once, and does not subscribe to the unit.
    let unit: zbus::Proxy<'_> = zbus::proxy::Builder::new(connection)
        .destination("org.freedesktop.systemd1")
        .path(path)
        .interface(interface)
        .cache_properties(zbus::proxy::CacheProperties::No)
        .build()
        .await?;

    unit.get_property("Result").await.map(Some)
}

async fn load_failed_units(services: &Arc<Services>) -> BTreeSet<String> {
    let database = Arc::clone(&services.database);
    let loaded = run_blocking(move || settings::read(&database.lock(), FAILED_UNITS)).await;

    loaded.flatten().unwrap_or_default()
}

/// If this cannot be saved, only a restart of the agent could end a problem early.
async fn remember(
    services: &Arc<Services>,
    failed_units: &mut BTreeSet<String>,
    current: BTreeSet<String>,
) {
    if *failed_units == current {
        return;
    }

    failed_units.clone_from(&current);
    let database = Arc::clone(&services.database);
    run_blocking(move || settings::write(&database.lock(), FAILED_UNITS, &current)).await;
}

/// `None` after a failure, which is in the journal.
async fn run_blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, DatabaseError> + Send + 'static,
) -> Option<T> {
    match task::spawn_blocking(work).await {
        Ok(Ok(value)) => Some(value),
        Ok(Err(error)) => {
            tracing::error!("could not use the list of failed units: {error}");
            None
        }
        Err(error) => {
            tracing::error!("the list of failed units stopped unexpectedly: {error}");
            None
        }
    }
}

fn to_problem(name: String, description: &str) -> Problem {
    Problem {
        kind: ProblemKind::FailedUnit,
        severity: Severity::Failed,
        title: format!("{name} failed"),
        detail: format!("{description}. Its log says why."),
        subject: name,
    }
}
