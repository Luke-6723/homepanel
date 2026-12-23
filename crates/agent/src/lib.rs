//! The root half of homepanel: sign-in, sessions, settings, audit log and safe
//! changes to system files.

pub mod accounts;
pub mod audit;
pub mod config_writer;
pub mod database;
mod pam;
pub mod service;
mod sessions;
mod settings;
mod sign_in_limits;
pub mod socket;

use std::{path::Path, sync::Arc};

use homepanel_protocol::SOCKET_PATH;
use nix::unistd::User;

use crate::{accounts::LinuxAccounts, database::Database, service::Service};

const DATABASE_PATH: &str = "/var/lib/homepanel/homepanel.db";
const WEB_USER: &str = "homepanel";

#[derive(Debug, thiserror::Error)]
pub enum StartError {
    #[error("the system user {WEB_USER} does not exist, run the installer")]
    NoWebUser,
    #[error("could not look up the system user {WEB_USER}: {0}")]
    WebUserLookup(nix::Error),
    #[error("could not open {DATABASE_PATH}: {0}")]
    Database(#[from] database::DatabaseError),
    #[error("could not listen on {SOCKET_PATH}: {0}")]
    Socket(std::io::Error),
}

/// Runs until asked to stop. A request already being handled is finished first,
/// because the runtime waits for blocking work, so a file change is never cut short.
pub async fn run() -> Result<(), StartError> {
    let web_user = User::from_name(WEB_USER)
        .map_err(StartError::WebUserLookup)?
        .ok_or(StartError::NoWebUser)?;
    let database = Database::open(Path::new(DATABASE_PATH))?;
    let service = Arc::new(Service::new(Arc::new(database), Box::new(LinuxAccounts)));
    let listener =
        socket::listen(Path::new(SOCKET_PATH), web_user.uid).map_err(StartError::Socket)?;

    tracing::info!("agent ready on {SOCKET_PATH}");

    tokio::select! {
        () = socket::serve(listener, service, web_user.uid) => {}
        result = stop_requested() => result.map_err(StartError::Socket)?,
    }

    Ok(())
}

async fn stop_requested() -> std::io::Result<()> {
    use tokio::signal::unix::{SignalKind, signal};

    let mut terminate = signal(SignalKind::terminate())?;
    let mut interrupt = signal(SignalKind::interrupt())?;

    tokio::select! {
        _ = terminate.recv() => {}
        _ = interrupt.recv() => {}
    }

    Ok(())
}
