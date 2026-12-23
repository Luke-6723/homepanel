#![allow(clippy::unwrap_used)]

use std::{
    fs,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    thread,
    time::SystemTime,
};

use homepanel_agent::{
    areas::{
        Context, Dependencies,
        updates::{
            Updates,
            machine::Machine,
            packages::{self, Pending},
            runs,
        },
    },
    audit::{self, Actor},
    database::Database,
    work::WorkBoard,
};
use homepanel_protocol::{
    AgentError, AuditEntry, AuditResult, ProblemKind,
    areas::updates::{Overview, Package, Reboot, Request, Response, RunState, Scope, Software},
};
use tempfile::TempDir;

#[derive(Default)]
struct State {
    pending: Pending,
    lists_fail: bool,
    needs_reboot: bool,
    has_docker: bool,
    is_unit_running: bool,
    refuses_unit: bool,
    answers_too_late: bool,
    started: Vec<Vec<String>>,
    log: PathBuf,
    reboots: usize,
}

#[derive(Default)]
struct FakeMachine(Mutex<State>);

impl FakeMachine {
    fn change(&self, change: impl FnOnce(&mut State)) {
        change(&mut self.0.lock().unwrap());
    }

    fn finish(&self, code: &str, output: &str) {
        self.write_result(code, output);
        self.change(|state| state.is_unit_running = false);
    }

    /// The unit is still there for a moment after this.
    fn write_result(&self, code: &str, output: &str) {
        let state = self.0.lock().unwrap();
        fs::write(&state.log, output).unwrap();
        fs::write(state.log.with_file_name("result"), code).unwrap();
    }
}

impl Machine for FakeMachine {
    fn pending(&self) -> Result<Pending, String> {
        let state = self.0.lock().unwrap();
        if state.lists_fail {
            return Err("E: The package lists are damaged".to_owned());
        }

        Ok(state.pending.clone())
    }

    /// Always different, so that every question reaches `pending`.
    fn package_state(&self) -> Vec<Option<SystemTime>> {
        vec![Some(SystemTime::now())]
    }

    fn lists_downloaded_at(&self) -> Option<i64> {
        Some(1_000)
    }

    fn download_lists(&self) -> Result<(), String> {
        Ok(())
    }

    fn needed_reboot(&self) -> Option<Reboot> {
        let needs_reboot = self.0.lock().unwrap().needs_reboot;

        needs_reboot.then(|| Reboot {
            packages: vec!["linux-base".to_owned()],
        })
    }

    fn has_docker(&self) -> bool {
        self.0.lock().unwrap().has_docker
    }

    fn start_unit(&self, _script: &Path, log: &Path, arguments: &[&str]) -> Result<(), String> {
        let mut state = self.0.lock().unwrap();
        if state.refuses_unit {
            return Err("Failed to start transient service unit".to_owned());
        }
        state.is_unit_running = true;
        if state.answers_too_late {
            return Err("systemd-run did not finish within 20 seconds.".to_owned());
        }
        state.log = log.to_owned();
        let arguments = arguments.iter().skip(1).map(|text| (*text).to_owned());
        state.started.push(arguments.collect());

        Ok(())
    }

    fn is_unit_running(&self) -> Result<bool, String> {
        Ok(self.0.lock().unwrap().is_unit_running)
    }

    fn reboot(&self) -> Result<(), String> {
        self.0.lock().unwrap().reboots += 1;

        Ok(())
    }
}

struct Panel {
    database: Arc<Database>,
    dependencies: Dependencies,
    machine: Arc<FakeMachine>,
    updates: Updates,
    _folder: TempDir,
}

impl Panel {
    fn new() -> Self {
        let folder = TempDir::new().unwrap();
        let database = Arc::new(Database::open(&folder.path().join("test.db")).unwrap());
        let dependencies = Dependencies::new(Arc::clone(&database), folder.path());
        let machine = Arc::new(FakeMachine::default());
        let updates = Updates::on(&dependencies, Arc::clone(&machine) as Arc<dyn Machine>);

        Self {
            database,
            dependencies,
            machine,
            updates,
            _folder: folder,
        }
    }

    /// Also forgets which work was under way, as a new process does.
    fn restart_agent(&mut self) {
        self.dependencies.work = WorkBoard::default();
        let machine = Arc::clone(&self.machine) as Arc<dyn Machine>;
        self.updates = Updates::on(&self.dependencies, machine);
    }

