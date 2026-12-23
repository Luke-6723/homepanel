#![allow(clippy::unwrap_used)]

use std::{path::Path, process::Command, sync::Arc, time::Duration};

use homepanel_agent::{
    areas::{
        Dependencies,
        services::{Services, access, change, list, watch::has_recovered},
    },
    database::Database,
    problems::ProblemBoard,
};
use homepanel_protocol::{
    AgentError,
    areas::services::{Startup, UnitKind},
};
use tempfile::TempDir;
use tokio::time;

/// Longer than the watcher waits after a change.
const SETTLED: Duration = Duration::from_secs(3);

#[test]
fn only_plain_names_of_units_that_can_be_changed_are_accepted() {
    for name in [
        "example.service",
        "example@one.service",
        "dev-disk\\x2dby.socket",
        "a.timer",
    ] {
        assert!(change::check_name(name).is_ok(), "{name}");
    }

    for name in [
        "",
        "-H.service",
        "--root=x.service",
        ".service",
        "../example.service",
        "a b.service",
        "*.service",
        "a.service\n",
        "example@.service",
        "example.mount",
        "example",
    ] {
        assert!(
            matches!(change::check_name(name), Err(AgentError::InvalidInput(_))),
            "{name}"
        );
    }
}

#[test]
fn a_unit_name_says_what_kind_it_is() {
    assert_eq!(list::kind_of("a.b.service"), UnitKind::Service);
    assert_eq!(list::kind_of("a.timer"), UnitKind::Timer);
    assert_eq!(list::kind_of("a.socket"), UnitKind::Socket);
    assert_eq!(list::kind_of("srv-data.mount"), UnitKind::Other);
}

#[test]
fn only_units_with_an_install_section_can_be_switched() {
    assert_eq!(list::to_startup("enabled-runtime"), Startup::Enabled);
    assert_eq!(list::to_startup("disabled"), Startup::Disabled);
    assert_eq!(list::to_startup("masked"), Startup::Masked);
    assert_eq!(list::to_startup("static"), Startup::Fixed);
    assert_eq!(list::to_startup("transient"), Startup::Fixed);
}

#[test]
fn a_failed_unit_stays_a_problem_until_it_works_or_is_gone() {
    for active in ["activating", "deactivating", "failed"] {
        assert!(
            !has_recovered("loaded", active, Some("success")),
            "{active}"
        );
    }
    assert!(!has_recovered("loaded", "inactive", Some("exit-code")));

    assert!(has_recovered("loaded", "active", None));
    assert!(has_recovered("loaded", "inactive", Some("success")));
    assert!(has_recovered("loaded", "inactive", None));
    assert!(has_recovered("not-found", "inactive", None));
}

#[test]
fn a_process_is_traced_to_the_unit_that_must_not_stop() {
    let nothing: [&str; 0] = [];

    assert_eq!(
        access::units_in_cgroup("0::/system.slice/nginx.service\n"),
        ["nginx.service"]
    );
    assert_eq!(
        access::units_in_cgroup("0::/system.slice/docker-0a1b.scope\n"),
        ["containerd.service", "docker.service"]
    );
    assert_eq!(
        access::units_in_cgroup("0::/user.slice/user-1000.slice/user@1000.service/app.service\n"),
        nothing
    );
    assert_eq!(
        access::units_in_cgroup("0::/user.slice/user-1000.slice/session-3.scope\n"),
        nothing
    );
}

fn follow_units(folder: &Path) -> Arc<ProblemBoard> {
    let database = Arc::new(Database::open(&folder.join("test.db")).unwrap());
    let dependencies = Dependencies::new(database, folder);
    Arc::new(Services::new(&dependencies)).start();

    dependencies.problems
}

fn has_problem(board: &ProblemBoard, unit: &str) -> bool {
    board.all().iter().any(|problem| problem.subject == unit)
}

fn systemctl(arguments: &[&str]) {
    let status = Command::new("systemctl")
        .arg("--user")
        .args(arguments)
        .status()
        .unwrap();
    assert!(status.success(), "{arguments:?}");
}

/// A job that runs for 5 seconds and fails while the file `broken` exists.
struct Job {
    name: String,
    folder: TempDir,
}

impl Job {
    fn new() -> Self {
        let folder = TempDir::new().unwrap();
        let name = format!("hpt-job-{}.service", std::process::id());
        let path = folder.path().join(&name);
        let broken = folder.path().join("broken");
        std::fs::write(&broken, "").unwrap();
        let unit = format!(
            "[Service]\nType=oneshot\nExecStart=sleep 5\nExecStart=test ! -e {}\n",
            broken.display()
        );
        std::fs::write(&path, unit).unwrap();
        systemctl(&["link", "--runtime", path.to_str().unwrap()]);

        Self { name, folder }
    }

    async fn start(&self) {
        systemctl(&["start", "--no-block", &self.name]);
        time::sleep(SETTLED).await;
    }

    async fn finish(&self) {
        time::sleep(Duration::from_secs(5)).await;
    }

    fn repair(&self) {
        std::fs::remove_file(self.folder.path().join("broken")).unwrap();
    }
}

impl Drop for Job {
    fn drop(&mut self) {
        for action in ["stop", "reset-failed", "disable"] {
            let _ = Command::new("systemctl")
                .args(["--user", "--runtime", action, &self.name])
                .status();
        }
    }
}

/// Uses the service manager of the user, so that it changes nothing on the server:
/// `DBUS_SYSTEM_BUS_ADDRESS=unix:path=$XDG_RUNTIME_DIR/bus cargo test --test services -- --ignored`
#[tokio::test]
#[ignore = "needs a systemd user session"]
async fn a_job_that_keeps_failing_is_one_problem_until_it_succeeds() {
    let job = Job::new();
    let state = TempDir::new().unwrap();
    let board = follow_units(state.path());

    job.start().await;
    assert!(!has_problem(&board, &job.name));
    job.finish().await;
    assert!(has_problem(&board, &job.name));

    job.start().await;
    assert!(has_problem(&board, &job.name), "it ended on the next run");
    let after_restart = follow_units(state.path());
    time::sleep(SETTLED).await;
    assert!(
        has_problem(&after_restart, &job.name),
        "it ended when the agent restarted"
    );
    job.finish().await;
    assert!(has_problem(&board, &job.name));

    job.repair();
    job.start().await;
    assert!(has_problem(&board, &job.name));
    job.finish().await;
    assert!(!has_problem(&board, &job.name));
    assert!(!has_problem(&after_restart, &job.name));
}
