//! The disk that is being erased. Kernel names such as `sdb` go to another disk when a
//! USB adapter resets, so nothing here relies on them: the kernel's sequence number of the
//! disk does not come back until the next start.

use std::{
    fs::{self, File},
    os::unix::fs::{FileTypeExt, MetadataExt},
    path::{Path, PathBuf},
    time::Duration,
};

use rustix::fs::{major, minor};

use super::{
    devices::{self, Device},
    inventory::Inventory,
};
use crate::command;

const LASTING_NAMES: &str = "/dev/disk/by-diskseq";
const GONE: &str = "The disk was disconnected or is now another one, so homepanel stopped.";

/// What the checks before the start saw.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DiskIdentity {
    pub sequence: u64,
    pub serial: String,
    pub size: u64,
}

impl DiskIdentity {
    pub fn of(disk: &Device) -> Option<Self> {
        Some(Self {
            sequence: disk.sequence?,
            serial: disk.serial()?.to_owned(),
            size: disk.size,
        })
    }

    pub fn find<'a>(&self, inventory: &'a Inventory) -> Option<&'a Device> {
        inventory
            .devices
            .iter()
            .find(|disk| Self::of(disk).as_ref() == Some(self))
    }

    fn path(&self) -> String {
        format!("{LASTING_NAMES}/{}", self.sequence)
    }
}

/// Holding the disk open also keeps the kernel from giving its name to another one.
pub struct Target {
    identity: DiskIdentity,
    handle: File,
}

impl Target {
    pub fn hold(identity: DiskIdentity) -> Result<Self, String> {
        let path = identity.path();
        let handle = File::open(&path).map_err(|error| format!("{GONE} {path}: {error}"))?;
        let target = Self { identity, handle };
        target.check_same()?;

        Ok(target)
    }

    pub fn path(&self) -> String {
        self.identity.path()
    }

    /// The lasting path of the disk itself or of a partition on it.
    pub fn path_of(&self, device: &Device) -> Result<String, String> {
        if device.sequence == Some(self.identity.sequence) {
            return Ok(self.path());
        }
        let number = fs::read_to_string(format!("/sys/class/block/{}/partition", device.name))
            .map_err(|error| format!("{}: {error}", device.name))?;

        Ok(format!("{}-part{}", self.path(), number.trim()))
    }

    /// Checks everything that speaks against erasing the disk, as it is now.
    pub fn check<'a>(&self, inventory: &'a Inventory) -> Result<&'a Device, String> {
        self.check_same()?;
        let disk = self.identity.find(inventory).ok_or(GONE)?;
        if let Some(reason) = inventory.refusal(disk) {
            return Err(reason);
        }
        devices::ensure_unused(&self.path())?;

        Ok(disk)
    }

    /// Runs a program that changes `path`, which must be on this disk.
    pub fn run(
        &self,
        program: &str,
        arguments: &[&str],
        path: &str,
        limit: Duration,
    ) -> Result<String, String> {
        self.check_same()?;
        if self.sequence_at(path)? != self.identity.sequence {
            return Err(GONE.to_owned());
        }

        command::run(program, arguments, limit)
    }

    fn check_same(&self) -> Result<(), String> {
        let held = self.handle.metadata().map_err(|error| error.to_string())?;
        let named = fs::metadata(self.path()).map_err(|error| format!("{GONE} {error}"))?;
        let is_same = held.rdev() == named.rdev()
            && self.sequence_at(&self.path())? == self.identity.sequence;
        if is_same {
            return Ok(());
        }

        Err(GONE.to_owned())
    }

    /// The number of the disk that the device at `path` is on.
    fn sequence_at(&self, path: &str) -> Result<u64, String> {
        let metadata = fs::metadata(path).map_err(|error| format!("{GONE} {path}: {error}"))?;
        if !metadata.file_type().is_block_device() {
            return Err(format!("{path} is not a disk."));
        }
        let number = metadata.rdev();
        let link = format!("/sys/dev/block/{}:{}", major(number), minor(number));
        let folder = fs::canonicalize(link).map_err(|error| format!("{GONE} {error}"))?;

        read_sequence(&disk_folder(&folder)).ok_or_else(|| GONE.to_owned())
    }
}

/// The folder of a partition is in the one of its disk.
fn disk_folder(folder: &Path) -> PathBuf {
    if folder.join("partition").exists()
        && let Some(disk) = folder.parent()
    {
        return disk.to_owned();
    }

    folder.to_owned()
}

fn read_sequence(folder: &Path) -> Option<u64> {
    let text = fs::read_to_string(folder.join("diskseq")).ok()?;

    text.trim().parse().ok()
}