    fn send(&self, request: Request) -> Result<Response, AgentError> {
        let actor = Actor {
            username: Some("alice".to_owned()),
            client_address: "192.0.2.1".to_owned(),
        };

        self.updates
            .handle(&Context::new(&actor, "alice", 1, &self.database), request)
    }

    fn overview(&self) -> Overview {
        let Response::Overview(overview) = self.send(Request::Overview).unwrap() else {
            panic!("expected an overview");
        };

        overview
    }

    fn state(&self) -> Option<RunState> {
        self.updates.latest_run().map(|run| run.state)
    }

    fn audit(&self) -> Vec<AuditEntry> {
        audit::list(&self.database.lock(), None, 0).unwrap().entries
    }

    fn is_other_work_allowed(&self) -> bool {
        self.dependencies.work.begin("preparing a disk").is_ok()
    }

    fn problem_kinds(&self) -> Vec<ProblemKind> {
        let problems = self.dependencies.problems.all();

        problems.iter().map(|problem| problem.kind).collect()
    }
}

fn package(name: &str, installed: Option<&str>, is_security: bool) -> Package {
    Package {
        name: name.to_owned(),
        installed: installed.map(str::to_owned),
        available: "2".to_owned(),
        is_security,
    }
}

fn some_updates() -> Pending {
    Pending {
        packages: vec![
            package("openssl", Some("1"), true),
            package("libnew", None, true),
            package("nano", Some("1"), false),
        ],
        held_back: Vec::new(),
    }
}

const SIMULATION: &str = "\
Reading package lists...
The following packages have been kept back:
  linux-generic
  linux-image-generic
The following upgrades have been deferred due to phasing:
  snapd
The following packages will be upgraded:
  libc6 nano
2 upgraded, 1 newly installed, 0 to remove and 3 not upgraded.
Inst libc6 [2.39-1] (2.39-3 Ubuntu:24.04/noble-updates [amd64])
Inst libnew (1.0 Ubuntu:24.04/noble-updates, Ubuntu:24.04/noble-security [amd64]) []
Inst nano [7.2-1] (7.2-2 Ubuntu:24.04/noble-updates [amd64]) [libc6:amd64 ]
Conf libc6 (2.39-3 Ubuntu:24.04/noble-updates [amd64])
";

const POLICY: &str = "\
libc6:
  Installed: 2.39-1
  Candidate: 2.39-3
  Version table:
     2.39-3 500
        500 http://archive.example.com/ubuntu noble-updates/main amd64 Packages
     2.39-2 500
        500 http://security.example.com/ubuntu noble-security/main amd64 Packages
 *** 2.39-1 100
        100 /var/lib/dpkg/status
nano:
  Installed: 7.2-1
  Candidate: 7.2-2
  Version table:
     7.2-2 500
        500 http://archive.example.com/ubuntu noble-updates/main amd64 Packages
 *** 7.2-1 100
        500 http://security.example.com/ubuntu noble-security/main amd64 Packages
        100 /var/lib/dpkg/status
";

#[test]
fn the_plan_of_apt_is_read() {
    let pending = packages::parse_simulation(SIMULATION);

    let names: Vec<_> = pending
        .packages
        .iter()
        .map(|package| (package.name.as_str(), package.installed.as_deref()))
        .collect();
    assert_eq!(
        names,
        [
            ("libc6", Some("2.39-1")),
            ("libnew", None),
            ("nano", Some("7.2-1"))
        ]
    );
    assert_eq!(pending.packages[0].available, "2.39-3");
    assert!(pending.packages[1].is_security);
    assert_eq!(
        pending.held_back,
        ["linux-generic", "linux-image-generic", "snapd"]
    );
}

#[test]
fn a_security_fix_counts_when_a_newer_normal_update_hides_it() {
    let mut packages = packages::parse_simulation(SIMULATION).packages;

    packages::mark_security(&mut packages, POLICY);

    assert!(packages[0].is_security, "the skipped version was a fix");
    assert!(!packages[2].is_security, "the fix is installed already");
}

#[test]
fn only_the_last_state_of_a_progress_line_is_kept() {
    let output = "(Reading database ... 5%\r(Reading database ... 100%\r\nDone\n";

    assert_eq!(runs::readable(output), "(Reading database ... 100%\nDone\n");
}

