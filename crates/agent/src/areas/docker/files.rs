//! Reads the files of a stack. Their folder may belong to another user, who must not be
//! able to make the agent read or replace a file elsewhere by putting a link there.

use std::{
    fs::{self, OpenOptions},
    io::{self, Read},
    os::{fd::AsRawFd, unix::fs::OpenOptionsExt},
    path::{Component, Path, PathBuf},
};

use homepanel_protocol::AgentError;
use nix::libc;

pub const MAX_FILE_BYTES: usize = 128 * 1024;
const VARIABLES_FILE: &str = ".env";

/// Turns what the user typed into the real path of a compose file.
pub fn find_compose_file(typed: &str) -> Result<PathBuf, AgentError> {
    let path = absolute(typed)?;
    let real_path = fs::canonicalize(&path).map_err(|error| unusable(&path, &error))?;
    let is_yaml = real_path
        .extension()
        .is_some_and(|extension| extension == "yml" || extension == "yaml");
    if !is_yaml {
        return Err(AgentError::InvalidInput(format!(
            "{} is not a compose file. Its name must end with .yaml or .yml.",
            real_path.display()
        )));
    }

    Ok(real_path)
}

pub fn absolute(typed: &str) -> Result<PathBuf, AgentError> {
    let path = PathBuf::from(typed.trim());
    let is_plain = path
        .components()
        .all(|part| matches!(part, Component::RootDir | Component::Normal(_)));
    if !path.is_absolute() || !is_plain || typed.contains(char::is_control) {
        return Err(AgentError::InvalidInput(
            "Give the full path, starting with / and without \"..\".".to_owned(),
        ));
    }

    Ok(path)
}

/// `path` must be a real path that was checked before. Refuses it if a link has taken
/// its place, or that of a folder above it.
pub fn read(path: &Path) -> Result<String, AgentError> {
    let mut file = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)
        .map_err(|error| unusable(path, &error))?;
    let opened = fs::read_link(format!("/proc/self/fd/{}", file.as_raw_fd()))
        .map_err(|error| unusable(path, &error))?;
    let metadata = file.metadata().map_err(|error| unusable(path, &error))?;
    if opened != path || !metadata.is_file() {
        return Err(AgentError::InvalidInput(format!(
            "{} is a link or not a regular file, so it was not used.",
            path.display()
        )));
    }

    let mut contents = Vec::new();
    file.by_ref()
        .take(MAX_FILE_BYTES as u64 + 1)
        .read_to_end(&mut contents)
        .map_err(|error| unusable(path, &error))?;
    check_size(path, contents.len())?;

    String::from_utf8(contents)
        .map_err(|_| AgentError::InvalidInput(format!("{} is not a text file.", path.display())))
}

pub fn read_if_exists(path: &Path) -> Result<Option<String>, AgentError> {
    match fs::symlink_metadata(path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        _ => read(path).map(Some),
    }
}

pub fn check_size(path: &Path, length: usize) -> Result<(), AgentError> {
    if length <= MAX_FILE_BYTES {
        return Ok(());
    }

    Err(AgentError::InvalidInput(format!(
        "{} is larger than {} kB.",
        path.display(),
        MAX_FILE_BYTES / 1024
    )))
}

pub fn folder_of(compose_file: &Path) -> &Path {
    compose_file.parent().unwrap_or(Path::new("/"))
}

pub fn variables_file(compose_file: &Path) -> PathBuf {
    folder_of(compose_file).join(VARIABLES_FILE)
}

fn unusable(path: &Path, error: &io::Error) -> AgentError {
    let mut reason = format!("cannot be read: {error}");
    if error.kind() == io::ErrorKind::NotFound {
        reason = "does not exist".to_owned();
    } else if error.raw_os_error() == Some(libc::ELOOP) {
        reason = "is a link, so it was not used".to_owned();
    }

    AgentError::InvalidInput(format!("{} {reason}.", path.display()))
}
