//! Everything the area knows about disks, mounts and pools at one moment.

use std::{fs, path::Path};

use homepanel_protocol::areas::storage::{DegradedRaid, Filesystem, Member, Pool};

use super::{
    devices::{self, Device, Scope, Usage},
    fstab::{self, Entry},
    mergerfs::{self, Settings},
};

const REDUNDANT_RAID: [&str; 5] = ["raid1", "raid4", "raid5", "raid6", "raid10"];

pub struct Mount {
    pub mount_point: String,
    pub kind: String,
}

pub struct Inventory {
    pub devices: Vec<Device>,
    pub entries: Vec<Entry>,
    pub mounts: Vec<Mount>,
    scope: Scope,
    swaps: String,
}

/// The mounted device below a path, and the disk it is on.
struct Place<'a> {
    disk: &'a Device,
    is_on_redundant_raid: bool,
    /// Whether that RAID runs with every disk it should have.
    is_raid_complete: bool,
}

impl Inventory {
    pub fn read(scope: Scope, fstab: &Path) -> Result<Self, String> {
        let read = |path: &Path| {
            fs::read_to_string(path).map_err(|error| format!("{}: {error}", path.display()))
        };

        Ok(Self {
            devices: devices::read(scope)?,
            entries: fstab::parse(&read(fstab)?),
            mounts: read_mounts()?,
            scope,
            swaps: read(Path::new("/proc/swaps"))?,
        })
    }

    pub fn disk(&self, name: &str) -> Option<&Device> {
        self.devices.iter().find(|disk| disk.name == name)
    }

    pub fn refusal(&self, disk: &Device) -> Option<String> {
        let usage = Usage {
            scope: self.scope,
            swaps: &self.swaps,
            fstab: &self.entries,
            all: &self.devices,
        };

        devices::refusal(disk, &usage)
    }

    pub fn is_mounted(&self, path: &str) -> bool {
        self.mounts.iter().any(|mount| mount.mount_point == path)
    }

    pub fn filesystems(&self) -> Vec<Filesystem> {
        let mut found: Vec<Filesystem> = Vec::new();

        for (disk, device) in self.mounted_devices() {
            let Some(mount_point) = device.main_mount_point() else {
                continue;
            };
            if let Some(known) = found.iter_mut().find(|known| known.device == device.name) {
                known.disk = None;
                continue;
            }
            found.push(Filesystem {
                mount_point: mount_point.to_owned(),
                device: device.name.clone(),
                disk: Some(disk.name.clone()),
                kind: self.kind_of(mount_point),
                space: devices::space(mount_point),
                can_join_pool: self.can_join_pool(mount_point),
            });
        }
        found.sort_by(|first, second| first.mount_point.cmp(&second.mount_point));

        found
    }

    fn mounted_devices(&self) -> impl Iterator<Item = (&Device, &Device)> {
        self.devices
            .iter()
            .flat_map(|disk| disk.tree().into_iter().map(move |device| (disk, device)))
    }

    fn kind_of(&self, mount_point: &str) -> String {
        self.mounts
            .iter()
            .rfind(|mount| mount.mount_point == mount_point)
            .map(|mount| mount.kind.clone())
            .unwrap_or_default()
    }

    /// Only a filesystem that is mounted at every start may join. Otherwise the pool would
    /// write into the empty folder after the next one.
    fn can_join_pool(&self, mount_point: &str) -> bool {
        let is_in_fstab = self
            .entries
            .iter()
            .any(|entry| entry.mount_point == mount_point);
        let is_member = self
            .pool_entries()
            .flat_map(|entry| mergerfs::parse_branches(&entry.source))
            .any(|branch| Path::new(&branch.path).starts_with(mount_point));

        is_in_fstab
            && !is_member
            && !devices::is_system_folder(mount_point)
            && mergerfs::is_possible_member(mount_point)
            && !mount_point.contains(char::is_whitespace)
    }

    fn pool_entries(&self) -> impl Iterator<Item = &Entry> {
        self.entries
            .iter()
            .filter(|entry| mergerfs::is_pool(&entry.kind))
    }

    /// Every pool in fstab, and those that something else has mounted.
    pub fn pools(&self) -> Vec<Pool> {
        let mut mount_points: Vec<&str> = Vec::new();
        let mounted = self
            .mounts
            .iter()
            .filter(|mount| mergerfs::is_pool(&mount.kind))
            .map(|mount| mount.mount_point.as_str());
        for mount_point in self
            .pool_entries()
            .map(|entry| entry.mount_point.as_str())
            .chain(mounted)
        {
            if !mount_points.contains(&mount_point) {
                mount_points.push(mount_point);
            }
        }

        mount_points
            .into_iter()
            .filter_map(|mount_point| self.pool(mount_point))
            .collect()
    }