#[test]
fn a_long_output_loses_its_start() {
    let output = "é line\n".repeat(100_000);

    let shown = runs::readable(&output);

    assert!(shown.len() < 300_000);
    assert!(shown.starts_with("(the start is left out)\né line\n"));
}

#[test]
fn only_security_updates_are_named_for_a_security_run() {
    let panel = Panel::new();
    panel.machine.change(|state| state.pending = some_updates());

    panel.send(Request::Install(Scope::Security)).unwrap();

    let started = panel.machine.0.lock().unwrap().started.clone();
    assert_eq!(started, [["upgrade-only", "openssl"]]);
}

#[test]
fn a_security_run_without_security_updates_is_refused() {
    let panel = Panel::new();

    let result = panel.send(Request::Install(Scope::Security));

    assert!(matches!(result, Err(AgentError::InvalidInput(_))));
    assert_eq!(panel.audit()[0].result, AuditResult::Failed);
}

#[test]
fn a_run_goes_on_while_the_agent_restarts_and_is_recorded_once() {
    let mut panel = Panel::new();
    panel.send(Request::Install(Scope::All)).unwrap();
    panel.updates.check();
    assert_eq!(panel.state(), Some(RunState::Running));

    panel.restart_agent();
    assert_eq!(panel.state(), Some(RunState::Running));
    panel.machine.finish("0\n", "Setting up nano\n");
    panel.updates.check();
    panel.updates.check();
    panel.restart_agent();
    panel.updates.check();

    let run = panel.updates.latest_run().unwrap();
    assert_eq!(run.state, RunState::Succeeded);
    assert_eq!(run.output, "Setting up nano\n");
    let audit = panel.audit();
    assert_eq!(audit.len(), 1);
    assert_eq!(audit[0].target, "install all updates");
    assert_eq!(audit[0].username.as_deref(), Some("alice"));
    assert_eq!(audit[0].result, AuditResult::Succeeded);
}

#[test]
fn a_failed_and_an_interrupted_run_are_told_apart() {
    let panel = Panel::new();
    panel.send(Request::Install(Scope::All)).unwrap();
    panel.machine.finish("100\n", "E: Broken packages\n");
    panel.updates.check();
    assert_eq!(panel.state(), Some(RunState::Failed));

    panel
        .send(Request::InstallSoftware(Software::Samba))
        .unwrap();
    panel.machine.change(|state| state.is_unit_running = false);
    panel.updates.check();

    assert_eq!(panel.state(), Some(RunState::Interrupted));
    assert_eq!(panel.audit().len(), 2);
}

#[test]
fn nothing_else_starts_during_a_run() {
    let panel = Panel::new();
    panel.send(Request::Install(Scope::All)).unwrap();

    for request in [
        Request::Install(Scope::All),
        Request::InstallSoftware(Software::NfsServer),
        Request::Reboot,
    ] {
        let result = panel.send(request);
        assert!(matches!(result, Err(AgentError::InvalidInput(_))));
    }
    assert_eq!(panel.machine.0.lock().unwrap().reboots, 0);
}

#[test]
fn an_installation_keeps_other_work_away_until_its_unit_ends() {
    let mut panel = Panel::new();
    panel.send(Request::Install(Scope::All)).unwrap();
    assert!(!panel.is_other_work_allowed());

    panel.restart_agent();
    assert!(!panel.is_other_work_allowed(), "held again after a restart");

    panel.machine.write_result("0\n", "Done\n");
    panel.updates.check();
    assert_eq!(panel.state(), Some(RunState::Succeeded));
    assert!(!panel.is_other_work_allowed(), "the unit is still running");

    panel.machine.change(|state| state.is_unit_running = false);
    panel.updates.check();
    assert!(panel.is_other_work_allowed());
    panel.restart_agent();
    assert!(panel.is_other_work_allowed());
}

#[test]
fn a_unit_that_answers_too_late_still_keeps_other_work_away() {
    let panel = Panel::new();
    panel.machine.change(|state| state.answers_too_late = true);

    assert!(panel.send(Request::Install(Scope::All)).is_err());
    assert!(!panel.is_other_work_allowed());

    panel.machine.change(|state| state.is_unit_running = false);
    panel.updates.check();
    assert!(panel.is_other_work_allowed());
}

