//! Erases a disk, puts one ext4 filesystem on it and mounts it at every start.

use std::{
    fs,
    os::unix::fs::{MetadataExt, PermissionsExt, chown},
    path::{Path, PathBuf},
    thread,
    time::Duration,
};

use homepanel_protocol::{
    AgentError,
    areas::storage::{PreparationStep, PrepareDisk},
};

use super::{
    Storage,
    devices::{self, Device},
    fstab,
    inventory::Inventory,
    mergerfs,
    target::{DiskIdentity, Target},
};
use crate::{areas::require_confirmation, audit::Actor, command, config_writer::ConfigTarget};

const TOOL_LIMIT: Duration = Duration::from_secs(120);
/// A large disk that has to be trimmed first can take many minutes.
const FORMAT_LIMIT: Duration = Duration::from_secs(60 * 60);
const PARTITION_ATTEMPTS: usize = 50;
const PARTITION_WAIT: Duration = Duration::from_millis(200);
const MAX_NAME_LENGTH: usize = 16;
const DEFAULT_FOLDER: &str = "/mnt";
/// Stands for the filesystem that does not exist yet.
const UNKNOWN_UUID: &str = "00000000-0000-0000-0000-000000000000";

/// A request that passed every check once. They are repeated right before erasing.
#[derive(Clone, Debug)]
pub struct Plan {
    pub disk: String,
    pub identity: DiskIdentity,
    pub name: String,
    pub mount_point: String,
    pub pool: Option<String>,
}

fn failed(message: &str) -> impl Fn(String) -> AgentError {
    move |detail| AgentError::ToolFailed {
        message: message.to_owned(),
        detail,
    }
}

fn refused(message: impl Into<String>) -> AgentError {
    AgentError::InvalidInput(message.into())
}

/// Checks a request against the disks as they are now.
pub fn plan(storage: &Storage, request: &PrepareDisk) -> Result<Plan, AgentError> {
    let name = &request.name;
    check_name(name)?;
    let inventory = &storage.inventory()?;
    let disk = free_disk(inventory, &request.disk)?;
    let identity = DiskIdentity::of(disk).ok_or_else(|| {
        refused(format!(
            "The kernel gives {} no lasting number, so homepanel cannot make sure that it stays the same disk.",
            disk.name
        ))
    })?;
    require_confirmation(request.typed_serial.trim(), &identity.serial)?;

    let mut folder = PathBuf::from(DEFAULT_FOLDER);
    if let Some(pool) = &request.pool {
        folder = member_folder(inventory, pool)?;
    }
    let mount_point = folder.join(name).display().to_string();
    check_mount_point(inventory, &mount_point)?;
    if request.pool.is_some() && !mergerfs::is_possible_member(&mount_point) {
        return Err(refused(format!(
            "{mount_point} has a character with a special meaning for mergerfs, so the disk could not join the pool."
        )));
    }
    check_label(inventory, disk, name)?;
    check_line(storage, &mount_point)?;

    Ok(Plan {
        disk: disk.name.clone(),
        identity,
        name: name.clone(),
        mount_point,
        pool: request.pool.clone(),
    })
}

fn check_label(inventory: &Inventory, disk: &Device, name: &str) -> Result<(), AgentError> {
    let is_label_taken = inventory
        .devices
        .iter()
        .filter(|other| other.name != disk.name)
        .flat_map(Device::tree)
        .any(|device| device.label.as_deref() == Some(name));
    if is_label_taken {
        return Err(refused(format!("Another disk is already named {name}.")));
    }
    let names = [format!("LABEL={name}"), format!("PARTLABEL={name}")];
    let is_in_fstab = inventory
        .entries
        .iter()
        .any(|entry| names.contains(&entry.source.replace('"', "")));
    if is_in_fstab {
        return Err(refused(format!(
            "The list of mounts (fstab) already has a disk named {name}."
        )));
    }

    Ok(())
}

/// Finds out before the disk is erased whether its line in fstab will be accepted.
fn check_line(storage: &Storage, mount_point: &str) -> Result<(), AgentError> {
    let (_, text) = storage.read_fstab()?;
    let changed = fstab::append(&text, &fstab::disk_line(UNKNOWN_UUID, mount_point));

    fstab::verify_format(&storage.fstab, &changed, mount_point).map_err(|message| {
        refused(format!(
            "The disk could not be mounted at {mount_point} later, so nothing was erased. {message}"
        ))
    })
}

