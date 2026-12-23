mod launch;
pub mod output;
pub mod pty;
pub mod shell;

use std::{
    collections::HashMap,
    io,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    time::Duration,
};

use homepanel_protocol::{
    AgentError, StreamMessage,
    areas::terminal::{
        Request, Response, StreamRequest, TerminalControl, TerminalEvent, TerminalSize,
    },
};
use tokio::{process::Child, runtime::Handle, sync::Semaphore, task, time};

use self::{
    output::Next,
    pty::Pty,
    shell::{Connection, Shell},
};
use super::{Context, Dependencies};
use crate::{
    accounts::{Accounts, LinuxAccounts},
    command,
    database::{Database, DatabaseError},
    service::unix_time,
    sessions::{self, Session},
    settings,
    stream::{StreamChannel, StreamError, StreamReceiver, StreamSender},
};

/// How long a terminal waits for its page to come back.
const RESUME_TIME: Duration = Duration::from_secs(5 * 60);
/// How soon a terminal closes after its session ends.
const CHECK_INTERVAL: Duration = Duration::from_secs(1);
const STOP_TIMEOUT: Duration = Duration::from_secs(20);
const MAX_PER_SESSION: usize = 10;
const ID_BYTES: usize = 16;
/// How much output may be on its way to a page, so that Ctrl+C stays quick.
const MAX_UNSHOWN_BYTES: usize = 512 * 1024;

type Shells = HashMap<String, Arc<Shell>>;

pub struct Terminal {
    database: Arc<Database>,
    shells: Arc<Mutex<Shells>>,
}

impl Terminal {
    pub fn new(dependencies: &Dependencies) -> Self {
        Self {
            database: Arc::clone(&dependencies.database),
            shells: Arc::default(),
        }
    }

    /// Starts background work. Called once, inside the async runtime.
    pub fn start(self: &Arc<Self>) {}

    /// Runs on a thread that may block.
    pub fn handle(&self, context: &Context<'_>, request: Request) -> Result<Response, AgentError> {
        match request {
            Request::Open(size) => {
                let opened = Handle::current().block_on(self.open(context, size));
                context.record("open a terminal", &opened);
                opened.map(|id| Response::Opened { id })
            }
            Request::Close { id } => {
                if let Some(shell) = self.find(context.session_id, &id) {
                    shell.request_close();
                }
                Ok(Response::Closed)
            }
        }
    }

    async fn open(&self, context: &Context<'_>, size: TerminalSize) -> Result<String, AgentError> {
        let open_count = self
            .shells()
            .values()
            .filter(|shell| shell.session_id == context.session_id)
            .count();
        if open_count >= MAX_PER_SESSION {
            return Err(AgentError::InvalidInput(format!(
                "You already have {MAX_PER_SESSION} terminals open. Close one first."
            )));
        }

        let id = new_id()?;
        let pty = Pty::open(size).map_err(|error| pty_failure(&error))?;
        let child = launch::start_login_shell(&id, context.username, pty.path()).await?;
        let shell = Arc::new(Shell::new(context.session_id, pty));
        self.shells().insert(id.clone(), Arc::clone(&shell));

        let session = Session {
            id: context.session_id,
            username: context.username.to_owned(),
        };
        tokio::spawn(look_after(
            id.clone(),
            shell,
            child,
            session,
            Arc::clone(&self.database),
            Arc::clone(&self.shells),
        ));

        Ok(id)
    }

    /// Only the session that opened a terminal can find it.
    fn find(&self, session_id: i64, id: &str) -> Option<Arc<Shell>> {
        self.shells()
            .get(id)
            .filter(|shell| shell.session_id == session_id)
            .cloned()
    }

