use std::{sync::Arc, time::Duration};

use futures_util::StreamExt;
use homepanel_protocol::{Problem, ProblemKind, Severity};
use tokio::time;
use zbus::{Connection, MatchRule, MessageStream, OwnedObjectPath, message};

use super::Services;

const AREA: &str = "services";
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
}

enum Signal {
    Units,
    UnitFiles,
    Unrelated,
}

/// Publishes failed units, and tells open pages about changes, without polling.
pub async fn follow_service_manager(services: Arc<Services>) {
    loop {
        if let Err(error) = follow(&services).await {
            tracing::warn!("lost the connection to the service manager: {error}");
        }
        time::sleep(RECONNECT_DELAY).await;
    }
}

async fn follow(services: &Services) -> zbus::Result<()> {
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
        publish_failed(services, &manager).await?;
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

async fn publish_failed(services: &Services, manager: &ManagerProxy<'_>) -> zbus::Result<()> {
    let failed = manager.list_units_filtered(&["failed"]).await?;
    let problems = failed
        .into_iter()
        .map(|(name, description, ..)| to_problem(name, &description))
        .collect();
    services.problems.publish(AREA, problems);

    Ok(())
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
