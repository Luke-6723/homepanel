#![allow(clippy::unwrap_used)]

use std::{
    cell::RefCell,
    fs::{self, Permissions},
    os::unix::fs::{MetadataExt, PermissionsExt, symlink},
    path::{Path, PathBuf},
    sync::Arc,
};

use homepanel_agent::{
    audit::{self, Actor},
    config_writer::{ConfigTarget, ConfigWriter, FileSnapshot},
    database::Database,
};
use homepanel_protocol::{AgentError, AuditAction, AuditEntry, AuditResult, ChangeStep};
use tempfile::TempDir;

struct Fixture {
    folder: TempDir,
    database: Arc<Database>,
    writer: ConfigWriter,
}

impl Fixture {
    fn new() -> Self {
        let folder = TempDir::new().unwrap();
        let database = Arc::new(Database::open(&folder.path().join("test.db")).unwrap());
        let writer = ConfigWriter::new(Arc::clone(&database), folder.path().join("backups"));

        Self {
            folder,
            database,
            writer,
        }
    }

    fn file(&self, contents: &str) -> PathBuf {
        let path = self.folder.path().join("service.conf");
        fs::write(&path, contents).unwrap();

        path
    }

    fn write(
        &self,
        snapshot: &FileSnapshot,
        contents: &str,
        target: &FakeService,
    ) -> Result<(), AgentError> {
        self.writer
            .write(&actor(), snapshot, contents.as_bytes(), target)
    }

    fn last_audit_entry(&self) -> AuditEntry {
        let page = audit::list(&self.database.lock(), None, 0).unwrap();

        page.entries[0].clone()
    }

    fn backups_of(&self, path: &Path) -> Vec<String> {
        let folder = self
            .folder
            .path()
            .join("backups")
            .join(path.strip_prefix("/").unwrap());
        let Ok(files) = fs::read_dir(folder) else {
            return Vec::new();
        };

        files
            .map(|file| fs::read_to_string(file.unwrap().path()).unwrap())
            .collect()
    }
}

/// A service that refuses the new contents at one step, and accepts the original
/// again unless it `stays_broken`. An `outside_edit` replaces the file at that step.
struct FakeService {
    config: PathBuf,
    failing_step: Option<ChangeStep>,
    stays_broken: bool,
    outside_edit: Option<(ChangeStep, &'static str)>,
    mode: Option<u32>,
    candidate: RefCell<String>,
    loaded: RefCell<Option<String>>,
}

impl FakeService {
    fn new(config: &Path, failing_step: Option<ChangeStep>) -> Self {
        Self {
            config: config.to_owned(),
            failing_step,
            stays_broken: false,
            outside_edit: None,
            mode: None,
            candidate: RefCell::default(),
            loaded: RefCell::default(),
        }
    }

    fn run(&self, step: ChangeStep) -> Result<(), String> {
        if let Some((edited_step, contents)) = self.outside_edit
            && edited_step == step
        {
            fs::write(&self.config, contents).unwrap();
        }
        let is_restored = step != ChangeStep::Validate
            && self.loaded.borrow().as_deref() != Some(self.candidate.borrow().as_str());
        if self.failing_step == Some(step) && (self.stays_broken || !is_restored) {
            return Err(format!("tool said no at {step:?}"));
        }

        Ok(())
    }
}

impl ConfigTarget for FakeService {
    fn validate(&self, candidate: &Path) -> Result<(), String> {
        *self.candidate.borrow_mut() = fs::read_to_string(candidate).unwrap();
        self.run(ChangeStep::Validate)
    }

    fn apply(&self) -> Result<(), String> {
        *self.loaded.borrow_mut() = fs::read_to_string(&self.config).ok();
        self.run(ChangeStep::Apply)
    }

    fn check_health(&self) -> Result<(), String> {
        self.run(ChangeStep::HealthCheck)
    }

