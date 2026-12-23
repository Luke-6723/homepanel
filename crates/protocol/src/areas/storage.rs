use serde::{Deserialize, Serialize};

#[derive(Debug, Deserialize, Serialize)]
#[serde(tag = "type", content = "value", rename_all = "snake_case")]
pub enum Request {
    Overview,
    /// Reads the health of every disk that is awake now, instead of waiting for the next check.
    CheckDisks,
    Locate {
        pool: String,
        path: String,
    },
    ChangePool {
        pool: String,
        change: PoolChange,
    },
    AddMember {
        pool: String,
        path: String,
    },
    RemoveMember {
        pool: String,
        path: String,
    },
    PrepareDisk(PrepareDisk),
    Acknowledge(Acknowledgement),
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(tag = "type", content = "value", rename_all = "snake_case")]
pub enum Response {
    Overview(Box<Overview>),
    Locations(Vec<Location>),
    Done,
}

/// Requests whose answer keeps coming until one side stops.
#[derive(Debug, Deserialize, Serialize)]
#[serde(tag = "type", content = "value", rename_all = "snake_case")]
pub enum StreamRequest {}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct Overview {
    pub disks: Vec<Disk>,
    pub filesystems: Vec<Filesystem>,
    pub pools: Vec<Pool>,
    /// Every RAID that runs with fewer disks than it should have.
    pub degraded_raids: Vec<DegradedRaid>,
    /// The disk being prepared, or the last one since the agent started, or one
    /// that the last stop of the agent interrupted.
    pub preparation: Option<Preparation>,
    /// False when `smartctl` is not installed.
    pub can_read_health: bool,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct Disk {
    /// The kernel's name, for example `sda`. It can change after a restart.
    pub name: String,
    pub model: Option<String>,
    pub serial: Option<String>,
    pub size: u64,
    pub is_rotational: bool,
    pub contents: Vec<Content>,
    /// Why this disk cannot be prepared, or `None` when it can.
    pub refusal: Option<String>,
    pub health: Health,
}

/// A partition, or anything else found on a disk.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct Content {
    pub name: String,
    pub size: u64,
    pub filesystem: Option<String>,
    pub label: Option<String>,
    pub mount_point: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct Health {
    pub is_asleep: bool,
    /// The last time the disk was awake and answered.
    pub reading: Option<Reading>,
    /// How many times in a row the disk was awake and did not answer. `reading` is older.
    pub failed_reads: u32,
    /// The user has seen this many bad sectors and does not want to be told again.
    pub are_sectors_acknowledged: bool,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct Reading {
    pub at: i64,
    pub verdict: Verdict,
    pub celsius: Option<i64>,
    pub power_on_hours: Option<u64>,
    pub reallocated_sectors: Option<u64>,
    pub pending_sectors: Option<u64>,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Verdict {
    Passed,
    Failing,
    /// The disk does not report its health. That is not a fault.
    Unsupported,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct Filesystem {
    pub mount_point: String,
    pub device: String,
    /// The disk that holds it, when it is on a single one.
    pub disk: Option<String>,
    pub kind: String,
    pub space: Option<Space>,
    /// Whether it can be added to a pool.
    pub can_join_pool: bool,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct Space {
    pub size: u64,
    pub used: u64,
    pub available: u64,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct Pool {
    pub mount_point: String,
    pub is_mounted: bool,
    /// It is not mounted, although fstab says that it should be.
    pub is_missing: bool,
    pub space: Option<Space>,
    pub members: Vec<Member>,
    pub create_policy: String,
    pub minimum_free_bytes: u64,
    /// Every member is on a mirror or parity RAID, and no disk of one is missing.
    pub has_redundancy: bool,
    /// It would have redundancy if no disk of a RAID were missing.
    pub is_degraded: bool,
    pub is_missing_redundancy_acknowledged: bool,
    /// Why the pool cannot be changed here, or `None` when it can.
    pub read_only_reason: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct DegradedRaid {
    pub name: String,
    /// For example `raid1`.
    pub level: String,
    pub missing_disks: u64,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct Member {
    pub path: String,
    pub disk: Option<String>,
    /// False when nothing is mounted at the path, so files would go to the disk below it.
    pub is_mounted: bool,
    pub space: Option<Space>,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct PoolChange {
    pub create_policy: Option<String>,
    pub minimum_free_bytes: Option<u64>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct Location {
    pub member: String,
    pub path: String,
    pub is_folder: bool,
    pub size: u64,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct PrepareDisk {
    pub disk: String,
    /// The serial number as the user typed it.
    pub typed_serial: String,
    /// Becomes the label and the name of the folder where the disk is mounted.
    pub name: String,
    pub pool: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct Preparation {
    pub disk: String,
    pub serial: String,
    pub mount_point: String,
    pub pool: Option<String>,
    pub step: PreparationStep,
    pub is_finished: bool,
    /// Set when `step` failed.
    pub error: Option<String>,
    /// The agent stopped during `step`.
    pub is_interrupted: bool,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PreparationStep {
    Check,
    Partition,
    Format,
    Mount,
    AddToPool,
}

/// A lasting fact that the user knows about. It stays on the Storage page but is no
/// longer listed as a problem.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(tag = "fact", rename_all = "snake_case")]
pub enum Acknowledgement {
    NoRedundancy {
        pool: String,
        is_acknowledged: bool,
    },
    /// Counts for the present number of bad sectors. More of them are a new problem.
    BadSectors {
        disk: String,
        is_acknowledged: bool,
    },
}
