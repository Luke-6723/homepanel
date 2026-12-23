use std::{
    io::{Read, Seek, SeekFrom},
    process::{Command, ExitStatus, Stdio},
    thread,
    time::{Duration, Instant},
};

const POLL_INTERVAL: Duration = Duration::from_millis(20);

/// Runs a program without a shell and returns what it printed. The error is the
/// tool's own message. Arguments from the user must be checked by the caller, above
/// all that they cannot start with a dash.
pub fn run(program: &str, arguments: &[&str], timeout: Duration) -> Result<String, String> {
    let describe = |error: std::io::Error| format!("{program}: {error}");
    let mut output = tempfile::tempfile().map_err(describe)?;
    let mut errors = tempfile::tempfile().map_err(describe)?;
    let mut child = Command::new(program)
        .args(arguments)
        .env("LC_ALL", "C.UTF-8")
        .stdin(Stdio::null())
        .stdout(output.try_clone().map_err(describe)?)
        .stderr(errors.try_clone().map_err(describe)?)
        .spawn()
        .map_err(describe)?;

    let started = Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait().map_err(describe)? {
            break status;
        }
        if started.elapsed() > timeout {
            child.kill().map_err(describe)?;
            child.wait().map_err(describe)?;
            return Err(format!(
                "{program} did not finish within {} seconds.",
                timeout.as_secs()
            ));
        }
        thread::sleep(POLL_INTERVAL);
    };

    let printed = read_all(&mut output).map_err(describe)?;
    if status.success() {
        return Ok(printed);
    }
    let message = read_all(&mut errors).map_err(describe)?;

    Err(failure_message(program, status, &message, &printed))
}

fn read_all(file: &mut std::fs::File) -> std::io::Result<String> {
    let mut bytes = Vec::new();
    file.seek(SeekFrom::Start(0))?;
    file.read_to_end(&mut bytes)?;

    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

fn failure_message(program: &str, status: ExitStatus, errors: &str, printed: &str) -> String {
    for text in [errors, printed] {
        if !text.trim().is_empty() {
            return text.trim().to_owned();
        }
    }

    format!("{program} failed ({status}).")
}
