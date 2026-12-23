//! What disks there are, what is on them, and which of them may be erased.

use std::{
    collections::BTreeSet,
    fs::{self, OpenOptions},
    os::unix::fs::OpenOptionsExt,
    path::Path,
    time::Duration,
};

use homepanel_protocol::areas::storage::{Content, Space};
use nix::{fcntl::OFlag, sys::statvfs::statvfs};
use serde::Deserialize;

use super::fstab;
use crate::command;

const LSBLK_LIMIT: Duration = Duration::from_secs(20);
const PROBE_LIMIT: Duration = Duration::from_secs(60);
const LSBLK_COLUMNS: &str =
    "NAME,PATH,TYPE,SIZE,FSTYPE,LABEL,UUID,PARTUUID,PARTLABEL,MOUNTPOINTS,MODEL,SERIAL,WWN,ROTA,RO";
const TEST_FILE_PREFIX: &str = "hpt-";
/// The part of a GPT that keeps old programs away.
const GPT_COMPANION: &str = "PMBR";
const SWAP: &str = "[SWAP]";
const SYSTEM_FOLDERS: [&str; 6] = ["/boot", "/efi", "/usr", "/var", "/etc", "/home"];

/// Which devices count as disks.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Scope {
    Disks,
    /// For development: loop devices over files named `hpt-*` count as disks too, with
    /// the file name as serial number. Real disks are shown, but always refused.
    TestDisks,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Device {
    pub name: String,
    pub path: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub size: u64,
    pub fstype: Option<String>,
    pub label: Option<String>,
    uuid: Option<String>,
    partuuid: Option<String>,
    partlabel: Option<String>,
    mountpoints: Vec<Option<String>>,
    pub model: Option<String>,
    serial: Option<String>,
    #[serde(default)]
    wwn: Option<String>,
    #[serde(rename = "rota")]
    pub is_rotational: bool,
    #[serde(rename = "ro")]
    is_read_only: bool,
    #[serde(default)]
    children: Vec<Device>,
    /// Names of devices built on this one, from the kernel.
    #[serde(skip)]
    holders: Vec<String>,
    /// The kernel gives every disk that it finds a new number, which no other disk gets
    /// until the next start. `None` for a partition.
    #[serde(default)]
    pub sequence: Option<u64>,
    /// How many disks a RAID lacks, from the kernel.
    #[serde(default)]
    pub missing_disks: Option<u64>,
}

#[derive(Deserialize)]
struct Listing {
    blockdevices: Vec<Device>,
}

/// Tells a disk from the others, also after its name changed.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Identity {
    pub key: String,
    /// False when the disk reports nothing that only it has. The key then holds only until
    /// it is disconnected, and must not be saved.
    pub is_lasting: bool,
}

/// What else decides whether a disk is in use.
pub struct Usage<'a> {
    pub scope: Scope,
    pub swaps: &'a str,
    pub fstab: &'a [fstab::Entry],
    pub all: &'a [Device],
}

impl Device {
    /// This device and everything on it.
    pub fn tree(&self) -> Vec<&Self> {
        let mut found = vec![self];
        for child in &self.children {
            found.extend(child.tree());
        }

        found
    }

    pub fn partitions(&self) -> impl Iterator<Item = &Self> {
        self.children.iter().filter(|child| child.kind == "part")
    }

    pub fn mount_points(&self) -> impl Iterator<Item = &str> {
        self.mountpoints.iter().flatten().map(String::as_str)
    }

    /// Where the filesystem on this device is mounted. Bind mounts of folders in it have
    /// longer paths as a rule, so the shortest is the filesystem itself.
    pub fn main_mount_point(&self) -> Option<&str> {
        self.mount_points()
            .filter(|path| path.starts_with('/'))
            .min_by_key(|path| path.len())
    }

    pub fn serial(&self) -> Option<&str> {
        self.serial
            .as_deref()
            .map(str::trim)
            .filter(|serial| !serial.is_empty())
    }

    /// Many USB adapters give every disk the same serial number, so that alone is not enough.
    pub fn identity(&self, all: &[Self]) -> Option<Identity> {
        let own = self.reported_identity();
        let is_shared = all
            .iter()
            .any(|other| other.name != self.name && other.reported_identity() == own);
        if let Some(key) = own
            && !is_shared
        {
            return Some(Identity {
                key,
                is_lasting: true,
            });
        }

        Some(Identity {
            key: format!("disk number {}", self.sequence?),
            is_lasting: false,
        })
    }

    fn reported_identity(&self) -> Option<String> {
        let parts: Vec<_> = [self.serial(), self.wwn.as_deref()]
            .into_iter()
            .flatten()
            .collect();
        if parts.is_empty() {
            return None;
        }

        Some(parts.join(" "))
    }