    fn shells(&self) -> MutexGuard<'_, Shells> {
        lock(&self.shells)
    }

    /// Dropped as soon as the browser leaves or the session ends. The shell goes on
    /// until `look_after` closes it.
    pub async fn stream(
        &self,
        session: &Session,
        request: StreamRequest,
        channel: StreamChannel,
    ) -> Result<(), StreamError> {
        let StreamRequest::Attach { id, size } = request;
        let StreamChannel {
            mut sender,
            receiver,
        } = channel;
        let Some(shell) = self.find(session.id, &id) else {
            return sender.send_json(&TerminalEvent::Gone).await;
        };
        let connection = Connection::new(Arc::clone(&shell), size)?;
        let replay_bytes = connection.replay_bytes;
        sender
            .send_json(&TerminalEvent::Attached { replay_bytes })
            .await?;

        let room = Semaphore::new(MAX_UNSHOWN_BYTES);
        tokio::select! {
            result = self.pass_input(&shell, session.id, receiver, &room) => result,
            result = pass_output(&connection, sender, &room) => result,
        }
    }

    async fn pass_input(
        &self,
        shell: &Shell,
        session_id: i64,
        mut receiver: StreamReceiver,
        room: &Semaphore,
    ) -> Result<(), StreamError> {
        loop {
            match receiver.receive().await? {
                StreamMessage::Binary(bytes) => shell.pty().write_all(&bytes).await?,
                StreamMessage::Text(text) => match serde_json::from_str(&text)? {
                    TerminalControl::Resize(size) => shell.pty().resize(size)?,
                    TerminalControl::Received { bytes } => {
                        let unshown = MAX_UNSHOWN_BYTES.saturating_sub(room.available_permits());
                        room.add_permits(bytes.min(unshown));
                    }
                    TerminalControl::Used => self.touch_session(session_id).await,
                },
            }
        }
    }

    async fn touch_session(&self, session_id: i64) {
        let database = Arc::clone(&self.database);
        let touched = task::spawn_blocking(move || {
            sessions::touch(&database.lock(), session_id, unix_time())
        })
        .await;

        if let Ok(Err(error)) = touched {
            tracing::error!("could not keep the session alive: {error}");
        }
    }
}

async fn pass_output(
    connection: &Connection,
    mut sender: StreamSender,
    room: &Semaphore,
) -> Result<(), StreamError> {
    loop {
        match connection.next().await {
            Next::Bytes(bytes) => {
                let length = u32::try_from(bytes.len()).unwrap_or(u32::MAX);
                sender.send_bytes(bytes).await?;
                // It is only closed together with this stream.
                if let Ok(permits) = room.acquire_many(length).await {
                    permits.forget();
                }
            }
            Next::Ended => return sender.send_json(&TerminalEvent::Ended).await,
            Next::Taken => return sender.send_json(&TerminalEvent::Taken).await,
            Next::Wait => {}
        }
    }
}

/// Runs for as long as the terminal is open, also while no page is connected.
async fn look_after(
    id: String,
    shell: Arc<Shell>,
    mut child: Child,
    session: Session,
    database: Arc<Database>,
    shells: Arc<Mutex<Shells>>,
) {
    shell
        .run(&mut child, must_close(&shell, session, database))
        .await;
    lock(&shells).remove(&id);

    if matches!(child.try_wait(), Ok(None)) {
        stop_unit(id).await;
    }
}

async fn must_close(shell: &Shell, session: Session, database: Arc<Database>) {
    loop {
        time::sleep(CHECK_INTERVAL).await;
        if shell.is_abandoned(RESUME_TIME) {
            return;
        }

        let database = Arc::clone(&database);
        let session = session.clone();
        let is_open = task::spawn_blocking(move || is_session_open(&database, &session)).await;
        if !matches!(is_open, Ok(Ok(true))) {
            return;
        }
    }
}

fn is_session_open(database: &Database, session: &Session) -> Result<bool, DatabaseError> {
    let connection = database.lock();
    let idle_hours = settings::load(&connection)?.session_idle_hours;
    sessions::remove_expired(&connection, idle_hours, unix_time())?;
    let is_open = sessions::is_open(&connection, session.id)?;
    drop(connection);

    Ok(is_open && LinuxAccounts.is_admin(&session.username))
}

async fn stop_unit(id: String) {
    let stopped = task::spawn_blocking(move || {
        let unit = launch::unit_name(&id);
        command::run("systemctl", &["stop", "--", &unit], STOP_TIMEOUT)
    })
    .await;

    if let Ok(Err(error)) = stopped {
        tracing::error!("could not stop a terminal: {error}");
    }
}

fn lock(shells: &Mutex<Shells>) -> MutexGuard<'_, Shells> {
    shells.lock().unwrap_or_else(PoisonError::into_inner)
}

fn new_id() -> Result<String, AgentError> {
    let mut bytes = [0; ID_BYTES];
    getrandom::fill(&mut bytes).map_err(|error| {
        tracing::error!("could not read random bytes: {error}");
        AgentError::Internal
    })?;

    Ok(bytes.iter().map(|byte| format!("{byte:02x}")).collect())
}

fn pty_failure(error: &io::Error) -> AgentError {
    AgentError::ToolFailed {
        message: "The terminal could not be opened.".to_owned(),
        detail: error.to_string(),
    }
}
