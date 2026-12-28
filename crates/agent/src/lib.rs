//! The root half of homepanel: sign-in, sessions, settings, audit log and safe
//! changes to system files.

pub mod accounts;
pub mod areas;
pub mod audit;
pub mod command;
pub mod config_writer;
pub mod database;
mod pam;
pub mod problems;
pub mod service;
pub mod sessions;
pub mod settings;
mod sign_in_limits;
pub mod socket;
pub mod stream;
pub mod thresholds;
pub mod work;

use std::{
    env,
    path::{Path, PathBuf},
    sync::Arc,
};

use nix::unistd::User;

use crate::{
    accounts::LinuxAccounts,
    areas::{Areas, Dependencies, cooling, graphics},
    database::Database,
    service::Service,
};

/// These have defaults for the installed panel. A development copy sets them to run
/// beside it.
const STATE_DIRECTORY: (&str, &str) = ("HOMEPANEL_STATE", "/var/lib/homepanel");
const SOCKET: (&str, &str) = ("HOMEPANEL_SOCKET", homepanel_protocol::SOCKET_PATH);
/// A test copy can use a folder that stands in for the kernel's `/sys`.
const SYS: (&str, &str) = ("HOMEPANEL_SYS", "/sys");
const WEB_USER: (&str, &str) = ("HOMEPANEL_WEB_USER", "homepanel");

#[derive(Debug, thiserror::Error)]
pub enum StartError {
    #[error("the system user {0} does not exist, run the installer")]
    NoWebUser(String),
    #[error("could not look up the web service's user: {0}")]
    WebUserLookup(nix::Error),
    #[error("could not open the database: {0}")]
    Database(#[from] database::DatabaseError),
    #[error("could not listen on the socket: {0}")]
    Socket(std::io::Error),
}

#[derive(Debug, thiserror::Error)]
pub enum ReleaseError {
    #[error("the processor fan was not given back: {0}")]
    Processor(cooling::hardware::FanError),
    #[error("the graphics card's fan was not given back: {0}")]
    Card(graphics::card::CardError),
    #[error("no fan was given back, neither the processor's ({processor}) nor the card's ({card})")]
    Both {
        processor: cooling::hardware::FanError,
        card: graphics::card::CardError,
    },
}

fn from_environment((name, default): (&str, &str)) -> String {
    env::var(name).unwrap_or_else(|_| default.to_owned())
}

/// Runs until asked to stop. A request already being handled is finished first,
/// because the runtime waits for blocking work, so a file change is never cut short.
pub async fn run() -> Result<(), StartError> {
    let state_directory = PathBuf::from(from_environment(STATE_DIRECTORY));
    let socket_path = from_environment(SOCKET);
    let web_user_name = from_environment(WEB_USER);
    let web_user = User::from_name(&web_user_name)
        .map_err(StartError::WebUserLookup)?
        .ok_or(StartError::NoWebUser(web_user_name))?;

    let database = Arc::new(Database::open(&state_directory.join("homepanel.db"))?);
    let mut dependencies = Dependencies::new(Arc::clone(&database), &state_directory);
    dependencies.sources.sys = PathBuf::from(from_environment(SYS));
    let areas = Areas::new(dependencies);
    let service = Arc::new(Service::new(database, Box::new(LinuxAccounts), areas));
    let stopping = Arc::clone(&service);
    let listener =
        socket::listen(Path::new(&socket_path), web_user.uid).map_err(StartError::Socket)?;
    service.areas().start();

    tracing::info!("agent ready on {socket_path}");

    tokio::select! {
        () = socket::serve(listener, service, web_user.uid) => {}
        result = stop_requested() => result.map_err(StartError::Socket)?,
    }
    stopping.areas().stop();

    Ok(())
}

/// The service manager runs this whenever the agent has ended, also after a crash.
/// The processor comes first, and neither fan keeps the other from being given back.
pub fn release_fan() -> Result<(), ReleaseError> {
    let state_directory = PathBuf::from(from_environment(STATE_DIRECTORY));
    let sys = PathBuf::from(from_environment(SYS));

    let processor = cooling::release(&sys, &state_directory);
    if matches!(processor, Ok(true)) {
        tracing::info!("the firmware controls the processor fan again");
    }
    let card = graphics::release(&graphics::nvidia::find, &state_directory);
    if matches!(card, Ok(true)) {
        tracing::info!("the graphics card controls its fan again");
    }

    match (processor, card) {
        (Err(processor), Err(card)) => Err(ReleaseError::Both { processor, card }),
        (Err(error), Ok(_)) => Err(ReleaseError::Processor(error)),
        (Ok(_), Err(error)) => Err(ReleaseError::Card(error)),
        (Ok(_), Ok(_)) => Ok(()),
    }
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
