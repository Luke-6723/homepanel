//! Changes one share in the Samba registry with the same promise that `ConfigWriter`
//! gives for files: checked, backed up, applied and checked again, or put back.

use std::{
    fs::{self, DirBuilder},
    io::{self, Write},
    os::unix::fs::DirBuilderExt,
    path::{Path, PathBuf},
    sync::{Mutex, PoisonError},
    time::{SystemTime, UNIX_EPOCH},
};

use homepanel_protocol::{AgentError, ChangeStep};
use tempfile::NamedTempFile;

use super::smb_conf;
use crate::config_writer::difference;

const NAME: &str = "The Samba registry";

/// An error is the tool's own message.
pub trait RegistryTool: Send + Sync {
    /// The whole registry in the format of `smb.conf`.
    fn list(&self) -> Result<String, String>;
    fn check(&self, candidate: &Path) -> Result<(), String>;
    /// Replaces the share `name` with the one in `file`, or adds it.
    fn import(&self, file: &Path, name: &str) -> Result<(), String>;
    fn delete(&self, name: &str) -> Result<(), String>;
    /// Makes the running server use the change.
    fn reload(&self) -> Result<(), String>;
}

pub struct Registry {
    tool: Box<dyn RegistryTool>,
    backups: PathBuf,
    changing: Mutex<()>,
}

type StepFailure = (ChangeStep, String);

impl Registry {
    pub fn new(tool: Box<dyn RegistryTool>, backups: PathBuf) -> Self {
        Self {
            tool,
            backups,
            changing: Mutex::new(()),
        }
    }

    pub fn list(&self) -> Result<String, String> {
        self.tool.list()
    }

    /// `seen` is the whole registry as the user saw it. Without a `section` the share is
    /// removed.
    pub fn change(&self, seen: &str, name: &str, section: Option<&str>) -> Result<(), AgentError> {
        let _guard = self.changing.lock().unwrap_or_else(PoisonError::into_inner);
        let not_changed = |failure: StepFailure| change_failed(failure, None);

        if let Some(section) = section {
            let candidate = write_temporary(section)
                .map_err(failed_at(ChangeStep::Validate))
                .map_err(not_changed)?;
            self.tool
                .check(candidate.path())
                .map_err(|message| not_changed((ChangeStep::Validate, message)))?;
        }
        self.back_up(seen)
            .map_err(failed_at(ChangeStep::BackUp))
            .map_err(not_changed)?;
        self.refuse_if_changed(seen)?;

        self.apply(seen, name, section).map_err(|failure| {
            let restored = self.restore(seen, name);
            change_failed(failure, restored.err())
        })
    }

    fn refuse_if_changed(&self, seen: &str) -> Result<(), AgentError> {
        let current = self
            .tool
            .list()
            .map_err(|message| change_failed((ChangeStep::Write, message), None))?;
        if current == seen {
            return Ok(());
        }

        Err(AgentError::ChangedOutside {
            path: NAME.to_owned(),
            difference: difference(Some(seen.as_bytes()), Some(current.as_bytes())),
        })
    }

    fn apply(&self, seen: &str, name: &str, section: Option<&str>) -> Result<(), StepFailure> {
        self.put(name, section)
            .map_err(|message| (ChangeStep::Write, message))?;
        self.tool
            .reload()
            .map_err(|message| (ChangeStep::Apply, message))?;

        let current = self
            .tool
            .list()
            .map_err(|message| (ChangeStep::HealthCheck, message))?;
        check_result(seen, &current, name, section)
            .map_err(|message| (ChangeStep::HealthCheck, message))
    }

    fn put(&self, name: &str, section: Option<&str>) -> Result<(), String> {
        let Some(section) = section else {
            return self.tool.delete(name);
        };
        let file = write_temporary(section).map_err(|error| error.to_string())?;

        self.tool.import(file.path(), name)
    }

    /// Puts back only the one share, so that a change somebody made to another one in the
    /// meantime stays.
    fn restore(&self, seen: &str, name: &str) -> Result<(), String> {
        let original = smb_conf::section_text(seen, name);
        let current = self.tool.list()?;
        let is_there = smb_conf::section_text(&current, name).is_some();
        if original.is_some() || is_there {
            self.put(name, original.as_deref())?;
        }
        self.tool.reload()?;

        let restored = smb_conf::section_text(&self.tool.list()?, name);
        if same_lines(restored.as_deref(), original.as_deref()) {
            return Ok(());
        }
        Err(format!("The share {name} is not as it was."))
    }

    fn back_up(&self, contents: &str) -> io::Result<()> {
        DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(&self.backups)?;
        let nanoseconds = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(io::Error::other)?
            .as_nanos();
        let mut backup = NamedTempFile::new_in(&self.backups)?;
        backup.write_all(contents.as_bytes())?;
        backup.as_file().sync_all()?;
        backup.persist(self.backups.join(nanoseconds.to_string()))?;

        fs::File::open(&self.backups)?.sync_all()
    }
}

/// The wanted share must be there with its main settings, and every other one untouched.
fn check_result(
    seen: &str,
    current: &str,
    name: &str,
    section: Option<&str>,
) -> Result<(), String> {
    let now = smb_conf::section_text(current, name);
    if now.is_some() != section.is_some() {
        return Err(format!("Samba did not keep the change to {name}."));
    }
    if let Some(section) = section {
        let mut stored = smb_conf::read_share(current, name, &[]);
        let mut wanted = smb_conf::read_share(section, name, &[]);
        // Samba stores the main name of a setting that has several.
        stored.other.clear();
        wanted.other.clear();
        if stored != wanted {
            return Err(format!("Samba stored {name} differently."));
        }
    }

    for other in smb_conf::section_names(seen) {
        if smb_conf::is_same_name(&other, name) {
            continue;
        }
        let before = smb_conf::section_text(seen, &other);
        let after = smb_conf::section_text(current, &other);
        if !same_lines(before.as_deref(), after.as_deref()) {
            return Err(format!("The share {other} changed at the same time."));
        }
    }

    Ok(())
}

/// Ignores empty lines, because the last share in the list has fewer of them.
fn same_lines(first: Option<&str>, second: Option<&str>) -> bool {
    first.map(str::trim_end) == second.map(str::trim_end)
}

fn write_temporary(contents: &str) -> io::Result<NamedTempFile> {
    let mut file = NamedTempFile::new()?;
    file.write_all(contents.as_bytes())?;

    Ok(file)
}

fn failed_at(step: ChangeStep) -> impl Fn(io::Error) -> StepFailure {
    move |error| (step, error.to_string())
}

fn change_failed((step, message): StepFailure, restore_error: Option<String>) -> AgentError {
    AgentError::ChangeFailed {
        step,
        path: NAME.to_owned(),
        message,
        restore_error,
    }
}
