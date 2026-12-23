use std::{
    io,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    time::Duration,
};

use homepanel_protocol::areas::terminal::TerminalSize;
use tokio::{process::Child, sync::Notify};

use super::{
    output::{Next, Output},
    pty::Pty,
};

const READ_BYTES: usize = 16 * 1024;

/// One open terminal: a shell, its pseudo-terminal and its recent output.
pub struct Shell {
    pub session_id: i64,
    pty: Pty,
    output: Mutex<Output>,
    /// The connected page has read more, or has left.
    room: Notify,
    close: Notify,
}

impl Shell {
    pub fn new(session_id: i64, pty: Pty) -> Self {
        Self {
            session_id,
            pty,
            output: Mutex::default(),
            room: Notify::new(),
            close: Notify::new(),
        }
    }

    pub fn pty(&self) -> &Pty {
        &self.pty
    }

    pub fn request_close(&self) {
        self.close.notify_one();
    }

    /// Whether no page has been connected for this long.
    pub fn is_abandoned(&self, limit: Duration) -> bool {
        self.output()
            .unwatched_since()
            .is_some_and(|since| since.elapsed() > limit)
    }

    /// Keeps the output until the shell ends, someone closes it, or `must_close` is
    /// ready.
    pub async fn run(&self, child: &mut Child, must_close: impl Future<Output = ()>) {
        tokio::select! {
            result = self.collect_output() => {
                if let Err(error) = result {
                    tracing::error!("could not read from a terminal: {error}");
                }
            }
            _ = child.wait() => self.collect_rest(),
            () = self.close.notified() => {}
            () = must_close => {}
        }

        self.output().end();
    }

    async fn collect_output(&self) -> io::Result<()> {
        let mut buffer = vec![0; READ_BYTES];

        loop {
            while self.output().is_viewer_behind() {
                self.room.notified().await;
            }
            let length = self.pty.read(&mut buffer).await?;
            self.output().append(&buffer[..length]);
        }
    }

    fn collect_rest(&self) {
        let mut buffer = vec![0; READ_BYTES];

        loop {
            let length = self.pty.read_now(&mut buffer);
            if length == 0 {
                return;
            }
            self.output().append(&buffer[..length]);
        }
    }

    fn output(&self) -> MutexGuard<'_, Output> {
        self.output.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// A page that is connected to a shell. Dropping it starts the time to come back.
pub struct Connection {
    shell: Arc<Shell>,
    number: u64,
    wake: Arc<Notify>,
    pub replay_bytes: usize,
}

impl Connection {
    pub fn new(shell: Arc<Shell>, size: TerminalSize) -> io::Result<Self> {
        shell.pty.resize(size)?;
        let viewer = shell.output().connect();

        Ok(Self {
            shell,
            number: viewer.number,
            wake: viewer.wake,
            replay_bytes: viewer.replay_bytes,
        })
    }

    /// Waits for output. `Next::Wait` is never returned.
    pub async fn next(&self) -> Next {
        loop {
            let next = self.shell.output().next(self.number);
            if next != Next::Wait {
                self.shell.room.notify_one();
                return next;
            }
            self.wake.notified().await;
        }
    }

    /// Waits until another page has the terminal.
    pub async fn taken(&self) {
        while self.shell.output().is_viewer(self.number) {
            self.wake.notified().await;
        }
    }
}

impl Drop for Connection {
    fn drop(&mut self) {
        self.shell.output().disconnect(self.number);
        self.shell.room.notify_one();
    }
}