    fn mode(&self) -> Option<u32> {
        self.mode
    }
}

fn actor() -> Actor {
    Actor {
        username: Some("alice".to_owned()),
        client_address: "192.0.2.1".to_owned(),
    }
}

#[test]
fn a_good_change_is_written_backed_up_and_recorded() {
    let fixture = Fixture::new();
    let path = fixture.file("old\n");
    fs::set_permissions(&path, Permissions::from_mode(0o640)).unwrap();
    let service = FakeService::new(&path, None);
    let snapshot = FileSnapshot::read(&path).unwrap();

    fixture.write(&snapshot, "new\n", &service).unwrap();

    assert_eq!(*service.candidate.borrow(), "new\n");
    assert_eq!(fs::read_to_string(&path).unwrap(), "new\n");
    assert_eq!(fs::metadata(&path).unwrap().mode() & 0o777, 0o640);
    assert_eq!(fixture.backups_of(&path), ["old\n"]);
    let entry = fixture.last_audit_entry();
    assert_eq!(entry.username.as_deref(), Some("alice"));
    assert_eq!(entry.action, AuditAction::ChangeFile);
    assert_eq!(entry.target, path.to_string_lossy());
    assert_eq!(entry.result, AuditResult::Succeeded);
}

#[test]
fn every_failing_step_leaves_the_original_in_use() {
    for step in [
        ChangeStep::Validate,
        ChangeStep::Apply,
        ChangeStep::HealthCheck,
    ] {
        let fixture = Fixture::new();
        let path = fixture.file("old\n");
        let service = FakeService::new(&path, Some(step));
        let snapshot = FileSnapshot::read(&path).unwrap();

        let error = fixture.write(&snapshot, "new\n", &service).unwrap_err();

        assert_eq!(
            error,
            AgentError::ChangeFailed {
                step,
                path: path.display().to_string(),
                message: format!("tool said no at {step:?}"),
                restore_error: None,
            }
        );
        assert_eq!(fs::read_to_string(&path).unwrap(), "old\n");
        if step != ChangeStep::Validate {
            assert_eq!(service.loaded.borrow().as_deref(), Some("old\n"));
        }
        assert_eq!(fixture.last_audit_entry().result, AuditResult::Failed);
    }
}

#[test]
fn a_file_that_cannot_be_backed_up_is_not_changed() {
    let fixture = Fixture::new();
    let path = fixture.file("old\n");
    fs::write(fixture.folder.path().join("backups"), "in the way").unwrap();
    let service = FakeService::new(&path, None);
    let snapshot = FileSnapshot::read(&path).unwrap();

    let error = fixture.write(&snapshot, "new\n", &service).unwrap_err();

    assert!(matches!(
        error,
        AgentError::ChangeFailed {
            step: ChangeStep::BackUp,
            ..
        }
    ));
    assert_eq!(fs::read_to_string(&path).unwrap(), "old\n");
    assert_eq!(*service.loaded.borrow(), None);
}

#[test]
fn a_change_made_elsewhere_stops_the_write_and_is_shown() {
    let fixture = Fixture::new();
    let path = fixture.file("shared = no\n");
    let service = FakeService::new(&path, None);
    let snapshot = FileSnapshot::read(&path).unwrap();
    fs::write(&path, "shared = yes\n").unwrap();

    let error = fixture.write(&snapshot, "new\n", &service).unwrap_err();

    let AgentError::ChangedOutside { difference, .. } = error else {
        panic!("expected a conflict, got {error:?}");
    };
    assert!(difference.contains("-shared = no"));
    assert!(difference.contains("+shared = yes"));
    assert_eq!(fs::read_to_string(&path).unwrap(), "shared = yes\n");
}

#[test]
fn a_new_file_is_removed_again_when_it_fails() {
    let fixture = Fixture::new();
    let path = fixture.folder.path().join("new.conf");
    let service = FakeService::new(&path, Some(ChangeStep::HealthCheck));
    let snapshot = FileSnapshot::read(&path).unwrap();
    assert!(snapshot.contents().is_none());

    fixture.write(&snapshot, "new\n", &service).unwrap_err();

    assert!(!path.exists());
}

#[test]
fn a_link_is_kept_and_its_target_changed() {
    let fixture = Fixture::new();
    let path = fixture.file("old\n");
    let link = fixture.folder.path().join("link.conf");
    symlink(&path, &link).unwrap();
    let service = FakeService::new(&path, None);
    let snapshot = FileSnapshot::read(&link).unwrap();

    fixture.write(&snapshot, "new\n", &service).unwrap();

    assert!(fs::symlink_metadata(&link).unwrap().is_symlink());
    assert_eq!(fs::read_to_string(&path).unwrap(), "new\n");
}

#[test]
fn file_contents_never_reach_the_audit_log() {
    let fixture = Fixture::new();
    let path = fixture.file("password = one\n");
    let service = FakeService::new(&path, None);
    let snapshot = FileSnapshot::read(&path).unwrap();
    fs::write(&path, "password = two\n").unwrap();

    fixture
        .write(&snapshot, "password = three\n", &service)
        .unwrap_err();

    assert!(!fixture.last_audit_entry().detail.contains("password"));
}

#[test]
fn an_edit_made_during_validation_stops_the_write() {
    let fixture = Fixture::new();
    let path = fixture.file("old\n");
    let mut service = FakeService::new(&path, None);
    service.outside_edit = Some((ChangeStep::Validate, "theirs\n"));
    let snapshot = FileSnapshot::read(&path).unwrap();

    let error = fixture.write(&snapshot, "new\n", &service).unwrap_err();

    assert!(matches!(error, AgentError::ChangedOutside { .. }));
    assert_eq!(fs::read_to_string(&path).unwrap(), "theirs\n");
}

#[test]
fn a_restore_does_not_overwrite_an_edit_made_meanwhile() {
    let fixture = Fixture::new();
    let path = fixture.file("old\n");
    let mut service = FakeService::new(&path, Some(ChangeStep::Apply));
    service.outside_edit = Some((ChangeStep::Apply, "theirs\n"));
    let snapshot = FileSnapshot::read(&path).unwrap();

    let error = fixture.write(&snapshot, "new\n", &service).unwrap_err();

    let AgentError::ChangeFailed { restore_error, .. } = error else {
        panic!("expected a failed change, got {error:?}");
    };
    assert!(restore_error.unwrap().contains("changed outside homepanel"));
    assert_eq!(fs::read_to_string(&path).unwrap(), "theirs\n");
    assert_eq!(fixture.backups_of(&path), ["old\n"]);
}

#[test]
fn a_service_that_stays_broken_after_the_restore_is_reported() {
    let fixture = Fixture::new();
    let path = fixture.file("old\n");
    let mut service = FakeService::new(&path, Some(ChangeStep::HealthCheck));
    service.stays_broken = true;
    let snapshot = FileSnapshot::read(&path).unwrap();

    let error = fixture.write(&snapshot, "new\n", &service).unwrap_err();

    let AgentError::ChangeFailed { restore_error, .. } = error else {
        panic!("expected a failed change, got {error:?}");
    };
    assert_eq!(restore_error.unwrap(), "tool said no at HealthCheck");
    assert_eq!(fs::read_to_string(&path).unwrap(), "old\n");
}

#[test]
fn a_folder_that_does_not_exist_fails_at_the_write_step() {
    let fixture = Fixture::new();
    let path = fixture.folder.path().join("missing/new.conf");
    let snapshot = FileSnapshot::read(&path).unwrap();

    let error = fixture
        .write(&snapshot, "new\n", &FakeService::new(&path, None))
        .unwrap_err();

    assert!(matches!(
        error,
        AgentError::ChangeFailed {
            step: ChangeStep::Write,
            restore_error: None,
            ..
        }
    ));
}

#[test]
fn a_change_that_cannot_be_recorded_is_reported() {
    let fixture = Fixture::new();
    let path = fixture.file("old\n");
    let snapshot = FileSnapshot::read(&path).unwrap();
    fixture
        .database
        .lock()
        .execute_batch("DROP TABLE audit")
        .unwrap();

    let error = fixture
        .write(&snapshot, "new\n", &FakeService::new(&path, None))
        .unwrap_err();

    assert!(matches!(error, AgentError::NotRecorded { .. }));
    assert_eq!(fs::read_to_string(&path).unwrap(), "new\n");
}

#[test]
fn a_file_with_secrets_can_get_stricter_permissions() {
    let fixture = Fixture::new();
    let path = fixture.file("old\n");
    fs::set_permissions(&path, Permissions::from_mode(0o644)).unwrap();
    let mut service = FakeService::new(&path, None);
    service.mode = Some(0o600);
    let snapshot = FileSnapshot::read(&path).unwrap();

    fixture.write(&snapshot, "new\n", &service).unwrap();

    assert_eq!(fs::metadata(&path).unwrap().mode() & 0o777, 0o600);
}

#[test]
fn a_change_made_since_the_browser_read_the_file_stops_the_write() {
    let fixture = Fixture::new();
    let path = fixture.file("theirs\n");
    let service = FakeService::new(&path, None);
    let snapshot = FileSnapshot::seen_by_browser(path.clone(), Some(b"old\n".to_vec()));

    let error = fixture.write(&snapshot, "new\n", &service).unwrap_err();

    assert!(matches!(error, AgentError::ChangedOutside { .. }));
    assert_eq!(fs::read_to_string(&path).unwrap(), "theirs\n");
}
