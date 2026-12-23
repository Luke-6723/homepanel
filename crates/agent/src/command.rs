use std::{
    fs::File,
    io::{Read, Seek, SeekFrom, Write},
    process::{Command, ExitStatus, Stdio},
    thread,
    time::{Duration, Instant},
};

const POLL_INTERVAL: Duration = Duration::from_millis(20);
/// What an empty pipe always holds, so that writing it cannot block.
const MAX_INPUT_BYTES: usize = 4096;

/// Runs a program without a shell and returns what it printed. The error is the
/// tool's own message. Arguments from the user must be checked by the caller, above
/// all that they cannot start with a dash.
pub fn run(program: &str, arguments: &[&str], timeout: Duration) -> Result<String, String> {
    run_from(Stdio::null(), program, arguments, timeout)
}

/// `run` for a program that reads a password or a key, which must not be in its
/// arguments because every user can see those. The input only ever lives in memory.
pub fn run_with_input(
    program: &str,
    arguments: &[&str],
    input: &[u8],
    timeout: Duration,
) -> Result<String, String> {
    let describe = |error: std::io::Error| format!("{program}: {error}");
    let (reader, mut writer) = std::io::pipe().map_err(describe)?;
    if input.len() > MAX_INPUT_BYTES {
        return Err(format!("The input for {program} is too long."));
    }
    writer.write_all(input).map_err(describe)?;
    drop(writer);

    run_from(Stdio::from(reader), program, arguments, timeout)
}

/// The variable with which systemd tells the agent where to report. Only the agent itself may
/// report there, and systemd logs a warning about every other program that does.
pub const NOTIFY_SOCKET: &str = "NOTIFY_SOCKET";

/// `run` for a program that checks something and fails when it finds a problem. Returns
/// everything it printed, errors last, whether it failed or not.
pub fn run_check(program: &str, arguments: &[&str], timeout: Duration) -> Result<String, String> {
    let finished = finish(Stdio::null(), program, arguments, timeout)?;

    Ok(format!("{}\n{}", finished.printed, finished.errors))
}

struct Finished {
    status: ExitStatus,
    printed: String,
    errors: String,
}

fn run_from(
    input: Stdio,
    program: &str,
    arguments: &[&str],
    timeout: Duration,
) -> Result<String, String> {
    let finished = finish(input, program, arguments, timeout)?;
    if finished.status.success() {
        return Ok(finished.printed);
    }

    Err(failure_message(
        program,
        finished.status,
        &finished.errors,
        &finished.printed,
    ))
}

fn finish(
    input: Stdio,
    program: &str,
    arguments: &[&str],
    timeout: Duration,
) -> Result<Finished, String> {
    let describe = |error: std::io::Error| format!("{program}: {error}");
    let mut output = tempfile::tempfile().map_err(describe)?;
    let mut errors = tempfile::tempfile().map_err(describe)?;
    let mut child = Command::new(program)
        .args(arguments)
        .env("LC_ALL", "C.UTF-8")
        .env_remove(NOTIFY_SOCKET)
        .stdin(input)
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

    Ok(Finished {
        status,
        printed: read_all(&mut output).map_err(describe)?,
        errors: read_all(&mut errors).map_err(describe)?,
    })
}

fn read_all(file: &mut File) -> std::io::Result<String> {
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
