//! One module per area of the panel. This file only connects them.

pub mod alerts;
pub mod cooling;
pub mod docker;
pub mod graphics;
pub mod lights;
pub mod logs;
pub mod metrics;
pub mod remote_access;
pub mod runners;
pub mod services;
pub mod shares;
pub mod storage;
pub mod terminal;
pub mod updates;

use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

use homepanel_protocol::{
    AgentError, AuditAction, AuditResult,
    areas::{AreaRequest, AreaResponse, AreaStreamRequest},
};

use crate::{
    audit::{self, Actor, NewEntry},
    config_writer::ConfigWriter,
    database::Database,
    problems::ProblemBoard,
    service::unix_time,
    sessions::Session,
    stream::{StreamChannel, StreamError},
    work::WorkBoard,
};

/// What every area may use.
pub struct Dependencies {
    pub database: Arc<Database>,
    pub config_writer: Arc<ConfigWriter>,
    pub problems: Arc<ProblemBoard>,
    pub alert_endpoints: alerts::Endpoints,
    pub work: WorkBoard,
    pub docker_tools: docker::Tools,
    /// Where the cooling area finds the sensors and fans.
    pub sources: metrics::readings::Sources,
    pub find_graphics_card: graphics::card::Finder,
    pub find_lights: lights::controller::Finder,
    /// Readable by root only. An area keeps its files in a folder of its own here.
    pub state_directory: PathBuf,
}

impl Dependencies {
    pub fn new(database: Arc<Database>, state_directory: &Path) -> Self {
        let backups = state_directory.join("backups");

        Self {
            config_writer: Arc::new(ConfigWriter::new(Arc::clone(&database), backups)),
            problems: Arc::new(ProblemBoard::default()),
            alert_endpoints: alerts::Endpoints::default(),
            work: WorkBoard::default(),
            docker_tools: docker::Tools::default(),
            sources: metrics::readings::Sources::default(),
            find_graphics_card: Arc::new(graphics::nvidia::find),
            find_lights: Arc::new(lights::smbus::find),
            state_directory: state_directory.to_owned(),
            database,
        }
    }
}

/// The signed-in user behind one request.
pub struct Context<'a> {
    pub actor: &'a Actor,
    pub username: &'a str,
    pub session_id: i64,
    database: &'a Database,
}

impl<'a> Context<'a> {
    pub fn new(
        actor: &'a Actor,
        username: &'a str,
        session_id: i64,
        database: &'a Database,
    ) -> Self {
        Self {
            actor,
            username,
            session_id,
            database,
        }
    }
    /// Records a change in the audit log. `phrase` completes "asked to", for example
    /// "restart nginx.service". It must never hold a secret, and neither must the error.
    pub fn record<T>(&self, phrase: &str, outcome: &Result<T, AgentError>) {
        let mut result = AuditResult::Succeeded;
        if outcome.is_err() {
            result = AuditResult::Failed;
        }
        let entry = NewEntry {
            at: unix_time(),
            actor: self.actor,
            action: AuditAction::Perform,
            target: phrase,
            result,
            detail: "",
        };

        if let Err(error) = audit::record(&self.database.lock(), &entry) {
            tracing::error!("could not record \"{phrase}\": {error}");
        }
    }
}

/// Refuses an action that destroys data unless the user typed the expected text.
pub fn require_confirmation(typed: &str, expected: &str) -> Result<(), AgentError> {
    if typed == expected {
        return Ok(());
    }

    Err(AgentError::InvalidInput(format!(
        "Type {expected} to confirm."
    )))
}

pub struct Areas {
    database: Arc<Database>,
    metrics: Arc<metrics::Metrics>,
    services: Arc<services::Services>,
    logs: Arc<logs::Logs>,
    terminal: Arc<terminal::Terminal>,
    storage: Arc<storage::Storage>,
    cooling: Arc<cooling::Cooling>,
    graphics: Arc<graphics::Graphics>,
    lights: Arc<lights::Lights>,
    runners: Arc<runners::Runners>,
    docker: Arc<docker::Docker>,
    shares: Arc<shares::Shares>,
    updates: Arc<updates::Updates>,
    alerts: Arc<alerts::Alerts>,
    remote_access: Arc<remote_access::RemoteAccess>,
}

impl Areas {
    pub fn new(dependencies: Dependencies) -> Self {
        Self {
            metrics: Arc::new(metrics::Metrics::new(&dependencies)),
            services: Arc::new(services::Services::new(&dependencies)),
            logs: Arc::new(logs::Logs::new(&dependencies)),
            terminal: Arc::new(terminal::Terminal::new(&dependencies)),
            storage: Arc::new(storage::Storage::new(&dependencies)),
            cooling: Arc::new(cooling::Cooling::new(&dependencies)),
            graphics: Arc::new(graphics::Graphics::new(&dependencies)),
            lights: Arc::new(lights::Lights::new(&dependencies)),
            runners: Arc::new(runners::Runners::new(&dependencies)),
            docker: Arc::new(docker::Docker::new(&dependencies)),
            shares: Arc::new(shares::Shares::new(&dependencies)),
            updates: Arc::new(updates::Updates::new(&dependencies)),
            alerts: Arc::new(alerts::Alerts::new(&dependencies)),
            remote_access: Arc::new(remote_access::RemoteAccess::new(&dependencies)),
            database: dependencies.database,
        }
    }

