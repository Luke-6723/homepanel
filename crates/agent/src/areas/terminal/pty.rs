use std::{
    fs::{File, OpenOptions},
    io,
    os::{fd::OwnedFd, unix::fs::OpenOptionsExt},
};

use homepanel_protocol::areas::terminal::TerminalSize;
use nix::libc;
use rustix::{
    pty::{OpenptFlags, grantpt, openpt, ptsname, unlockpt},
    termios::{Winsize, tcsetwinsize},
};
use tokio::io::unix::AsyncFd;

/// The agent's end of a pseudo-terminal. Closing it hangs up on the shell.
pub struct Pty {
    controller: AsyncFd<OwnedFd>,
    /// Held open, because reading fails while no program has the other end open.
    _shell_end: File,
    path: String,
}

#[allow(unsafe_code)]
fn watch_events(controller: OwnedFd) -> io::Result<AsyncFd<OwnedFd>> {
    // SAFETY: an `OwnedFd` is open and stays the same descriptor until it is dropped,
    // and the `AsyncFd` owns it until then.
    let registered = unsafe { AsyncFd::register(controller) };

    Ok(registered?)
}

impl Pty {
    /// Must be called inside the async runtime.
    pub fn open(size: TerminalSize) -> io::Result<Self> {
        let controller = openpt(OpenptFlags::RDWR | OpenptFlags::NOCTTY | OpenptFlags::CLOEXEC)?;
        grantpt(&controller)?;
        unlockpt(&controller)?;
        rustix::io::ioctl_fionbio(&controller, true)?;
        let path = ptsname(&controller, Vec::new())?
            .into_string()
            .map_err(io::Error::other)?;
        let shell_end = OpenOptions::new()
            .read(true)
            .write(true)
            .custom_flags(libc::O_NOCTTY)
            .open(&path)?;
        let pty = Self {
            controller: watch_events(controller)?,
            _shell_end: shell_end,
            path,
        };
        pty.resize(size)?;

        Ok(pty)
    }

    pub fn path(&self) -> &str {
        &self.path
    }

    pub fn resize(&self, size: TerminalSize) -> io::Result<()> {
        let size = Winsize {
            ws_row: size.rows.max(1),
            ws_col: size.columns.max(1),
            ws_xpixel: 0,
            ws_ypixel: 0,
        };

        Ok(tcsetwinsize(self.controller.get_ref(), size)?)
    }

    pub async fn read(&self, buffer: &mut [u8]) -> io::Result<usize> {
        loop {
            let mut ready = self.controller.readable().await?;
            if let Ok(result) =
                ready.try_io(|controller| Ok(rustix::io::read(controller.get_ref(), &mut *buffer)?))
            {
                return result;
            }
        }
    }

    /// Reads what is there already. An error also means that there is nothing left.
    pub fn read_now(&self, buffer: &mut [u8]) -> usize {
        rustix::io::read(self.controller.get_ref(), buffer).unwrap_or(0)
    }

    pub async fn write_all(&self, mut bytes: &[u8]) -> io::Result<()> {
        while !bytes.is_empty() {
            let mut ready = self.controller.writable().await?;
            if let Ok(written) =
                ready.try_io(|controller| Ok(rustix::io::write(controller.get_ref(), bytes)?))
            {
                bytes = &bytes[written?..];
            }
        }

        Ok(())
    }
}
