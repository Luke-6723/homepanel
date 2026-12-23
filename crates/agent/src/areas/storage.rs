pub mod devices;
pub mod findings;
pub mod fstab;
pub mod health;
pub mod inventory;
pub mod mergerfs;
mod prepare;

use std::{
    collections::HashMap,
    env, fs,
    path::{Component, Path, PathBuf},
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use homepanel_protocol::{
    AgentError,
    areas::storage::{
        Acknowledgement, Disk, Health, Location, Overview, Pool, PoolChange, Preparation,
        PreparationStep, PrepareDisk, Reading, Request, Response, StreamRequest,
    },
};
use rusqlite::params;

use self::{
    devices::{Device, Scope},
    findings::OverLimit,
    fstab::Entry,
    health::Answer,
    inventory::Inventory,
    mergerfs::{PoolTarget, Settings},
};
use super::{Context, Dependencies};
use crate::{
    audit::Actor,
    config_writer::{ConfigWriter, FileSnapshot},
    database::{Database, DatabaseError},
    problems::ProblemBoard,
    service::unix_time,
    settings,
    stream::{StreamChannel, StreamError},
    thresholds,
};

const AREA: &str = "storage";
const FSTAB: (&str, &str) = ("HOMEPANEL_FSTAB", "/etc/fstab");
const TEST_DISKS: &str = "HOMEPANEL_TEST_DISKS";
const OVER_LIMIT: &str = "storage.over_limit";
const MIGRATIONS: &[&str] = &["
    CREATE TABLE storage_readings (
        disk TEXT PRIMARY KEY,
        reading TEXT NOT NULL
    ) STRICT;

    CREATE TABLE storage_acknowledgements (
        fact TEXT NOT NULL,
        subject TEXT NOT NULL,
        amount INTEGER NOT NULL,
        PRIMARY KEY (fact, subject)
    ) STRICT;
"];

const CHECK_INTERVAL: Duration = Duration::from_secs(60);
const CHECKS_PER_HEALTH_CHECK: u32 = 10;
/// Asking a disk can keep it from going to sleep, so one that has done nothing since the
/// last time is left alone for this long.
const IDLE_READING_AGE: i64 = 6 * 60 * 60;

const NO_REDUNDANCY: &str = "no_redundancy";
const BAD_SECTORS: &str = "bad_sectors";

/// What the last question to a disk brought.
#[derive(Clone, Debug, Default)]
struct Known {
    reading: Option<Reading>,
    is_asleep: bool,
    activity: Option<u64>,
}

pub struct Storage {
    database: Arc<Database>,
    config_writer: Arc<ConfigWriter>,
    problems: Arc<ProblemBoard>,
    fstab: PathBuf,
    scope: Scope,
    known: Mutex<HashMap<String, Known>>,
    preparation: Mutex<Option<Preparation>>,
    over_limit: Mutex<OverLimit>,
    checking: Mutex<()>,
    has_checked: AtomicBool,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn internal(message: impl std::fmt::Display) -> AgentError {
    tracing::error!("storage: {message}");

    AgentError::Internal
}

impl Storage {
    pub fn new(dependencies: &Dependencies) -> Self {
        let mut scope = Scope::Disks;
        if env::var_os(TEST_DISKS).is_some() {
            scope = Scope::TestDisks;
        }
        let fstab = env::var_os(FSTAB.0).unwrap_or_else(|| FSTAB.1.into());

        Self::with(dependencies, scope, fstab.into())
    }

    pub fn with(dependencies: &Dependencies, scope: Scope, fstab: PathBuf) -> Self {
        let storage = Self {
            database: Arc::clone(&dependencies.database),
            config_writer: Arc::clone(&dependencies.config_writer),
            problems: Arc::clone(&dependencies.problems),
            fstab,
            scope,
            known: Mutex::default(),
            preparation: Mutex::default(),
            over_limit: Mutex::default(),
            checking: Mutex::default(),
            has_checked: AtomicBool::new(false),
        };
        if let Err(error) = storage.load() {
            tracing::error!("could not load what is known about the disks: {error}");
        }

        storage
    }

    fn load(&self) -> Result<(), DatabaseError> {
        self.database.migrate_area(AREA, MIGRATIONS)?;
        let connection = self.database.lock();

        *lock(&self.over_limit) = settings::read(&connection, OVER_LIMIT)?.unwrap_or_default();
        *lock(&self.known) = health::load_all(&connection)?
            .into_iter()
            .map(|(disk, reading)| {
                let known = Known {
                    reading: Some(reading),
                    ..Known::default()
                };
                (disk, known)
            })
            .collect();

        Ok(())
    }

    /// Starts background work. Called once, inside the async runtime.
    pub fn start(self: &Arc<Self>) {
        let storage = Arc::clone(self);

        tokio::spawn(async move {
            let mut interval = tokio::time::interval(CHECK_INTERVAL);
            let mut checks_left = 0;
            loop {
                interval.tick().await;
                let is_health_check = checks_left == 0;
                if is_health_check {
                    checks_left = CHECKS_PER_HEALTH_CHECK;
                }
                checks_left -= 1;
                let storage = Arc::clone(&storage);
                let check = move || storage.check(is_health_check);
                if let Err(error) = tokio::task::spawn_blocking(check).await {
                    tracing::error!("a storage check stopped: {error}");
                }
            }
        });
    }

    fn check(&self, is_health_check: bool) {
        if is_health_check && let Err(message) = self.ask_disks(false) {
            tracing::error!("could not check the disks: {message}");
            return;
        }
        self.has_checked.store(true, Ordering::Relaxed);
        self.publish();
    }

    /// Problems are published only after the first check, because a list that is not
    /// complete would end the missing ones.
    fn publish(&self) {
        if !self.has_checked.load(Ordering::Relaxed) {
            return;
        }
        if let Err(error) = self.try_publish() {
            tracing::error!("could not look for storage problems: {error:?}");
        }
    }

    fn try_publish(&self) -> Result<(), AgentError> {
        let overview = self.overview()?;
        let mut over_limit = lock(&self.over_limit);
        let before = over_limit.clone();
        let limits = thresholds::load(&self.database.lock()).map_err(internal)?;
        let problems = findings::find(&overview, limits, &mut over_limit);
        if *over_limit != before {
            settings::write(&self.database.lock(), OVER_LIMIT, &*over_limit).map_err(internal)?;
        }
        self.problems.publish(AREA, problems);

        Ok(())
    }

    /// Asks every disk that is awake for its health. Unless `is_forced`, disks that have
    /// been idle are left alone, so that they can go to sleep.
    fn ask_disks(&self, is_forced: bool) -> Result<(), String> {
        let _guard = lock(&self.checking);
        if !health::is_available() {
            return Ok(());
        }

        for disk in devices::read(self.scope)? {
            let before = lock(&self.known)
                .get(disk.identity())
                .cloned()
                .unwrap_or_default();
            let activity = health::activity(&disk.name);
            if !is_forced && is_idle(&before, activity) {
                continue;
            }
            self.ask_disk(&disk, before, activity);
        }

        Ok(())
    }

    fn ask_disk(&self, disk: &Device, before: Known, activity: Option<u64>) {
        let mut known = Known { activity, ..before };
        match health::ask(&disk.path, unix_time()) {
            Answer::Asleep => known.is_asleep = true,
            Answer::Read(reading) => {
                if let Err(error) = health::save(&self.database.lock(), disk.identity(), &reading) {
                    tracing::error!("could not keep the health of {}: {error}", disk.name);
                }
                known.is_asleep = false;
                known.reading = Some(reading);
            }
            Answer::Nothing => {
                tracing::warn!("{} did not report its health", disk.name);
                known.is_asleep = false;
            }
        }

        lock(&self.known).insert(disk.identity().to_owned(), known);
    }

    /// Runs on a thread that may block.
    pub fn handle(
        self: &Arc<Self>,
        context: &Context<'_>,
        request: Request,
    ) -> Result<Response, AgentError> {
        match request {
            Request::Overview => return self.overview().map(Response::Overview),
            Request::Locate { pool, path } => {
                return self.locate(&pool, &path).map(Response::Locations);
            }
            Request::CheckDisks => {
                self.ask_disks(true)
                    .map_err(|detail| AgentError::ToolFailed {
                        message: "The disks could not be listed.".to_owned(),
                        detail,
                    })?
            }
            Request::ChangePool { pool, change } => self.change_pool(context, &pool, &change)?,
            Request::AddMember { pool, path } => self.add_member(context, &pool, &path)?,
            Request::RemoveMember { pool, path } => self.remove_member(context, &pool, &path)?,
            Request::PrepareDisk(request) => self.start_preparing(context, &request)?,
            Request::Acknowledge(acknowledgement) => self.acknowledge(context, acknowledgement)?,
        }
        self.publish();

        Ok(Response::Done)
    }

    fn inventory(&self) -> Result<Inventory, AgentError> {
        Inventory::read(self.scope, &self.fstab).map_err(internal)
    }

    fn overview(&self) -> Result<Overview, AgentError> {
        let inventory = self.inventory()?;
        let acknowledged = self.acknowledged().map_err(internal)?;
        let amount = |fact: &str, subject: &str| {
            acknowledged
                .get(&(fact.to_owned(), subject.to_owned()))
                .copied()
        };

        let known = lock(&self.known).clone();
        let disks = inventory
            .devices
            .iter()
            .map(|disk| {
                let known = known.get(disk.identity()).cloned().unwrap_or_default();
                let seen = amount(BAD_SECTORS, disk.identity());
                to_disk(&inventory, disk, known, seen)
            })
            .collect();
        let mut pools = inventory.pools();
        for pool in &mut pools {
            pool.is_missing_redundancy_acknowledged =
                amount(NO_REDUNDANCY, &pool.mount_point).is_some();
        }

        Ok(Overview {
            disks,
            filesystems: inventory.filesystems(),
            pools,
            preparation: lock(&self.preparation).clone(),
            can_read_health: health::is_available(),
        })
    }

    fn acknowledged(&self) -> Result<HashMap<(String, String), i64>, DatabaseError> {
        let connection = self.database.lock();
        let mut statement =
            connection.prepare("SELECT fact, subject, amount FROM storage_acknowledgements")?;
        let rows = statement.query_map([], |row| Ok(((row.get(0)?, row.get(1)?), row.get(2)?)))?;

        Ok(rows.collect::<Result<_, _>>()?)
    }

    fn acknowledge(
        &self,
        context: &Context<'_>,
        acknowledgement: Acknowledgement,
    ) -> Result<(), AgentError> {
        let overview = self.overview()?;
        let (fact, subject, amount, is_acknowledged, about) = match acknowledgement {
            Acknowledgement::NoRedundancy {
                pool,
                is_acknowledged,
            } => {
                if !overview.pools.iter().any(|known| known.mount_point == pool) {
                    return Err(no_pool(&pool));
                }
                let about = format!("the missing redundancy of {pool}");
                (NO_REDUNDANCY, pool, 0, is_acknowledged, about)
            }
            Acknowledgement::BadSectors {
                disk,
                is_acknowledged,
            } => {
                let found = overview
                    .disks
                    .iter()
                    .find(|known| known.name == disk)
                    .ok_or_else(|| AgentError::NotFound(format!("There is no disk {disk}.")))?;
                let count = found
                    .health
                    .reading
                    .as_ref()
                    .map_or(0, findings::bad_sectors);
                let subject = found.serial.clone().unwrap_or_else(|| disk.clone());
                let about = format!("{count} bad sectors on {disk}");
                (BAD_SECTORS, subject, count, is_acknowledged, about)
            }
        };

        let outcome = self
            .save_acknowledgement(fact, &subject, amount, is_acknowledged)
            .map_err(internal);
        let mut phrase = format!("be reminded again of {about}");
        if is_acknowledged {
            phrase = format!("stop being reminded of {about}");
        }
        context.record(&phrase, &outcome);

        outcome
    }

    fn save_acknowledgement(
        &self,
        fact: &str,
        subject: &str,
        amount: u64,
        is_acknowledged: bool,
    ) -> Result<(), DatabaseError> {
        let connection = self.database.lock();
        connection.execute(
            "DELETE FROM storage_acknowledgements WHERE fact = ?1 AND subject = ?2",
            params![fact, subject],
        )?;
        if is_acknowledged {
            connection.execute(
                "INSERT INTO storage_acknowledgements (fact, subject, amount) VALUES (?1, ?2, ?3)",
                params![fact, subject, i64::try_from(amount).unwrap_or(i64::MAX)],
            )?;
        }

        Ok(())
    }

    fn locate(&self, pool: &str, path: &str) -> Result<Vec<Location>, AgentError> {
        let inventory = self.inventory()?;
        let pool = inventory.pool(pool).ok_or_else(|| no_pool(pool))?;
        let inside = path_inside(Path::new(&pool.mount_point), path)?;
        let locations: Vec<_> = pool
            .members
            .iter()
            .filter(|member| member.is_mounted)
            .filter_map(|member| {
                let path = Path::new(&member.path).join(&inside);
                let metadata = fs::symlink_metadata(&path).ok()?;
                Some(Location {
                    member: member.path.clone(),
                    path: path.display().to_string(),
                    is_folder: metadata.is_dir(),
                    size: metadata.len(),
                })
            })
            .collect();
        if locations.is_empty() {
            return Err(AgentError::NotFound(format!(
                "No member of the pool holds {}.",
                inside.display()
            )));
        }

        Ok(locations)
    }

    fn read_fstab(&self) -> Result<(FileSnapshot, String), AgentError> {
        let snapshot = FileSnapshot::read(&self.fstab).map_err(internal)?;
        let text = std::str::from_utf8(snapshot.contents().unwrap_or_default())
            .map_err(|_| {
                AgentError::InvalidInput(format!(
                    "{} is not readable text, so homepanel does not change it.",
                    self.fstab.display()
                ))
            })?
            .to_owned();

        Ok((snapshot, text))
    }

    /// Changes one pool's line in fstab and the running pool with it.
    fn change_members(
        &self,
        actor: &Actor,
        mount_point: &str,
        edit: impl FnOnce(&str, &Entry, &Settings) -> String,
    ) -> Result<(), AgentError> {
        let (snapshot, text) = self.read_fstab()?;
        let before =
            Settings::read_running(mount_point).map_err(|detail| AgentError::ToolFailed {
                message: format!("The pool {mount_point} does not answer."),
                detail,
            })?;
        let entry = fstab::parse(&text)
            .into_iter()
            .find(|entry| entry.mount_point == mount_point && mergerfs::is_pool(&entry.kind))
            .ok_or_else(|| no_pool(mount_point))?;
        let changed = edit(&text, &entry, &before);
        let target = PoolTarget {
            fstab: self.fstab.clone(),
            mount_point: mount_point.to_owned(),
            before,
        };

        self.config_writer
            .write(actor, &snapshot, changed.as_bytes(), &target)
    }

    fn change_pool(
        &self,
        context: &Context<'_>,
        mount_point: &str,
        change: &PoolChange,
    ) -> Result<(), AgentError> {
        let inventory = self.inventory()?;
        let pool = changeable_pool(&inventory, mount_point)?;
        check_change(&pool, change)?;

        let outcome = self.change_members(context.actor, mount_point, |text, entry, _| {
            mergerfs::with_settings(
                text,
                entry,
                change.create_policy.as_deref(),
                change.minimum_free_bytes,
            )
        });
        context.record(
            &format!("change the settings of the pool {mount_point}"),
            &outcome,
        );

        outcome
    }

    fn add_member(
        &self,
        context: &Context<'_>,
        mount_point: &str,
        path: &str,
    ) -> Result<(), AgentError> {
        let inventory = self.inventory()?;
        changeable_pool(&inventory, mount_point)?;
        let is_allowed = inventory
            .filesystems()
            .iter()
            .any(|filesystem| filesystem.mount_point == path && filesystem.can_join_pool);
        if !is_allowed {
            return Err(AgentError::InvalidInput(format!(
                "{path} cannot join a pool. Choose a disk that is mounted at every start and is not in a pool yet."
            )));
        }

        let outcome = self.change_members(context.actor, mount_point, |text, entry, running| {
            mergerfs::with_member(text, entry, running, path)
        });
        context.record(&format!("add {path} to the pool {mount_point}"), &outcome);

        outcome
    }

    fn remove_member(
        &self,
        context: &Context<'_>,
        mount_point: &str,
        path: &str,
    ) -> Result<(), AgentError> {
        let inventory = self.inventory()?;
        let pool = changeable_pool(&inventory, mount_point)?;
        if !pool.members.iter().any(|member| member.path == path) {
            return Err(AgentError::NotFound(format!(
                "{path} is not a member of {mount_point}."
            )));
        }
        let has_other = pool
            .members
            .iter()
            .any(|member| member.path != path && member.is_mounted);
        if !has_other {
            return Err(AgentError::InvalidInput(
                "This is the last working member. A pool needs at least one.".to_owned(),
            ));
        }

        let outcome = self.change_members(context.actor, mount_point, |text, entry, running| {
            mergerfs::without_member(text, entry, running, path)
        });
        context.record(
            &format!("remove {path} from the pool {mount_point}"),
            &outcome,
        );

        outcome
    }

    /// Checks everything at once and then works in the background, because formatting can
    /// take longer than a browser waits.
    fn start_preparing(
        self: &Arc<Self>,
        context: &Context<'_>,
        request: &PrepareDisk,
    ) -> Result<(), AgentError> {
        let mut preparation = lock(&self.preparation);
        if preparation.as_ref().is_some_and(|last| !last.is_finished) {
            return Err(AgentError::InvalidInput(
                "Another disk is being prepared. Wait until it is done.".to_owned(),
            ));
        }
        let outcome = self.inventory().and_then(|inventory| {
            prepare::plan(
                &inventory,
                &request.disk,
                &request.typed_serial,
                &request.name,
                request.pool.as_deref(),
            )
        });
        let phrase = format!("erase and prepare the disk {}", request.disk);
        if outcome.is_err() {
            context.record(&phrase, &outcome);
        }
        let plan = outcome?;
        *preparation = Some(Preparation {
            disk: plan.disk.clone(),
            serial: plan.serial.clone(),
            mount_point: plan.mount_point.clone(),
            pool: plan.pool.clone(),
            step: PreparationStep::Check,
            is_finished: false,
            error: None,
        });
        drop(preparation);

        let storage = Arc::clone(self);
        let actor = context.actor.clone();
        let username = context.username.to_owned();
        let session_id = context.session_id;
        std::thread::spawn(move || {
            let context = Context {
                actor: &actor,
                username: &username,
                session_id,
                database: &storage.database,
            };
            storage.prepare(&context, &plan);
        });

        Ok(())
    }

    fn prepare(&self, context: &Context<'_>, plan: &prepare::Plan) {
        let update = |change: &dyn Fn(&mut Preparation)| {
            if let Some(preparation) = lock(&self.preparation).as_mut() {
                change(preparation);
            }
        };
        let outcome = prepare::run(self, context.actor, plan, |step| {
            update(&|preparation| preparation.step = step);
        });
        context.record(
            &format!("erase and prepare the disk {} ({})", plan.disk, plan.serial),
            &outcome,
        );

        let error = outcome.err().map(explain);
        update(&|preparation| {
            preparation.is_finished = true;
            preparation.error.clone_from(&error);
        });
        self.publish();
    }

    /// Dropped as soon as the browser leaves or the session ends.
    pub async fn stream(
        &self,
        _username: &str,
        request: StreamRequest,
        _channel: StreamChannel,
    ) -> Result<(), StreamError> {
        match request {}
    }
}

fn is_idle(known: &Known, activity: Option<u64>) -> bool {
    let is_unchanged = activity.is_some() && known.activity == activity;
    let is_recent = known
        .reading
        .as_ref()
        .is_some_and(|reading| unix_time() - reading.at < IDLE_READING_AGE);

    is_unchanged && is_recent
}

fn to_disk(inventory: &Inventory, disk: &Device, known: Known, seen_sectors: Option<i64>) -> Disk {
    let count = known.reading.as_ref().map_or(0, findings::bad_sectors);
    let are_sectors_acknowledged = seen_sectors
        .and_then(|seen| u64::try_from(seen).ok())
        .is_some_and(|seen| count <= seen);

    Disk {
        name: disk.name.clone(),
        model: disk.model.clone(),
        serial: disk.serial().map(str::to_owned),
        size: disk.size,
        is_rotational: disk.is_rotational,
        contents: disk.contents(),
        refusal: inventory.refusal(disk),
        health: Health {
            is_asleep: known.is_asleep,
            reading: known.reading,
            are_sectors_acknowledged,
        },
    }
}

fn no_pool(mount_point: &str) -> AgentError {
    AgentError::NotFound(format!("There is no pool at {mount_point}."))
}

fn changeable_pool(inventory: &Inventory, mount_point: &str) -> Result<Pool, AgentError> {
    let pool = inventory
        .pool(mount_point)
        .ok_or_else(|| no_pool(mount_point))?;
    if let Some(reason) = pool.read_only_reason {
        return Err(AgentError::InvalidInput(reason));
    }

    Ok(pool)
}

fn check_change(pool: &Pool, change: &PoolChange) -> Result<(), AgentError> {
    if let Some(policy) = &change.create_policy
        && !mergerfs::is_known_policy(policy)
    {
        return Err(AgentError::InvalidInput(format!(
            "{policy} is not a way to choose a disk."
        )));
    }
    let largest = pool
        .members
        .iter()
        .filter_map(|member| member.space)
        .map(|space| space.size)
        .max()
        .unwrap_or(0);
    if change
        .minimum_free_bytes
        .is_some_and(|bytes| bytes >= largest)
    {
        return Err(AgentError::InvalidInput(
            "The minimum free space must be smaller than the largest member, or no file could be saved."
                .to_owned(),
        ));
    }

    Ok(())
}

/// The part of `path` after the pool's own folder, with links in its folders followed.
fn path_inside(pool: &Path, path: &str) -> Result<PathBuf, AgentError> {
    let path = path.trim();
    let is_plain = Path::new(path)
        .components()
        .all(|part| part != Component::ParentDir);
    if path.is_empty() || !is_plain {
        return Err(AgentError::InvalidInput(
            "Enter the path of a file or folder in the pool, without \"..\".".to_owned(),
        ));
    }

    let mut full = pool.join(path.trim_start_matches('/'));
    if Path::new(path).starts_with(pool) {
        full = PathBuf::from(path);
    }
    if let (Some(folder), Some(name)) = (full.parent(), full.file_name())
        && full != pool
        && let Ok(folder) = fs::canonicalize(folder)
    {
        full = folder.join(name);
    }

    full.strip_prefix(pool)
        .map(Path::to_owned)
        .map_err(|_| AgentError::InvalidInput(format!("{} is not in this pool.", full.display())))
}

fn explain(error: AgentError) -> String {
    match error {
        AgentError::InvalidInput(message) | AgentError::NotFound(message) => message,
        AgentError::ChangeFailed {
            path,
            message,
            restore_error,
            ..
        } => {
            let mut text = format!("{path} was not changed. {message}");
            if let Some(restore_error) = restore_error {
                text = format!("{path} could not be restored. {message} {restore_error}");
            }
            text
        }
        AgentError::ChangedOutside { path, .. } => {
            format!("{path} was changed outside homepanel in the meantime.")
        }
        AgentError::ToolFailed { message, detail } => format!("{message} {detail}"),
        AgentError::NotRecorded { path } => {
            format!("{path} was changed, but this could not be added to the activity log.")
        }
        _ => "Something went wrong on the server. The system journal has the details.".to_owned(),
    }
}