#[test]
fn work_that_must_not_be_cut_off_stops_a_restart_and_an_installation() {
    let panel = Panel::new();
    let erasing = panel.dependencies.work.begin("preparing a disk").unwrap();

    for request in [
        Request::Reboot,
        Request::Install(Scope::All),
        Request::InstallSoftware(Software::Samba),
    ] {
        let Err(AgentError::InvalidInput(message)) = panel.send(request) else {
            panic!("expected a refusal");
        };
        assert!(message.contains("preparing a disk"));
        assert_eq!(panel.audit()[0].result, AuditResult::Failed);
    }
    let state = panel.machine.0.lock().unwrap();
    assert_eq!((state.reboots, state.started.len()), (0, 0));
    drop(state);
    assert_eq!(panel.audit().len(), 3);

    drop(erasing);
    panel.send(Request::Reboot).unwrap();
    panel.updates.check();
    assert!(!panel.is_other_work_allowed());
    assert!(panel.send(Request::Install(Scope::All)).is_err());
}

#[test]
fn of_many_disruptive_requests_only_one_starts() {
    let panel = Panel::new();

    let started = thread::scope(|scope| {
        let requests: Vec<_> = (0..16)
            .map(|index| {
                let panel = &panel;
                scope.spawn(move || {
                    if index % 2 == 0 {
                        return panel.send(Request::Reboot).is_ok();
                    }
                    panel.send(Request::Install(Scope::All)).is_ok()
                })
            })
            .collect();

        let results = requests.into_iter().map(|request| request.join().unwrap());
        results.filter(|&is_started| is_started).count()
    });

    assert_eq!(started, 1);
}

#[test]
fn docker_is_only_installed_when_there_is_none() {
    let panel = Panel::new();
    panel.machine.change(|state| state.has_docker = true);

    let refused = panel.send(Request::InstallSoftware(Software::Docker));

    assert!(matches!(refused, Err(AgentError::InvalidInput(_))));
    assert!(panel.machine.0.lock().unwrap().started.is_empty());
    assert_eq!(panel.audit()[0].result, AuditResult::Failed);

    panel.machine.change(|state| state.has_docker = false);
    panel
        .send(Request::InstallSoftware(Software::Docker))
        .unwrap();
    assert_eq!(
        panel.machine.0.lock().unwrap().started,
        [["install", "docker.io", "docker-compose-v2"]]
    );
}

#[test]
fn a_unit_that_does_not_start_leaves_no_run_behind() {
    let panel = Panel::new();
    panel.machine.change(|state| state.refuses_unit = true);

    let result = panel.send(Request::Install(Scope::All));

    assert!(matches!(result, Err(AgentError::ToolFailed { .. })));
    assert_eq!(panel.state(), None);
    assert_eq!(panel.audit()[0].result, AuditResult::Failed);
}

#[test]
fn a_restart_is_asked_for_once_and_recorded() {
    let panel = Panel::new();

    panel.send(Request::Reboot).unwrap();

    assert_eq!(panel.machine.0.lock().unwrap().reboots, 1);
    assert_eq!(panel.audit()[0].target, "restart the server");
}

#[test]
fn problems_follow_the_updates_and_survive_a_failed_check() {
    let panel = Panel::new();
    panel.machine.change(|state| {
        state.pending = some_updates();
        state.needs_reboot = true;
    });
    panel.updates.check();
    let both = [ProblemKind::SecurityUpdates, ProblemKind::RebootNeeded];
    assert_eq!(panel.problem_kinds(), both);

    panel.machine.change(|state| state.lists_fail = true);
    panel.updates.check();
    assert_eq!(panel.problem_kinds(), both);

    panel.machine.change(|state| {
        state.lists_fail = false;
        state.pending = Pending::default();
        state.needs_reboot = false;
    });
    panel.updates.check();
    assert!(panel.problem_kinds().is_empty());
}

#[test]
fn a_page_view_shows_the_reason_for_a_restart() {
    let panel = Panel::new();
    panel.machine.change(|state| state.needs_reboot = true);

    let overview = panel.overview();

    assert_eq!(overview.checked_at, Some(1_000));
    assert_eq!(overview.reboot.unwrap().packages, ["linux-base"]);
}
