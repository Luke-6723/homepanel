//! The only way homepanel changes a system file: validate, back up, replace,
//! apply and health-check, putting the original back if any step fails.

use std::{
    fs::{self, DirBuilder, File, Metadata, Permissions},
    io::{self, Write},
    os::unix::fs::{DirBuilderExt, MetadataExt, PermissionsExt, fchown},
    path::{Path, PathBuf},
    sync::{Arc, Mutex, PoisonError},
    time::{SystemTime, UNIX_EPOCH},
};

use homepanel_protocol::{AgentError, AuditAction, AuditResult, ChangeStep};
use similar::TextDiff;
use tempfile::NamedTempFile;

use crate::{
    audit::{self, Actor, NewEntry},
    database::Database,
    service::unix_time,
};

const NEW_FILE_MODE: u32 = 0o644;
/// Hidden, so that a service reading every file in a folder skips the candidate.
const CANDIDATE_PREFIX: &str = ".homepanel-";

/// A file as it was when the user started editing it.
#[derive(Clone, Debug)]
pub struct FileSnapshot {
    path: PathBuf,
    contents: Option<Vec<u8>>,
}

impl FileSnapshot {
    /// Follows links, so that a change replaces the real file and keeps the link.
    pub fn read(path: &Path) -> io::Result<Self> {
        let path = match fs::canonicalize(path) {
            Ok(real_path) => real_path,
            Err(error) if error.kind() == io::ErrorKind::NotFound => path.to_owned(),
            Err(error) => return Err(error),
        };
        let contents = read_if_exists(&path)?;

        Ok(Self { path, contents })
    }

    /// The file as the browser got it earlier, so that a change made since then stops
    /// the write. `path` must be the real path, without links.
    pub fn seen_by_browser(path: PathBuf, contents: Option<Vec<u8>>) -> Self {
        Self { path, contents }
    }

    pub fn contents(&self) -> Option<&[u8]> {
        self.contents.as_deref()
    }
}

/// What the software that owns a file needs around a change. An error is the
/// tool's own message.
pub trait ConfigTarget {
    fn validate(&self, candidate: &Path) -> Result<(), String>;
    fn apply(&self) -> Result<(), String>;
    fn check_health(&self) -> Result<(), String>;

    /// Permissions for the new version, for example 0o600 when it holds secrets. The
    /// default keeps those of the original.
    fn mode(&self) -> Option<u32> {
        None
    }
}

pub struct ConfigWriter {
    database: Arc<Database>,
    backup_directory: PathBuf,
    writing: Mutex<()>,
}

struct StepFailure {
    step: ChangeStep,
    message: String,
}

fn failed_at(step: ChangeStep) -> impl Fn(io::Error) -> StepFailure {
    move |error| StepFailure {
        step,
        message: error.to_string(),
    }
}

impl ConfigWriter {
    pub fn new(database: Arc<Database>, backup_directory: PathBuf) -> Self {
        Self {
            database,
            backup_directory,
            writing: Mutex::new(()),
        }
    }

    /// Replaces the file in `snapshot` with `new_contents` and records the outcome
    /// in the audit log.
    pub fn write(
        &self,
        actor: &Actor,
        snapshot: &FileSnapshot,
        new_contents: &[u8],
        target: &dyn ConfigTarget,
    ) -> Result<(), AgentError> {
        let _guard = self.writing.lock().unwrap_or_else(PoisonError::into_inner);

        let outcome = self.change(snapshot, new_contents, target);
        let is_recorded = self.record(actor, &snapshot.path, &outcome);
        if outcome.is_ok() && !is_recorded {
            return Err(AgentError::NotRecorded {
                path: snapshot.path.display().to_string(),
            });
        }

        outcome
    }

    fn change(
        &self,
        snapshot: &FileSnapshot,
        new_contents: &[u8],
        target: &dyn ConfigTarget,
    ) -> Result<(), AgentError> {
        let path = &snapshot.path;
        let not_replaced = |failure: StepFailure| change_failed(path, failure, None);

        refuse_if_changed(snapshot)?;
        let metadata = snapshot
            .contents
            .is_some()
            .then(|| fs::metadata(path))
            .transpose()
            .map_err(failed_at(ChangeStep::Write))
            .map_err(not_replaced)?;
        let candidate = write_candidate(path, new_contents, metadata.as_ref(), target.mode())
            .map_err(failed_at(ChangeStep::Write))
            .map_err(not_replaced)?;

        target.validate(candidate.path()).map_err(|message| {
            not_replaced(StepFailure {
                step: ChangeStep::Validate,
                message,
            })
        })?;
        self.back_up(snapshot)
            .map_err(failed_at(ChangeStep::BackUp))
            .map_err(not_replaced)?;
        refuse_if_changed(snapshot)?;

        put_in_place(snapshot, candidate)
            .map_err(failed_at(ChangeStep::Write))
            .map_err(not_replaced)?;
        activate(target).map_err(|failure| {
            let restored = restore(snapshot, new_contents, metadata.as_ref(), target);
            change_failed(path, failure, restored.err())
        })
    }

    fn back_up(&self, snapshot: &FileSnapshot) -> io::Result<()> {
        let Some(contents) = &snapshot.contents else {
            return Ok(());
        };
        let relative_path = snapshot
            .path
            .strip_prefix("/")
            .map_err(|_| io::Error::other("the path is not absolute"))?;
        let directory = self.backup_directory.join(relative_path);
        DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(&directory)?;

        let nanoseconds = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(io::Error::other)?
            .as_nanos();
        let mut backup = NamedTempFile::new_in(&directory)?;
        backup.write_all(contents)?;
        backup.as_file().sync_all()?;
        backup.persist(directory.join(nanoseconds.to_string()))?;

        File::open(&directory)?.sync_all()
    }