    /// The name of another disk with the same serial number.
    pub fn serial_twin<'a>(&self, all: &'a [Self]) -> Option<&'a str> {
        let serial = self.serial()?;

        all.iter()
            .find(|other| other.name != self.name && other.serial() == Some(serial))
            .map(|other| other.name.as_str())
    }

    pub fn contents(&self) -> Vec<Content> {
        self.tree()
            .into_iter()
            .filter(|device| device.name != self.name || device.fstype.is_some())
            .map(|device| Content {
                name: device.name.clone(),
                size: device.size,
                filesystem: device.fstype.clone(),
                label: device.label.clone(),
                mount_point: device
                    .main_mount_point()
                    .or_else(|| device.mount_points().next())
                    .map(str::to_owned),
            })
            .collect()
    }

    fn is_named_by(&self, source: &str) -> bool {
        let Some((key, value)) = source.split_once('=') else {
            return fs::canonicalize(source).is_ok_and(|path| path == Path::new(&self.path));
        };
        let value = value.trim_matches('"');
        let own = match key {
            "UUID" => &self.uuid,
            "LABEL" => &self.label,
            "PARTUUID" => &self.partuuid,
            "PARTLABEL" => &self.partlabel,
            _ => return false,
        };

        own.as_deref()
            .is_some_and(|own| own.eq_ignore_ascii_case(value))
    }
}

pub fn parse(listing: &str) -> Result<Vec<Device>, String> {
    let listing: Listing =
        serde_json::from_str(listing).map_err(|error| format!("lsblk: {error}"))?;

    Ok(listing.blockdevices)
}

/// Reads the kernel's and udev's knowledge only, so that it wakes no disk.
pub fn read(scope: Scope) -> Result<Vec<Device>, String> {
    let arguments = ["--json", "--bytes", "--output", LSBLK_COLUMNS];
    let mut devices = parse(&command::run("lsblk", &arguments, LSBLK_LIMIT)?)?;

    devices.retain_mut(|device| is_disk(device, scope));
    for device in &mut devices {
        read_kernel_facts(device);
    }

    Ok(devices)
}

fn is_disk(device: &mut Device, scope: Scope) -> bool {
    if device.kind == "disk" {
        let is_virtual = ["zram", "ram", "nbd", "fd"]
            .iter()
            .any(|prefix| device.name.starts_with(prefix));
        return !is_virtual && device.size > 0;
    }
    if scope == Scope::Disks || device.kind != "loop" {
        return false;
    }

    let Some(name) = test_file_name(&device.name) else {
        return false;
    };
    device.model = Some("Test disk".to_owned());
    device.serial = Some(name);
    true
}

fn test_file_name(device: &str) -> Option<String> {
    let backing =
        fs::read_to_string(format!("/sys/class/block/{device}/loop/backing_file")).ok()?;
    let name = Path::new(backing.trim_end()).file_stem()?.to_str()?;
    if !name.starts_with(TEST_FILE_PREFIX) {
        return None;
    }

    Some(name.to_owned())
}

/// Another disk under the same name has another number.
pub fn read_sequence(name: &str) -> Option<u64> {
    read_number(name, "diskseq")
}

fn read_number(name: &str, fact: &str) -> Option<u64> {
    let text = fs::read_to_string(format!("/sys/class/block/{name}/{fact}")).ok()?;

    text.trim().parse().ok()
}

fn read_kernel_facts(device: &mut Device) {
    device.sequence = read_sequence(&device.name);
    device.missing_disks = read_number(&device.name, "md/degraded");
    if let Ok(holders) = fs::read_dir(format!("/sys/class/block/{}/holders", device.name)) {
        device.holders = holders
            .flatten()
            .map(|holder| holder.file_name().to_string_lossy().into_owned())
            .collect();
    }
    for child in &mut device.children {
        read_kernel_facts(child);
    }
}

/// Says why a disk must not be erased, or `None` when nothing speaks against it.
pub fn refusal(disk: &Device, usage: &Usage<'_>) -> Option<String> {
    let tree = disk.tree();
    let is_test_disk = disk.kind == "loop";
    if (usage.scope == Scope::TestDisks) != is_test_disk {
        return Some("This development copy only prepares test disks.".to_owned());
    }
    if tree
        .iter()
        .flat_map(|device| device.mount_points())
        .any(is_system_folder)
    {
        return Some("It holds the running system.".to_owned());
    }

    tree.iter()
        .find_map(|device| device_refusal(device, disk, usage))
        .or_else(|| identity_refusal(disk, usage.all))
}

fn device_refusal(device: &Device, disk: &Device, usage: &Usage<'_>) -> Option<String> {
    let name = &device.name;
    if is_swap(device, usage.swaps) {
        return Some(format!("{name} is in use as swap."));
    }
    if let Some(mount_point) = device.mount_points().next() {
        return Some(format!("{name} is mounted at {mount_point}."));
    }
    if device.name != disk.name && device.kind != "part" {
        return Some(format!("{name} ({}) is built on it.", device.kind));
    }
    if let Some(holder) = device.holders.first() {
        return Some(format!("{name} is in use by {holder}."));
    }
    if let Some(owner) = device.fstype.as_deref().and_then(member_of) {
        return Some(format!("{name} belongs to {owner}."));
    }
    if let Some(entry) = usage
        .fstab
        .iter()
        .find(|entry| device.is_named_by(&entry.source))
    {
        return Some(format!(
            "{name} is set up to be mounted at {}, although it is not mounted now.",
            entry.mount_point
        ));
    }
    if is_part_of_mounted_filesystem(device, usage.all) {
        return Some(format!(
            "{name} is part of a mounted filesystem that uses several disks."
        ));
    }

    None
}