    pub fn pool(&self, mount_point: &str) -> Option<Pool> {
        let entries: Vec<_> = self
            .pool_entries()
            .filter(|entry| entry.mount_point == mount_point)
            .collect();
        let is_mounted = self
            .mounts
            .iter()
            .rfind(|mount| mount.mount_point == mount_point)
            .is_some_and(|mount| mergerfs::is_pool(&mount.kind));
        let running = is_mounted.then(|| Settings::read_running(mount_point));
        let read_only_reason = read_only_reason(&entries, running.as_ref());
        let settings = match running {
            Some(Ok(settings)) => settings,
            _ => Settings::from_entry(entries.first()?, None),
        };

        let places: Vec<_> = settings
            .branches
            .iter()
            .map(|branch| self.place(&branch.path))
            .collect();
        let is_on_raids = !places.is_empty()
            && places.iter().all(|place| {
                place
                    .as_ref()
                    .is_some_and(|place| place.is_on_redundant_raid)
            });
        let is_complete = places.iter().flatten().all(|place| place.is_raid_complete);

        Some(Pool {
            mount_point: mount_point.to_owned(),
            is_mounted,
            is_missing: !is_mounted && entries.iter().any(|entry| self.is_expected(entry)),
            space: is_mounted.then(|| devices::space(mount_point)).flatten(),
            has_redundancy: is_on_raids && is_complete,
            is_degraded: is_on_raids && !is_complete,
            members: settings
                .branches
                .iter()
                .map(|branch| self.member(&branch.path))
                .collect(),
            create_policy: settings.create_policy,
            minimum_free_bytes: settings.minimum_free_bytes,
            is_missing_redundancy_acknowledged: false,
            read_only_reason,
        })
    }

    /// Whether fstab says that something is mounted there all the time. An automount only
    /// mounts it when somebody looks.
    fn is_expected(&self, entry: &Entry) -> bool {
        let is_automount_ready = self
            .mounts
            .iter()
            .any(|mount| mount.mount_point == entry.mount_point && mount.kind == "autofs");

        !is_automount_ready && !entry.options.split(',').any(|option| option == "noauto")
    }

    /// Every RAID that lacks a disk. Each of its disks has it in its tree.
    pub fn degraded_raids(&self) -> Vec<DegradedRaid> {
        let mut found: Vec<DegradedRaid> = Vec::new();
        for (_, device) in self.mounted_devices() {
            let missing_disks = device.missing_disks.unwrap_or(0);
            if missing_disks == 0 || found.iter().any(|known| known.name == device.name) {
                continue;
            }
            found.push(DegradedRaid {
                name: device.name.clone(),
                level: device.kind.clone(),
                missing_disks,
            });
        }

        found
    }

    fn member(&self, path: &str) -> Member {
        let is_waiting_for_mount = self
            .entries
            .iter()
            .filter(|entry| {
                entry.mount_point != "/" && Path::new(path).starts_with(&entry.mount_point)
            })
            .any(|entry| !self.is_mounted(&entry.mount_point));
        let is_mounted = !is_waiting_for_mount && Path::new(path).is_dir();

        Member {
            path: path.to_owned(),
            disk: is_mounted
                .then(|| self.place(path))
                .flatten()
                .map(|place| place.disk.name.clone()),
            is_mounted,
            space: is_mounted.then(|| devices::space(path)).flatten(),
        }
    }

    fn place(&self, path: &str) -> Option<Place<'_>> {
        let mount_point = self
            .mounts
            .iter()
            .filter(|mount| Path::new(path).starts_with(&mount.mount_point))
            .max_by_key(|mount| mount.mount_point.len())?
            .mount_point
            .as_str();
        let (disk, device) = self
            .mounted_devices()
            .find(|(_, device)| device.mount_points().any(|point| point == mount_point))?;
        let raids: Vec<_> = disk
            .tree()
            .into_iter()
            .filter(|between| REDUNDANT_RAID.contains(&between.kind.as_str()))
            .filter(|raid| raid.tree().iter().any(|above| above.name == device.name))
            .collect();

        Some(Place {
            disk,
            is_on_redundant_raid: !raids.is_empty(),
            is_raid_complete: raids.iter().all(|raid| raid.missing_disks == Some(0)),
        })
    }
}

fn read_only_reason(
    entries: &[&Entry],
    running: Option<&Result<Settings, String>>,
) -> Option<String> {
    let Some(entry) = entries.first() else {
        return Some(
            "This pool is not in the list of mounts (fstab), so homepanel cannot change it."
                .to_owned(),
        );
    };
    if entries.len() > 1 {
        return Some(
            "This pool is in the list of mounts (fstab) more than once, so homepanel cannot tell which one counts."
                .to_owned(),
        );
    }

    match running {
        None => Some("The pool is not mounted, so a change could not be tested.".to_owned()),
        Some(Err(message)) => Some(format!("The pool does not answer. {message}")),
        Some(Ok(running)) => mergerfs::member_difference(entry, running),
    }
}

/// The agent has a mount namespace of its own, so this asks the first process, whose mounts
/// are the ones that the rest of the server uses. Only root may look there.
pub fn read_mounts() -> Result<Vec<Mount>, String> {
    let text = fs::read_to_string("/proc/1/mountinfo")
        .or_else(|_| fs::read_to_string("/proc/self/mountinfo"))
        .map_err(|error| format!("the list of mounts: {error}"))?;

    Ok(parse_mounts(&text))
}

pub fn parse_mounts(text: &str) -> Vec<Mount> {
    text.lines()
        .filter_map(|line| {
            let (mount, source) = line.split_once(" - ")?;
            Some(Mount {
                mount_point: fstab::unescape(mount.split(' ').nth(4)?),
                kind: source.split(' ').next()?.to_owned(),
            })
        })
        .collect()
}
