pub mod exportfs;
pub mod exports;
pub mod nfs;
pub mod offers;
pub mod registry;
pub mod samba;
pub mod smb_conf;
pub mod snapshots;

use std::{sync::Arc, time::Duration};

use homepanel_protocol::{
    AgentError,
    areas::shares::{Overview, Request, Response, StreamRequest},
};

use self::{nfs::NfsServer, samba::SambaServer};
use super::{Context, Dependencies};
use crate::{
    command,
    stream::{StreamChannel, StreamError},
};

const TIMEOUT: Duration = Duration::from_secs(10);

pub struct Shares {
    samba: SambaServer,
    nfs: NfsServer,
}

impl Shares {
    pub fn new(dependencies: &Dependencies) -> Self {
        let writer = &dependencies.config_writer;

        Self {
            samba: SambaServer::new(Arc::clone(writer), &dependencies.state_directory),
            nfs: NfsServer::new(Arc::clone(writer)),
        }
    }

    /// Starts background work. Called once, inside the async runtime.
    pub fn start(self: &Arc<Self>) {}

    /// Runs on a thread that may block.
    pub fn handle(&self, context: &Context<'_>, request: Request) -> Result<Response, AgentError> {
        match request {
            Request::Overview => return self.overview().map(Response::Overview),
            Request::CreateShare {
                revision,
                name,
                settings,
            } => self.samba.create(context, &revision, &name, &settings),
            Request::ChangeShare {
                store,
                revision,
                name,
                settings,
            } => self
                .samba
                .change(context, store, &revision, &name, &settings),
            Request::RemoveShare {
                store,
                revision,
                name,
            } => self.samba.remove(context, store, &revision, &name),
            Request::UseRegistry { revision } => self.samba.use_registry(context, &revision),
            Request::SetPassword { username, password } => {
                self.samba.set_password(context, &username, &password)
            }
            Request::CreateExport { revision, export } => {
                self.nfs.create(context, &revision, &export)
            }
            Request::ChangeExport {
                revision,
                line,
                export,
            } => self.nfs.change(context, &revision, line, &export),
            Request::RemoveExport { revision, line } => self.nfs.remove(context, &revision, line),
        }?;

        Ok(Response::Done)
    }

    /// Dropped as soon as the browser leaves or the session ends.
    pub async fn stream(
        &self,
        _username: &str,
        request: StreamRequest,
        _channel: StreamChannel,
    ) -> Result<(), StreamError> {
        match request {}
    }

    fn overview(&self) -> Result<Overview, AgentError> {
        let samba = samba::is_installed()
            .then(|| self.samba.overview())
            .transpose()?;
        let nfs = nfs::is_installed()
            .then(|| self.nfs.overview())
            .transpose()?;

        Ok(Overview { samba, nfs })
    }
}

fn is_active(unit: &str) -> bool {
    command::run("systemctl", &["is-active", unit], TIMEOUT).is_ok()
}

fn tool_failed(message: &str, detail: String) -> AgentError {
    AgentError::ToolFailed {
        message: message.to_owned(),
        detail,
    }
}