    fn record(&self, actor: &Actor, path: &Path, outcome: &Result<(), AgentError>) -> bool {
        let (result, detail) = match outcome {
            Ok(()) => (AuditResult::Succeeded, String::new()),
            Err(error) => (AuditResult::Failed, describe(error)),
        };
        let entry = NewEntry {
            at: unix_time(),
            actor,
            action: AuditAction::ChangeFile,
            target: &path.to_string_lossy(),
            result,
            detail: &detail,
        };

        if let Err(error) = audit::record(&self.database.lock(), &entry) {
            tracing::error!("could not record a change to {}: {error}", path.display());
            return false;
        }

        true
    }
}

/// Leaves out the tool's message and the difference, which can quote a secret
/// from the file.
fn describe(error: &AgentError) -> String {
    match error {
        AgentError::ChangedOutside { .. } => "The file was changed outside homepanel".to_owned(),
        AgentError::ChangeFailed {
            step,
            restore_error: None,
            ..
        } => format!("Failed at step {step:?}, original kept"),
        AgentError::ChangeFailed { step, .. } => {
            format!("Failed at step {step:?}, and the original could not be fully restored")
        }
        _ => "Failed".to_owned(),
    }
}

fn change_failed(path: &Path, failure: StepFailure, restore_error: Option<String>) -> AgentError {
    AgentError::ChangeFailed {
        step: failure.step,
        path: path.display().to_string(),
        message: failure.message,
        restore_error,
    }
}

fn refuse_if_changed(snapshot: &FileSnapshot) -> Result<(), AgentError> {
    let current = read_if_exists(&snapshot.path)
        .map_err(failed_at(ChangeStep::Write))
        .map_err(|failure| change_failed(&snapshot.path, failure, None))?;
    if current == snapshot.contents {
        return Ok(());
    }

    Err(AgentError::ChangedOutside {
        path: snapshot.path.display().to_string(),
        difference: difference(snapshot.contents(), current.as_deref()),
    })
}

pub fn difference(before: Option<&[u8]>, after: Option<&[u8]>) -> String {
    let before = String::from_utf8_lossy(before.unwrap_or_default());
    let after = String::from_utf8_lossy(after.unwrap_or_default());

    TextDiff::from_lines(before.as_ref(), after.as_ref())
        .unified_diff()
        .header("when you opened it", "now")
        .to_string()
}

/// The candidate sits beside the original, because a rename is only atomic
/// within one filesystem.
fn write_candidate(
    path: &Path,
    contents: &[u8],
    original: Option<&Metadata>,
    wanted_mode: Option<u32>,
) -> io::Result<NamedTempFile> {
    let directory = path
        .parent()
        .ok_or_else(|| io::Error::other("the path has no parent folder"))?;
    let mut candidate = NamedTempFile::with_prefix_in(CANDIDATE_PREFIX, directory)?;
    candidate.write_all(contents)?;

    let file = candidate.as_file();
    let mut mode = NEW_FILE_MODE;
    if let Some(metadata) = original {
        fchown(file, Some(metadata.uid()), Some(metadata.gid()))?;
        mode = metadata.mode() & 0o7777;
    }
    file.set_permissions(Permissions::from_mode(wanted_mode.unwrap_or(mode)))?;
    file.sync_all()?;

    Ok(candidate)
}

/// A new file must not replace one that somebody else created in the meantime.
fn put_in_place(snapshot: &FileSnapshot, candidate: NamedTempFile) -> io::Result<()> {
    if snapshot.contents.is_some() {
        return replace(&snapshot.path, candidate);
    }
    candidate.persist_noclobber(&snapshot.path)?;

    sync_parent(&snapshot.path)
}

fn replace(path: &Path, candidate: NamedTempFile) -> io::Result<()> {
    candidate.persist(path)?;

    sync_parent(path)
}

fn activate(target: &dyn ConfigTarget) -> Result<(), StepFailure> {
    target.apply().map_err(|message| StepFailure {
        step: ChangeStep::Apply,
        message,
    })?;

    target.check_health().map_err(|message| StepFailure {
        step: ChangeStep::HealthCheck,
        message,
    })
}

/// Puts the original back, applies it and checks that the service recovered. An edit
/// somebody made in the meantime is left alone, because no backup holds it.
fn restore(
    snapshot: &FileSnapshot,
    new_contents: &[u8],
    metadata: Option<&Metadata>,
    target: &dyn ConfigTarget,
) -> Result<(), String> {
    let current = read_if_exists(&snapshot.path).map_err(|error| error.to_string())?;
    if current.as_deref() != Some(new_contents) {
        return Err("The file was changed outside homepanel, so it was left as it is.".to_owned());
    }
    restore_file(snapshot, metadata).map_err(|error| error.to_string())?;

    activate(target).map_err(|failure| failure.message)
}

fn restore_file(snapshot: &FileSnapshot, metadata: Option<&Metadata>) -> io::Result<()> {
    let Some(contents) = &snapshot.contents else {
        fs::remove_file(&snapshot.path)?;
        return sync_parent(&snapshot.path);
    };
    let original = write_candidate(&snapshot.path, contents, metadata, None)?;

    replace(&snapshot.path, original)
}

fn sync_parent(path: &Path) -> io::Result<()> {
    let Some(directory) = path.parent() else {
        return Ok(());
    };

    File::open(directory)?.sync_all()
}

fn read_if_exists(path: &Path) -> io::Result<Option<Vec<u8>>> {
    match fs::read(path) {
        Ok(contents) => Ok(Some(contents)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}
