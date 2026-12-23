pub mod machine;
pub mod packages;
pub mod runs;

use std::{
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        mpsc::{self, Receiver, Sender},
    },
    thread,
    time::{Duration, Instant, SystemTime},
};

use homepanel_protocol::{
    AgentError, AuditAction, AuditResult, Problem, ProblemKind, Severity,
    areas::updates::{
        Overview, Reboot, Request, Response, Run, RunState, RunUpdate, Scope, Software,
        StreamRequest, Work,
    },
};

use self::{
    machine::{Machine, Ubuntu},
    packages::Pending,
    runs::{EndedRun, Runs},
};
use super::{Context, Dependencies};
use crate::{
    audit::{self, NewEntry},
    database::Database,
    problems::ProblemBoard,
    service::unix_time,
    settings,
    stream::{StreamChannel, StreamError},
    work::{WorkBoard, WorkGuard},
};

const AREA: &str = "updates";
const LISTS_DOWNLOADED_AT: &str = "updates.lists_downloaded_at";
const CHECK_INTERVAL: Duration = Duration::from_secs(60);
const RUNNING_CHECK_INTERVAL: Duration = Duration::from_millis(500);
/// Ubuntu downloads the lists once a day itself. This only steps in when it does not.
const MAX_LIST_AGE_SECONDS: i64 = 36 * 60 * 60;
const DOWNLOAD_RETRY_SECONDS: i64 = 6 * 60 * 60;
const INSTALLING: &str = "installing packages";
/// A server that is still here after this did not restart, so other work may start again.
const REBOOT_TIME_LIMIT: Duration = Duration::from_secs(10 * 60);

type PackageState = Vec<Option<SystemTime>>;

pub struct Updates {
    database: Arc<Database>,
    problems: Arc<ProblemBoard>,
    machine: Arc<dyn Machine>,
    runs: Runs,
    pending: Mutex<Option<(PackageState, Pending)>>,
    /// Held while an installation or a restart is started, so that only one can be.
    starting: Mutex<()>,
    work: WorkBoard,
    /// Held until the unit that installs packages ends.
    installing: Mutex<Option<WorkGuard>>,
    rebooting: Mutex<Option<(WorkGuard, Instant)>>,
    wake: Sender<()>,
    woken: Mutex<Option<Receiver<()>>>,
}

impl Updates {
    pub fn new(dependencies: &Dependencies) -> Self {
        Self::on(dependencies, Arc::new(Ubuntu))
    }

    pub fn on(dependencies: &Dependencies, machine: Arc<dyn Machine>) -> Self {
        let folder = dependencies.state_directory.join(AREA);
        let (wake, woken) = mpsc::channel();

        let updates = Self {
            database: Arc::clone(&dependencies.database),
            problems: Arc::clone(&dependencies.problems),
            runs: Runs::new(folder, Arc::clone(&machine)),
            machine,
            pending: Mutex::new(None),
            starting: Mutex::new(()),
            work: dependencies.work.clone(),
            installing: Mutex::new(None),
            rebooting: Mutex::new(None),
            wake,
            woken: Mutex::new(Some(woken)),
        };
        updates.hold_if_installing();

        updates
    }

    /// An installation goes on when the agent restarts, and can restart it once more.
    fn hold_if_installing(&self) {
        if !self.may_be_installing() {
            return;
        }

        match self.work.begin_disruptive(INSTALLING) {
            Ok(guard) => *lock(&self.installing) = Some(guard),
            Err(error) => tracing::error!("could not hold back other work: {error:?}"),
        }
    }

    /// Without an answer from systemd it counts as running when it has no result yet.
    fn may_be_installing(&self) -> bool {
        self.machine.is_unit_running().unwrap_or_else(|error| {
            tracing::warn!("could not ask for the installation: {error}");
            self.runs.is_running()
        })
    }

    /// The caller holds `starting`, or a new installation could lose its guard.
    fn release_ended_work(&self) {
        let mut installing = lock(&self.installing);
        if installing.is_some() && !self.runs.is_running() && !self.may_be_installing() {
            *installing = None;
        }

        lock(&self.rebooting).take_if(|(_, asked_at)| asked_at.elapsed() > REBOOT_TIME_LIMIT);
    }

    /// Starts background work. Called once, inside the async runtime.
    pub fn start(self: &Arc<Self>) {
        let Some(woken) = lock(&self.woken).take() else {
            return;
        };
        let updates = Arc::clone(self);

        thread::spawn(move || {
            let mut next_download_at = 0;
            loop {
                updates.check();
                updates.download_old_lists(&mut next_download_at);

                let mut interval = CHECK_INTERVAL;
                if updates.runs.is_running() || lock(&updates.installing).is_some() {
                    interval = RUNNING_CHECK_INTERVAL;
                }
                // Both a message and the end of the wait mean that it is time to look.
                let _ = woken.recv_timeout(interval);
            }
        });
    }