    pub fn start(&self) {
        self.metrics.start();
        self.services.start();
        self.logs.start();
        self.terminal.start();
        self.storage.start();
        self.cooling.start();
        self.graphics.start();
        self.lights.start();
        self.runners.start();
        self.docker.start();
        self.shares.start();
        self.updates.start();
        self.alerts.start();
        self.remote_access.start();
    }

    /// Blocks until the work that must not be left half done is finished.
    pub fn stop(&self) {
        self.graphics.stop();
    }

    pub fn has_graphics_card(&self) -> bool {
        self.graphics.has_card()
    }

    pub fn has_lights(&self) -> bool {
        self.lights.has_controller()
    }

    pub fn has_runners(&self) -> bool {
        self.runners.has_runners()
    }

    pub fn lights(&self) -> &Arc<lights::Lights> {
        &self.lights
    }

    pub fn alerts(&self) -> &Arc<alerts::Alerts> {
        &self.alerts
    }

    pub fn handle(
        &self,
        actor: &Actor,
        session: &Session,
        request: AreaRequest,
    ) -> Result<AreaResponse, AgentError> {
        let context = &Context::new(actor, &session.username, session.id, &self.database);

        match request {
            AreaRequest::Metrics(request) => self
                .metrics
                .handle(context, request)
                .map(AreaResponse::Metrics),
            AreaRequest::Services(request) => self
                .services
                .handle(context, request)
                .map(AreaResponse::Services),
            AreaRequest::Logs(request) => {
                self.logs.handle(context, request).map(AreaResponse::Logs)
            }
            AreaRequest::Terminal(request) => self
                .terminal
                .handle(context, request)
                .map(AreaResponse::Terminal),
            AreaRequest::Storage(request) => self
                .storage
                .handle(context, request)
                .map(AreaResponse::Storage),
            AreaRequest::Cooling(request) => self
                .cooling
                .handle(context, request)
                .map(AreaResponse::Cooling),
            AreaRequest::Graphics(request) => self
                .graphics
                .handle(context, request)
                .map(AreaResponse::Graphics),
            AreaRequest::Lights(request) => self
                .lights
                .handle(context, request)
                .map(AreaResponse::Lights),
            AreaRequest::Runners(request) => self
                .runners
                .handle(context, request)
                .map(AreaResponse::Runners),
            AreaRequest::Docker(request) => self
                .docker
                .handle(context, request)
                .map(AreaResponse::Docker),
            AreaRequest::Shares(request) => self
                .shares
                .handle(context, request)
                .map(AreaResponse::Shares),
            AreaRequest::Updates(request) => self
                .updates
                .handle(context, request)
                .map(AreaResponse::Updates),
            AreaRequest::Alerts(request) => self
                .alerts
                .handle(context, request)
                .map(AreaResponse::Alerts),
            AreaRequest::RemoteAccess(request) => self
                .remote_access
                .handle(context, request)
                .map(AreaResponse::RemoteAccess),
        }
    }

    pub async fn stream(
        &self,
        session: &Session,
        request: AreaStreamRequest,
        channel: StreamChannel,
    ) -> Result<(), StreamError> {
        let username = &session.username;

        match request {
            AreaStreamRequest::Metrics(request) => {
                self.metrics.stream(username, request, channel).await
            }
            AreaStreamRequest::Services(request) => {
                self.services.stream(username, request, channel).await
            }
            AreaStreamRequest::Logs(request) => self.logs.stream(username, request, channel).await,
            AreaStreamRequest::Terminal(request) => {
                self.terminal.stream(session, request, channel).await
            }
            AreaStreamRequest::Storage(request) => {
                self.storage.stream(username, request, channel).await
            }
            AreaStreamRequest::Cooling(request) => {
                self.cooling.stream(username, request, channel).await
            }
            AreaStreamRequest::Graphics(request) => {
                self.graphics.stream(username, request, channel).await
            }
            AreaStreamRequest::Lights(request) => {
                self.lights.stream(username, request, channel).await
            }
            AreaStreamRequest::Runners(request) => {
                self.runners.stream(username, request, channel).await
            }
            AreaStreamRequest::Docker(request) => {
                self.docker.stream(username, request, channel).await
            }
            AreaStreamRequest::Shares(request) => {
                self.shares.stream(username, request, channel).await
            }
            AreaStreamRequest::Updates(request) => {
                self.updates.stream(username, request, channel).await
            }
            AreaStreamRequest::Alerts(request) => {
                self.alerts.stream(username, request, channel).await
            }
            AreaStreamRequest::RemoteAccess(request) => {
                self.remote_access.stream(username, request, channel).await
            }
        }
    }
}