fn check_name(name: &str) -> Result<(), AgentError> {
    let is_allowed = name.starts_with(|first: char| first.is_ascii_alphanumeric())
        && name.len() <= MAX_NAME_LENGTH
        && name
            .chars()
            .all(|letter| letter.is_ascii_alphanumeric() || "-_".contains(letter));
    if is_allowed {
        return Ok(());
    }

    Err(refused(format!(
        "A name has 1 to {MAX_NAME_LENGTH} letters, digits, - or _, and starts with a letter or digit."
    )))
}

fn free_disk<'a>(inventory: &'a Inventory, name: &str) -> Result<&'a Device, AgentError> {
    let disk = inventory
        .disk(name)
        .ok_or_else(|| AgentError::NotFound(format!("There is no disk {name}.")))?;
    if let Some(reason) = inventory.refusal(disk) {
        return Err(refused(format!("{name} cannot be prepared. {reason}")));
    }

    Ok(disk)
}

/// The new disk goes beside the pool's other members.
fn member_folder(inventory: &Inventory, pool: &str) -> Result<PathBuf, AgentError> {
    let pool = super::changeable_pool(inventory, pool)?;
    let folder = pool
        .members
        .first()
        .and_then(|member| Path::new(&member.path).parent())
        .filter(|folder| *folder != Path::new("/"))
        .unwrap_or(Path::new(DEFAULT_FOLDER));

    Ok(folder.to_owned())
}

fn check_mount_point(inventory: &Inventory, path: &str) -> Result<(), AgentError> {
    let is_in_fstab = inventory
        .entries
        .iter()
        .any(|entry| entry.mount_point == path);
    let is_free = match fs::read_dir(path) {
        Ok(mut files) => files.next().is_none(),
        Err(error) => error.kind() == std::io::ErrorKind::NotFound,
    };
    if is_in_fstab || inventory.is_mounted(path) || !is_free {
        return Err(refused(format!(
            "{path} is already in use. Choose another name."
        )));
    }

    Ok(())
}

/// Runs every step. `begin` is called before each one and can stop the work.
pub fn run(
    storage: &Storage,
    actor: &Actor,
    plan: &Plan,
    mut begin: impl FnMut(PreparationStep) -> Result<(), AgentError>,
) -> Result<(), AgentError> {
    begin(PreparationStep::Check)?;
    let target = Target::hold(plan.identity.clone()).map_err(refused)?;
    let inventory = storage.inventory()?;
    let disk = target.check(&inventory).map_err(refused)?;
    devices::check_signatures(disk, |device| target.path_of(device)).map_err(refused)?;

    begin(PreparationStep::Partition)?;
    let partition = partition(storage, plan, &target, disk)
        .map_err(failed("The disk could not be partitioned."))?;

    begin(PreparationStep::Format)?;
    let uuid = format(storage, plan, &target, &partition)
        .map_err(failed("The filesystem could not be made."))?;
    drop(target);

    begin(PreparationStep::Mount)?;
    mount(storage, actor, plan, &uuid)?;

    let Some(pool) = &plan.pool else {
        return Ok(());
    };
    begin(PreparationStep::AddToPool)?;
    copy_ownership(pool, &plan.mount_point).map_err(refused)?;

    storage.change_members(actor, pool, |text, entry, running| {
        mergerfs::with_member(text, entry, running, &plan.mount_point)
    })
}

/// Runs a program that destroys what is at `path`, after checking the disk once more.
fn destroy(
    storage: &Storage,
    target: &Target,
    program: &str,
    arguments: &[&str],
    path: &str,
    limit: Duration,
) -> Result<(), String> {
    target.check(&read_settled(storage)?)?;

    target.run(program, arguments, path, limit).map(drop)
}

/// What the kernel and udev know once they are done with the last change.
fn read_settled(storage: &Storage) -> Result<Inventory, String> {
    command::run("udevadm", &["settle"], TOOL_LIMIT)?;

    Inventory::read(storage.scope, &storage.fstab)
}