    /// Runs on a thread that may block.
    pub fn handle(&self, context: &Context<'_>, request: Request) -> Result<Response, AgentError> {
        match request {
            Request::Overview => Ok(Response::Overview(self.overview()?)),
            Request::Refresh => {
                self.download_lists().map_err(|detail| {
                    tool_failed(
                        "The package lists could not be downloaded completely.",
                        detail,
                    )
                })?;
                self.wake();
                Ok(Response::Done)
            }
            Request::Install(scope) => {
                let outcome = self.install_updates(context, scope);
                self.answer_start(context, Work::Updates(scope), outcome)
            }
            Request::InstallSoftware(software) => {
                let outcome = self.install_software(context, software);
                self.answer_start(context, Work::Software(software), outcome)
            }
            Request::Reboot => {
                let outcome = self.reboot();
                context.record("restart the server", &outcome);
                outcome.map(|()| Response::Done)
            }
        }
    }

    /// Dropped as soon as the browser leaves or the session ends.
    pub async fn stream(
        &self,
        _username: &str,
        request: StreamRequest,
        channel: StreamChannel,
    ) -> Result<(), StreamError> {
        let StreamChannel {
            mut sender,
            receiver,
        } = channel;
        let StreamRequest::Run = request;
        let mut runs = self.runs.follow();

        let send_changes = async {
            loop {
                let run = runs.borrow_and_update().clone();
                sender.send_json(&RunUpdate { run }).await?;
                if runs.changed().await.is_err() {
                    return Ok(());
                }
            }
        };

        tokio::select! {
            () = receiver.closed() => Ok(()),
            result = send_changes => result,
        }
    }

    pub fn latest_run(&self) -> Option<Run> {
        self.runs.latest()
    }

    fn overview(&self) -> Result<Overview, AgentError> {
        let pending = self
            .pending()
            .map_err(|detail| tool_failed("The pending updates could not be listed.", detail))?;

        Ok(Overview {
            checked_at: self.lists_downloaded_at(),
            packages: pending.packages,
            held_back: pending.held_back,
            reboot: self.machine.needed_reboot(),
        })
    }

    /// Asks apt again only when something changed. During an installation the answer
    /// would change all the time, so the last one stays.
    fn pending(&self) -> Result<Pending, String> {
        let mut known = lock(&self.pending);
        let state = self.machine.package_state();
        if let Some((known_state, pending)) = known.as_ref()
            && (*known_state == state || self.runs.is_running())
        {
            return Ok(pending.clone());
        }

        let pending = self.machine.pending()?;
        *known = Some((state, pending.clone()));

        Ok(pending)
    }

    fn install_updates(&self, context: &Context<'_>, scope: Scope) -> Result<(), AgentError> {
        let work = Work::Updates(scope);
        if scope == Scope::All {
            return self.start_run(context, work, &["upgrade"]);
        }

        let packages = self.overview()?.packages;
        let mut arguments = vec!["upgrade-only"];
        arguments.extend(
            packages
                .iter()
                .filter(|package| package.is_security && package.installed.is_some())
                .map(|package| package.name.as_str()),
        );
        if arguments.len() == 1 {
            return Err(AgentError::InvalidInput(
                "There are no security updates to install.".to_owned(),
            ));
        }

        self.start_run(context, work, &arguments)
    }

    fn install_software(
        &self,
        context: &Context<'_>,
        software: Software,
    ) -> Result<(), AgentError> {
        // Ubuntu's packages conflict with Docker's own, and would take their place.
        if software == Software::Docker && self.machine.has_docker() {
            return Err(AgentError::InvalidInput(
                "Docker is already on this server. homepanel does not replace it.".to_owned(),
            ));
        }

        let mut arguments = vec!["install"];
        arguments.extend(packages_of(software));

        self.start_run(context, Work::Software(software), &arguments)
    }

    fn start_run(
        &self,
        context: &Context<'_>,
        work: Work,
        arguments: &[&str],
    ) -> Result<(), AgentError> {
        let _guard = lock(&self.starting);
        self.refuse_while_running()?;
        *lock(&self.installing) = Some(self.work.begin_disruptive(INSTALLING)?);

        let started = self
            .runs
            .start(context.actor, work, arguments)
            .map_err(|detail| tool_failed("The installation could not be started.", detail));
        if started.is_err() {
            // systemd can have started the unit without answering in time.
            self.release_ended_work();
        }
        self.wake();

        started
    }

    /// An installation that starts is recorded when it ends, with its result.
    fn answer_start(
        &self,
        context: &Context<'_>,
        work: Work,
        outcome: Result<(), AgentError>,
    ) -> Result<Response, AgentError> {
        if outcome.is_err() {
            context.record(phrase(work), &outcome);
        }

        outcome.map(|()| Response::Done)
    }

    fn reboot(&self) -> Result<(), AgentError> {
        let _guard = lock(&self.starting);
        self.refuse_while_running()?;
        let guard = self.work.begin_disruptive("restarting the server")?;

        self.machine
            .reboot()
            .map_err(|detail| tool_failed("The server could not be restarted.", detail))?;
        *lock(&self.rebooting) = Some((guard, Instant::now()));

        Ok(())
    }