fn identity_refusal(disk: &Device, all: &[Device]) -> Option<String> {
    if disk.is_read_only {
        return Some("It is read-only.".to_owned());
    }
    if disk.serial().is_none() {
        return Some(
            "It reports no serial number, so homepanel cannot make sure that it is the right disk."
                .to_owned(),
        );
    }
    if let Some(twin) = disk.serial_twin(all) {
        return Some(format!(
            "{twin} reports the same serial number, so homepanel cannot tell the two apart. Disconnect one of them first."
        ));
    }

    None
}

pub fn is_system_folder(path: &str) -> bool {
    path == "/"
        || SYSTEM_FOLDERS
            .iter()
            .any(|folder| Path::new(path).starts_with(folder))
}

fn is_swap(device: &Device, swaps: &str) -> bool {
    let is_listed = swaps
        .lines()
        .filter_map(|line| line.split_ascii_whitespace().next())
        .any(|path| path == device.path);

    is_listed || device.mount_points().any(|path| path == SWAP)
}

/// Some filesystem types only mark a disk as one piece of something larger, which may
/// not be running now.
fn member_of(fstype: &str) -> Option<&'static str> {
    match fstype {
        "LVM2_member" | "LVM1_member" => Some("an LVM volume group"),
        "zfs_member" => Some("a ZFS pool"),
        "bcache" => Some("a bcache set"),
        "drbd" => Some("a DRBD device"),
        "ceph_bluestore" => Some("a Ceph cluster"),
        "VMFS_volume_member" => Some("a VMFS volume"),
        _ if fstype.ends_with("_raid_member") => Some("a RAID"),
        _ => None,
    }
}

/// A btrfs filesystem on several disks shows as mounted on only one of them.
fn is_part_of_mounted_filesystem(device: &Device, all: &[Device]) -> bool {
    device.uuid.is_some()
        && all
            .iter()
            .flat_map(Device::tree)
            .any(|other| other.uuid == device.uuid && other.mount_points().next().is_some())
}

/// Looks at the disk itself instead of what udev remembers. `path` tells where each device
/// of the disk is.
pub fn check_signatures(
    disk: &Device,
    path: impl Fn(&Device) -> Result<String, String>,
) -> Result<(), String> {
    for device in disk.tree() {
        let name = &device.name;
        let arguments = ["--no-act", "--json", "--output", "TYPE", &path(device)?];
        let found = command::run("wipefs", &arguments, PROBE_LIMIT)
            .and_then(|report| parse_signatures(&report))
            .map_err(|error| format!("homepanel could not read what is on {name}: {error}"))?;
        if let Some(reason) = signature_refusal(name, &found) {
            return Err(reason);
        }
    }

    Ok(())
}

#[derive(Deserialize)]
struct SignatureReport {
    signatures: Vec<Signature>,
}

#[derive(Deserialize)]
struct Signature {
    #[serde(rename = "type")]
    kind: String,
}

/// The kinds of everything found, each once.
pub fn parse_signatures(report: &str) -> Result<BTreeSet<String>, String> {
    let report: SignatureReport =
        serde_json::from_str(report).map_err(|error| format!("wipefs: {error}"))?;

    Ok(report
        .signatures
        .into_iter()
        .map(|signature| signature.kind)
        .filter(|kind| kind != GPT_COMPANION)
        .collect())
}

/// `blkid` finds nothing on a device with signatures that contradict each other, so a disk
/// with a pool on it can look empty everywhere else.
pub fn signature_refusal(name: &str, found: &BTreeSet<String>) -> Option<String> {
    let list = found.iter().map(String::as_str).collect::<Vec<_>>();
    let list = list.join(", ");
    if let Some(owner) = found.iter().find_map(|kind| member_of(kind)) {
        return Some(format!("{name} belongs to {owner}. Found on it: {list}."));
    }
    if found.len() > 1 {
        return Some(format!(
            "{name} has the marks of more than one use, so homepanel cannot tell what would be lost. Found on it: {list}."
        ));
    }

    None
}

/// Asks the kernel for sole use, which it refuses for a disk that anything uses, in any
/// mount namespace.
pub fn ensure_unused(path: &str) -> Result<(), String> {
    OpenOptions::new()
        .read(true)
        .custom_flags(OFlag::O_EXCL.bits())
        .open(path)
        .map(drop)
        .map_err(|error| format!("The disk is in use: {error}."))
}

pub fn space(path: &str) -> Option<Space> {
    let answer = statvfs(path).ok()?;
    let block = answer.fragment_size();
    if answer.blocks() == 0 {
        return None;
    }

    Some(Space {
        size: answer.blocks() * block,
        used: answer.blocks().saturating_sub(answer.blocks_free()) * block,
        available: answer.blocks_available() * block,
    })
}
