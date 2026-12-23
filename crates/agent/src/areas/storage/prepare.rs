//! Erases a disk, puts one ext4 filesystem on it and mounts it at every start.

use std::{
    fs,
    os::unix::fs::{MetadataExt, PermissionsExt, chown},
    path::{Path, PathBuf},
    thread,
    time::Duration,
};

use homepanel_protocol::{AgentError, areas::storage::PreparationStep};

use super::{
    Storage,
    devices::{self, Device},
    fstab,
    inventory::Inventory,
    mergerfs,
};
use crate::{areas::require_confirmation, audit::Actor, command, config_writer::ConfigTarget};

const TOOL_LIMIT: Duration = Duration::from_secs(120);
/// A large disk that has to be trimmed first can take many minutes.
const FORMAT_LIMIT: Duration = Duration::from_secs(60 * 60);
const PARTITION_ATTEMPTS: usize = 50;
const PARTITION_WAIT: Duration = Duration::from_millis(200);
const MAX_NAME_LENGTH: usize = 16;
const DEFAULT_FOLDER: &str = "/mnt";

/// A request that passed every check once. They are repeated right before erasing.
#[derive(Clone, Debug)]
pub struct Plan {
    pub disk: String,
    pub serial: String,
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
pub fn plan(
    inventory: &Inventory,
    disk_name: &str,
    typed_serial: &str,
    name: &str,
    pool: Option<&str>,
) -> Result<Plan, AgentError> {
    check_name(name)?;
    let disk = free_disk(inventory, disk_name)?;
    let serial = disk.serial().unwrap_or_default();
    require_confirmation(typed_serial.trim(), serial)?;

    let mut folder = PathBuf::from(DEFAULT_FOLDER);
    if let Some(pool) = pool {
        folder = member_folder(inventory, pool)?;
    }
    let mount_point = folder.join(name).display().to_string();
    check_mount_point(inventory, &mount_point)?;
    let is_label_taken = inventory
        .devices
        .iter()
        .filter(|other| other.name != disk.name)
        .flat_map(Device::tree)
        .any(|device| device.label.as_deref() == Some(name));
    if is_label_taken {
        return Err(refused(format!("Another disk is already named {name}.")));
    }

    Ok(Plan {
        disk: disk.name.clone(),
        serial: serial.to_owned(),
        name: name.to_owned(),
        mount_point,
        pool: pool.map(str::to_owned),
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

/// Runs every step and reports each one before it starts.
pub fn run(
    storage: &Storage,
    actor: &Actor,
    plan: &Plan,
    mut report: impl FnMut(PreparationStep),
) -> Result<(), AgentError> {
    report(PreparationStep::Check);
    let disk = check_again(storage, plan)?;

    report(PreparationStep::Partition);
    let partition =
        partition(storage, plan, &disk).map_err(failed("The disk could not be partitioned."))?;

    report(PreparationStep::Format);
    let uuid = format(plan, &partition).map_err(failed("The filesystem could not be made."))?;

    report(PreparationStep::Mount);
    mount(storage, actor, plan, &uuid)?;

    let Some(pool) = &plan.pool else {
        return Ok(());
    };
    report(PreparationStep::AddToPool);
    copy_ownership(pool, &plan.mount_point).map_err(refused)?;

    storage.change_members(actor, pool, |text, entry, running| {
        mergerfs::with_member(text, entry, running, &plan.mount_point)
    })
}

fn check_again(storage: &Storage, plan: &Plan) -> Result<Device, AgentError> {
    let inventory = storage.inventory()?;
    let disk = free_disk(&inventory, &plan.disk)?;
    if disk.serial() != Some(plan.serial.as_str()) {
        return Err(refused(format!(
            "{} is now another disk. Nothing was erased.",
            plan.disk
        )));
    }
    devices::ensure_unused(disk).map_err(refused)?;

    Ok(disk.clone())
}

fn partition(storage: &Storage, plan: &Plan, disk: &Device) -> Result<String, String> {
    // Old signatures would otherwise come back to life at the same place.
    for old in disk.partitions() {
        command::run("wipefs", &["--all", &old.path], TOOL_LIMIT)?;
    }
    command::run("wipefs", &["--all", &disk.path], TOOL_LIMIT)?;
    let arguments = [
        "--script", "--align", "optimal", &disk.path, "mklabel", "gpt", "mkpart", &plan.name,
        "ext4", "1MiB", "100%",
    ];
    command::run("parted", &arguments, TOOL_LIMIT)?;

    for _ in 0..PARTITION_ATTEMPTS {
        command::run("udevadm", &["settle"], TOOL_LIMIT)?;
        let inventory = Inventory::read(storage.scope, &storage.fstab)?;
        let partitions: Vec<_> = inventory
            .disk(&plan.disk)
            .into_iter()
            .flat_map(Device::partitions)
            .collect();
        if let [partition] = partitions.as_slice() {
            return Ok(partition.path.clone());
        }
        thread::sleep(PARTITION_WAIT);
    }

    Err("The new partition did not appear.".to_owned())
}

fn format(plan: &Plan, partition: &str) -> Result<String, String> {
    // A disk for files needs no space that only root may use.
    let arguments = ["-q", "-m", "0", "-L", &plan.name, partition];
    command::run("mkfs.ext4", &arguments, FORMAT_LIMIT)?;
    let arguments = [
        "--probe",
        "--match-tag",
        "UUID",
        "--output",
        "value",
        partition,
    ];
    let uuid = command::run("blkid", &arguments, TOOL_LIMIT)?;

    Ok(uuid.trim().to_owned())
}

fn mount(storage: &Storage, actor: &Actor, plan: &Plan, uuid: &str) -> Result<(), AgentError> {
    let path = &plan.mount_point;
    check_mount_point(&storage.inventory()?, path)?;
    fs::create_dir_all(path)
        .and_then(|()| fs::set_permissions(path, fs::Permissions::from_mode(0o755)))
        .map_err(|error| refused(format!("{path}: {error}")))?;

    let (snapshot, text) = storage.read_fstab()?;
    let changed = fstab::append(
        &text,
        &format!("UUID={uuid} {path} ext4 defaults,nofail 0 2"),
    );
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
        let mounts =
            fs::read_to_string("/proc/self/mountinfo").map_err(|error| error.to_string())?;

        Ok(super::inventory::parse_mounts(&mounts)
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
