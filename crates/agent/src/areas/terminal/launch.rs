use std::{process::Stdio, time::Duration};

use homepanel_protocol::AgentError;
use nix::unistd::User;
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, BufReader},
    process::{Child, Command},
    time,
};

use crate::command::NOTIFY_SOCKET;

const START_TIMEOUT: Duration = Duration::from_secs(30);
const MAX_ERROR_BYTES: u64 = 4096;
/// What `systemd-run` prints once it has started the unit.
const STARTED: &str = "Running as unit";

pub fn unit_name(id: &str) -> String {
    format!("homepanel-terminal-{id}.service")
}

/// Starts the user's login shell on the terminal at `tty`, in a unit of its own, so that
/// none of the agent's limits apply to it. The `login` PAM service gives it a session as
/// on the server's own console. The returned process ends together with the shell.
///
/// The unit must not have the type `exec`: together with PAM, systemd then only reports
/// the start once the shell ends.
pub async fn start_login_shell(id: &str, username: &str, tty: &str) -> Result<Child, AgentError> {
    let user = find_user(username)?;
    let shell = user.shell.to_string_lossy().into_owned();
    if !user.shell.is_file() {
        return Err(failure(format!("The login shell {shell} does not exist.")));
    }
    let mut child = Command::new("systemd-run")
        .env_remove(NOTIFY_SOCKET)
        .args([
            "--wait",
            "--collect",
            "--expand-environment=no",
            "--property=PAMName=login",
            "--property=WorkingDirectory=-~",
            "--property=StandardInput=tty",
            "--property=StandardOutput=tty",
            "--property=StandardError=tty",
            "--property=SendSIGHUP=yes",
            "--property=IgnoreSIGPIPE=no",
            "--property=TimeoutStopSec=5s",
            "--setenv=TERM=xterm-256color",
            "--setenv=COLORTERM=truecolor",
        ])
        .arg(format!("--unit={}", unit_name(id)))
        .arg(format!("--uid={}", user.uid))
        .arg(format!("--description=homepanel terminal of {username}"))
        .arg(format!("--property=TTYPath={tty}"))
        .args(["--", &shell, "-l"])
        .env("LC_ALL", "C.UTF-8")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| failure(error.to_string()))?;

    time::timeout(START_TIMEOUT, wait_until_started(&mut child))
        .await
        .map_err(|_| failure("systemd did not start the shell in time.".to_owned()))??;

    Ok(child)
}

fn find_user(username: &str) -> Result<User, AgentError> {
    let user = User::from_name(username)
        .map_err(|error| failure(error.to_string()))?
        .ok_or_else(|| failure(format!("There is no user {username}.")))?;
    if user.uid.is_root() {
        return Err(AgentError::InvalidInput(
            "The terminal does not open as root. Sign in as another user.".to_owned(),
        ));
    }

    Ok(user)
}

async fn wait_until_started(child: &mut Child) -> Result<(), AgentError> {
    let Some(errors) = child.stderr.take() else {
        return Err(failure("systemd-run gave no output.".to_owned()));
    };
    let mut errors = BufReader::new(errors);
    let mut message = String::new();
    errors
        .read_line(&mut message)
        .await
        .map_err(|error| failure(error.to_string()))?;
    if message.starts_with(STARTED) {
        // Its later messages must not find a closed pipe.
        tokio::spawn(async move { tokio::io::copy(&mut errors, &mut tokio::io::sink()).await });
        return Ok(());
    }

    // The first line is the reason. A failure to read the rest changes nothing.
    let _ = errors
        .take(MAX_ERROR_BYTES)
        .read_to_string(&mut message)
        .await;

    Err(failure(message.trim().to_owned()))
}

fn failure(detail: String) -> AgentError {
    AgentError::ToolFailed {
        message: "The terminal could not be opened.".to_owned(),
        detail,
    }
}