/// Returns the path of the new partition.
fn partition(
    storage: &Storage,
    plan: &Plan,
    target: &Target,
    disk: &Device,
) -> Result<String, String> {
    let path = target.path();
    // Old signatures would otherwise come back to life at the same place.
    for old in disk.partitions() {
        let old = target.path_of(old)?;
        destroy(
            storage,
            target,
            "wipefs",
            &["--all", &old],
            &old,
            TOOL_LIMIT,
        )?;
    }
    destroy(
        storage,
        target,
        "wipefs",
        &["--all", &path],
        &path,
        TOOL_LIMIT,
    )?;
    let arguments = [
        "--script", "--align", "optimal", &path, "mklabel", "gpt", "mkpart", &plan.name, "ext4",
        "1MiB", "100%",
    ];
    destroy(storage, target, "parted", &arguments, &path, TOOL_LIMIT)?;

    for _ in 0..PARTITION_ATTEMPTS {
        let inventory = read_settled(storage)?;
        let partitions: Vec<_> = plan
            .identity
            .find(&inventory)
            .into_iter()
            .flat_map(Device::partitions)
            .collect();
        if let [partition] = partitions.as_slice() {
            return target.path_of(partition);
        }
        thread::sleep(PARTITION_WAIT);
    }

    Err("The new partition did not appear.".to_owned())
}

fn format(
    storage: &Storage,
    plan: &Plan,
    target: &Target,
    partition: &str,
) -> Result<String, String> {
    // A disk for files needs no space that only root may use.
    let arguments = ["-q", "-m", "0", "-L", &plan.name, partition];
    destroy(
        storage,
        target,
        "mkfs.ext4",
        &arguments,
        partition,
        FORMAT_LIMIT,
    )?;
    let arguments = [
        "--probe",
        "--match-tag",
        "UUID",
        "--output",
        "value",
        partition,
    ];
    let uuid = target.run("blkid", &arguments, partition, TOOL_LIMIT)?;

    Ok(uuid.trim().to_owned())
}

fn mount(storage: &Storage, actor: &Actor, plan: &Plan, uuid: &str) -> Result<(), AgentError> {
    let path = &plan.mount_point;
    check_mount_point(&storage.inventory()?, path)?;
    fs::create_dir_all(path)
        .and_then(|()| fs::set_permissions(path, fs::Permissions::from_mode(0o755)))
        .map_err(|error| refused(format!("{path}: {error}")))?;

    let (snapshot, text) = storage.read_fstab()?;
    let changed = fstab::append(&text, &fstab::disk_line(uuid, path));
    let target = MountTarget {
        fstab: storage.fstab.clone(),
        mount_point: path.clone(),
    };

    storage
        .config_writer
        .write(actor, &snapshot, changed.as_bytes(), &target)
}

/// Otherwise nobody but root could write to the part of the pool that is on the new disk.
fn copy_ownership(pool: &str, mount_point: &str) -> Result<(), String> {
    let copy = || {
        let wanted = fs::metadata(pool)?;
        chown(mount_point, Some(wanted.uid()), Some(wanted.gid()))?;
        fs::set_permissions(mount_point, wanted.permissions())
    };

    copy().map_err(|error: std::io::Error| format!("{mount_point}: {error}"))
}

/// Mounts a line of fstab, or unmounts it again when the line is gone.
struct MountTarget {
    fstab: PathBuf,
    mount_point: String,
}

impl MountTarget {
    fn is_wanted(&self) -> Result<bool, String> {
        let text = fs::read_to_string(&self.fstab).map_err(|error| error.to_string())?;

        Ok(fstab::parse(&text)
            .iter()
            .any(|entry| entry.mount_point == self.mount_point))
    }

    fn is_mounted(&self) -> Result<bool, String> {
        Ok(super::inventory::read_mounts()?
            .iter()
            .any(|mount| mount.mount_point == self.mount_point))
    }
}

/// The agent has its own view of mounts, so the server has to make them in a unit.
fn run_on_host(program: &[&str]) -> Result<(), String> {
    let mut arguments = vec!["--quiet", "--wait", "--collect", "--pipe", "--"];
    arguments.extend(program);

    command::run("systemd-run", &arguments, TOOL_LIMIT).map(drop)
}

impl ConfigTarget for MountTarget {
    fn validate(&self, candidate: &Path) -> Result<(), String> {
        fstab::verify(&self.fstab, candidate)
    }

    fn apply(&self) -> Result<(), String> {
        mergerfs::reload_systemd()?;

        match (self.is_wanted()?, self.is_mounted()?) {
            (true, false) => {
                let fstab = self.fstab.display().to_string();
                run_on_host(&["mount", "--fstab", &fstab, &self.mount_point])
            }
            (false, true) => run_on_host(&["umount", &self.mount_point]),
            _ => Ok(()),
        }
    }

    fn check_health(&self) -> Result<(), String> {
        if self.is_wanted()? == self.is_mounted()? {
            return Ok(());
        }

        Err(format!(
            "{} is not mounted as it should be.",
            self.mount_point
        ))
    }
}
