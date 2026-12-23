//! Tells systemd that the fan loop still runs. When this stops, systemd ends the agent,
//! and `ExecStopPost=` gives the fan back to the firmware.

use std::{env, os::unix::net::UnixDatagram};

use crate::command::NOTIFY_SOCKET;

pub struct Watchdog {
    socket: Option<(UnixDatagram, String)>,
}

impl Watchdog {
    /// Does nothing outside systemd, or when the unit has no `WatchdogSec=`.
    pub fn from_environment() -> Self {
        let Ok(path) = env::var(NOTIFY_SOCKET) else {
            return Self { socket: None };
        };
        if env::var_os("WATCHDOG_USEC").is_none() {
            return Self { socket: None };
        }

        match UnixDatagram::unbound() {
            Ok(socket) => Self {
                socket: Some((socket, path)),
            },
            Err(error) => {
                tracing::error!("could not open the watchdog socket: {error}");
                Self { socket: None }
            }
        }
    }

    pub fn report(&self) {
        let Some((socket, path)) = &self.socket else {
            return;
        };
        if let Err(error) = socket.send_to(b"WATCHDOG=1", path) {
            tracing::warn!("could not report to systemd: {error}");
        }
    }
}