    fn refuse_while_running(&self) -> Result<(), AgentError> {
        if self.runs.is_running() {
            return Err(AgentError::InvalidInput(
                "Packages are being installed. Wait until that is done.".to_owned(),
            ));
        }

        Ok(())
    }

    fn wake(&self) {
        // Without a listener there is no background work to wake.
        let _ = self.wake.send(());
    }

    /// Follows the installation and publishes problems. Public for tests.
    pub fn check(&self) {
        let checked = {
            // An installation that is being started has no unit yet and looks interrupted.
            let _guard = lock(&self.starting);
            let checked = self.runs.check();
            self.release_ended_work();
            checked
        };
        match checked {
            Ok(Some(ended)) => self.record_end(&ended),
            Ok(None) => {}
            Err(error) => tracing::error!("could not follow the installation: {error}"),
        }
        if self.runs.is_running() {
            return;
        }

        match self.pending() {
            Ok(pending) => {
                let problems = problems(&pending, self.machine.needed_reboot());
                self.problems.publish(AREA, problems);
            }
            // The problems published before stay, because nothing says that they are over.
            Err(error) => tracing::warn!("could not list the pending updates: {error}"),
        }
    }

    fn record_end(&self, ended: &EndedRun) {
        let (result, detail) = match ended.state {
            RunState::Succeeded => (AuditResult::Succeeded, ""),
            RunState::Interrupted => (AuditResult::Failed, "It stopped before it was done"),
            RunState::Failed | RunState::Running => {
                (AuditResult::Failed, "The output is on the Updates page")
            }
        };
        let entry = NewEntry {
            at: unix_time(),
            actor: &ended.actor,
            action: AuditAction::Perform,
            target: phrase(ended.work),
            result,
            detail,
        };

        if let Err(error) = audit::record(&self.database.lock(), &entry) {
            tracing::error!("could not record an installation: {error}");
        }
    }

    fn lists_downloaded_at(&self) -> Option<i64> {
        let own = settings::read(&self.database.lock(), LISTS_DOWNLOADED_AT).unwrap_or_default();

        own.max(self.machine.lists_downloaded_at())
    }

    fn download_lists(&self) -> Result<(), String> {
        self.machine.download_lists()?;

        settings::write(&self.database.lock(), LISTS_DOWNLOADED_AT, &unix_time())
            .map_err(|error| error.to_string())
    }

    fn download_old_lists(&self, next_download_at: &mut i64) {
        let now = unix_time();
        let age = now - self.lists_downloaded_at().unwrap_or(0);
        if self.runs.is_running() || age < MAX_LIST_AGE_SECONDS || now < *next_download_at {
            return;
        }
        *next_download_at = now + DOWNLOAD_RETRY_SECONDS;

        if let Err(error) = self.download_lists() {
            tracing::warn!("could not download the package lists: {error}");
        }
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn tool_failed(message: &str, detail: String) -> AgentError {
    AgentError::ToolFailed {
        message: message.to_owned(),
        detail,
    }
}

fn packages_of(software: Software) -> &'static [&'static str] {
    match software {
        Software::Samba => &["samba"],
        Software::NfsServer => &["nfs-kernel-server"],
        Software::Docker => &["docker.io", "docker-compose-v2"],
        Software::Mergerfs => &["mergerfs"],
        Software::Wireguard => &["wireguard-tools", "nftables"],
        Software::Smartmontools => &["smartmontools"],
    }
}

/// Completes "asked to" in the activity log.
fn phrase(work: Work) -> &'static str {
    match work {
        Work::Updates(Scope::All) => "install all updates",
        Work::Updates(Scope::Security) => "install the security updates",
        Work::Software(Software::Samba) => "install Samba",
        Work::Software(Software::NfsServer) => "install the NFS server",
        Work::Software(Software::Docker) => "install Docker",
        Work::Software(Software::Mergerfs) => "install mergerfs",
        Work::Software(Software::Wireguard) => "install WireGuard",
        Work::Software(Software::Smartmontools) => "install smartmontools",
    }
}

fn problems(pending: &Pending, reboot: Option<Reboot>) -> Vec<Problem> {
    let mut problems = Vec::new();
    let names: Vec<_> = pending
        .packages
        .iter()
        .filter(|package| package.is_security)
        .map(|package| package.name.as_str())
        .collect();

    if !names.is_empty() {
        let mut title = format!("{} security updates are ready", names.len());
        if names.len() == 1 {
            title = "1 security update is ready".to_owned();
        }
        problems.push(Problem {
            kind: ProblemKind::SecurityUpdates,
            subject: "packages".to_owned(),
            severity: Severity::Warning,
            title,
            detail: names.join(", "),
        });
    }
    if let Some(reboot) = reboot {
        let mut detail = "An update only takes effect after a restart.".to_owned();
        if !reboot.packages.is_empty() {
            detail = format!("Needed by {}.", reboot.packages.join(", "));
        }
        problems.push(Problem {
            kind: ProblemKind::RebootNeeded,
            subject: "server".to_owned(),
            severity: Severity::Warning,
            title: "The server needs a restart".to_owned(),
            detail,
        });
    }

    problems
}
