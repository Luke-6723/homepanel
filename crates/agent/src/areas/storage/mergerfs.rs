//! A mergerfs pool as its line in fstab describes it and as it runs now. A running pool is
//! changed through its control file, so that nothing using it is interrupted.

use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
    time::Duration,
};

use rustix::fs::{XattrFlags, getxattr, setxattr};

use super::{devices, fstab};
use crate::{command, config_writer::ConfigTarget};

const RELOAD_LIMIT: Duration = Duration::from_secs(60);
const ATTRIBUTE_LIMIT: usize = 64 * 1024;
const CREATE_POLICY: &str = "category.create";
const MINIMUM_FREE: &str = "minfreespace";
const DEFAULT_POLICY: &str = "epmfs";
const DEFAULT_MINIMUM_FREE: u64 = 4 << 30;
const ORDER_OPTIONS: [&str; 3] = [
    "x-systemd.requires",
    "x-systemd.requires-mounts-for",
    "x-systemd.after",
];

/// mergerfs crashes, and takes the pool with it, when it is given an unknown policy.
const POLICIES: [&str; 14] = [
    "mfs", "lus", "lfs", "pfrd", "rand", "ff", "epmfs", "eplus", "eplfs", "eppfrd", "epff",
    "msplus", "mspmfs", "msppfrd",
];

/// One folder of a pool, with settings of its own such as `RO`.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Branch {
    pub path: String,
    settings: Option<String>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Settings {
    pub branches: Vec<Branch>,
    pub create_policy: String,
    pub minimum_free_bytes: u64,
}

pub fn is_pool(kind: &str) -> bool {
    ["fuse.mergerfs", "mergerfs"].contains(&kind)
}

pub fn is_known_policy(policy: &str) -> bool {
    POLICIES.contains(&policy)
}

pub fn has_pattern(source: &str) -> bool {
    source.contains(['*', '?', '['])
}

pub fn parse_branches(source: &str) -> Vec<Branch> {
    source
        .split(':')
        .filter(|branch| !branch.is_empty())
        .map(|branch| {
            let (path, settings) = match branch.split_once('=') {
                Some((path, settings)) => (path, Some(settings.to_owned())),
                None => (branch, None),
            };
            Branch {
                path: without_end_slash(path),
                settings,
            }
        })
        .collect()
}

/// Whether a path can be written as a member of a pool. These characters separate members
/// and options, or make a pattern.
pub fn is_possible_member(path: &str) -> bool {
    !path.contains([':', '=', ',', '*', '?', '[', '\\'])
}

fn without_end_slash(path: &str) -> String {
    match path.trim_end_matches('/') {
        "" => "/".to_owned(),
        trimmed => trimmed.to_owned(),
    }
}

fn format_branches(branches: &[Branch]) -> String {
    let parts: Vec<_> = branches
        .iter()
        .map(|branch| match &branch.settings {
            Some(settings) => format!("{}={settings}", branch.path),
            None => branch.path.clone(),
        })
        .collect();

    parts.join(":")
}

pub fn parse_size(text: &str) -> Option<u64> {
    let digits = text.trim_end_matches(|letter: char| letter.is_ascii_alphabetic());
    let shift = match text[digits.len()..].to_ascii_uppercase().as_str() {
        "" | "B" => 0,
        "K" => 10,
        "M" => 20,
        "G" => 30,
        "T" => 40,
        _ => return None,
    };

    digits.parse::<u64>().ok()?.checked_mul(1 << shift)
}

pub fn format_size(bytes: u64) -> String {
    for (shift, unit) in [(30, "G"), (20, "M"), (10, "K")] {
        if bytes > 0 && bytes.is_multiple_of(1 << shift) {
            return format!("{}{unit}", bytes >> shift);
        }
    }

    bytes.to_string()
}

impl Settings {
    /// Options that the line leaves out have the value that `defaults` holds.
    pub fn from_entry(entry: &fstab::Entry, defaults: Option<&Self>) -> Self {
        let mut branches = parse_branches(&entry.source);
        let mut create_policy = DEFAULT_POLICY.to_owned();
        let mut minimum_free_bytes = DEFAULT_MINIMUM_FREE;
        if let Some(defaults) = defaults {
            create_policy.clone_from(&defaults.create_policy);
            minimum_free_bytes = defaults.minimum_free_bytes;
            if has_pattern(&entry.source) {
                branches.clone_from(&defaults.branches);
            }
        }
        if let Some(policy) = fstab::option(&entry.options, CREATE_POLICY) {
            policy.clone_into(&mut create_policy);
        }
        if let Some(size) = fstab::option(&entry.options, MINIMUM_FREE).and_then(parse_size) {
            minimum_free_bytes = size;
        }

        Self {
            branches,
            create_policy,
            minimum_free_bytes,
        }
    }

    pub fn read_running(mount_point: &str) -> Result<Self, String> {
        let minimum_free = read_attribute(mount_point, MINIMUM_FREE)?;

        Ok(Self {
            branches: parse_branches(&read_attribute(mount_point, "branches")?),
            create_policy: read_attribute(mount_point, CREATE_POLICY)?,
            minimum_free_bytes: parse_size(&minimum_free)
                .ok_or_else(|| format!("mergerfs reports an unknown size: {minimum_free}"))?,
        })
    }

    fn paths(&self) -> Vec<PathBuf> {
        self.branches
            .iter()
            .map(|branch| {
                fs::canonicalize(&branch.path).unwrap_or_else(|_| PathBuf::from(&branch.path))
            })
            .collect()
    }

    fn matches(&self, other: &Self) -> bool {
        self.create_policy == other.create_policy
            && self.minimum_free_bytes == other.minimum_free_bytes
            && self.paths() == other.paths()
    }
}

/// Says how the members of a running pool differ from its line in fstab. Any change makes
/// the pool follow that line, so a member that only the running pool has would be lost.
pub fn member_difference(entry: &fstab::Entry, running: &Settings) -> Option<String> {
    if has_pattern(&entry.source) {
        return None;
    }
    let listed = BTreeSet::from_iter(Settings::from_entry(entry, None).paths());
    let used = BTreeSet::from_iter(running.paths());

    let mut parts = Vec::new();
    for (place, only_there) in [
        ("the running pool", used.difference(&listed)),
        ("fstab", listed.difference(&used)),
    ] {
        let paths: Vec<_> = only_there.map(|path| path.display().to_string()).collect();
        if !paths.is_empty() {
            parts.push(format!("Only in {place}: {}.", paths.join(", ")));
        }
    }
    if parts.is_empty() {
        return None;
    }

    Some(format!(
        "The running pool has other members than its line in fstab, so a change here could detach one. {} Make them the same first.",
        parts.join(" ")
    ))
}

/// The text of fstab with new settings for one pool.
pub fn with_settings(
    text: &str,
    entry: &fstab::Entry,
    create_policy: Option<&str>,
    minimum_free_bytes: Option<u64>,
) -> String {
    let mut options = entry.options.clone();
    if let Some(policy) = create_policy {
        options = fstab::set_option(&options, CREATE_POLICY, policy);
    }
    if let Some(bytes) = minimum_free_bytes {
        options = fstab::set_option(&options, MINIMUM_FREE, &format_size(bytes));
    }

    fstab::replace(text, entry, &entry.source, &options)
}

/// The text of fstab with one more member. The pool also has to wait for it at startup, or
/// files could land in the empty folder below the mount.
pub fn with_member(text: &str, entry: &fstab::Entry, running: &Settings, path: &str) -> String {
    let mut branches = Settings::from_entry(entry, Some(running)).branches;
    let mut names: Vec<_> = ORDER_OPTIONS
        .into_iter()
        .filter(|name| {
            branches
                .iter()
                .any(|branch| waits_for(&entry.options, name, &branch.path))
        })
        .collect();
    if names.is_empty() {
        names.push("x-systemd.after");
    }
    let mut options = entry.options.clone();
    for name in names {
        if !waits_for(&options, name, path) {
            options = format!("{options},{name}={path}");
        }
    }
    branches.push(Branch {
        path: path.to_owned(),
        settings: None,
    });

    fstab::replace(text, entry, &format_branches(&branches), &options)
}

pub fn without_member(text: &str, entry: &fstab::Entry, running: &Settings, path: &str) -> String {
    let mut branches = Settings::from_entry(entry, Some(running)).branches;
    branches.retain(|branch| branch.path != path);
    let options: Vec<_> = entry
        .options
        .split(',')
        .filter(|option| {
            !ORDER_OPTIONS
                .iter()
                .any(|name| *option == format!("{name}={path}"))
        })
        .collect();

    fstab::replace(text, entry, &format_branches(&branches), &options.join(","))
}

fn waits_for(options: &str, name: &str, path: &str) -> bool {
    options
        .split(',')
        .any(|option| option == format!("{name}={path}"))
}

fn control_file(mount_point: &str) -> PathBuf {
    Path::new(mount_point).join(".mergerfs")
}

fn read_attribute(mount_point: &str, name: &str) -> Result<String, String> {
    let mut value = vec![0; ATTRIBUTE_LIMIT];
    let attribute = format!("user.mergerfs.{name}");
    let length = getxattr(control_file(mount_point), attribute, value.as_mut_slice())
        .map_err(|error| format!("mergerfs does not tell its {name}: {error}"))?;
    value.truncate(length);

    String::from_utf8(value).map_err(|_| format!("mergerfs reports an unreadable {name}"))
}

fn write_attribute(mount_point: &str, name: &str, value: &str) -> Result<(), String> {
    setxattr(
        control_file(mount_point),
        format!("user.mergerfs.{name}"),
        value.as_bytes(),
        XattrFlags::empty(),
    )
    .map_err(|error| format!("mergerfs refused {name}={value}: {error}"))
}

/// Tells systemd that fstab changed, so that the next start uses the new version.
pub fn reload_systemd() -> Result<(), String> {
    command::run("systemctl", &["daemon-reload"], RELOAD_LIMIT).map(drop)
}

/// Makes a running pool match its line in fstab, whichever version of the file is in
/// place. After a failed change that is the original again.
pub struct PoolTarget {
    pub fstab: PathBuf,
    pub mount_point: String,
    pub before: Settings,
}

impl PoolTarget {
    fn wanted(&self) -> Result<Settings, String> {
        let text = fs::read_to_string(&self.fstab).map_err(|error| error.to_string())?;
        let entry = fstab::parse(&text)
            .into_iter()
            .find(|entry| entry.mount_point == self.mount_point && is_pool(&entry.kind))
            .ok_or_else(|| format!("{} is no longer in the file.", self.mount_point))?;

        Ok(Settings::from_entry(&entry, Some(&self.before)))
    }
}

impl ConfigTarget for PoolTarget {
    fn validate(&self, candidate: &Path) -> Result<(), String> {
        fstab::verify(&self.fstab, candidate)
    }

    fn apply(&self) -> Result<(), String> {
        let wanted = self.wanted()?;
        let running = Settings::read_running(&self.mount_point)?;

        if wanted.create_policy != running.create_policy {
            if !is_known_policy(&wanted.create_policy) {
                return Err(format!("{} is not a known policy.", wanted.create_policy));
            }
            write_attribute(&self.mount_point, CREATE_POLICY, &wanted.create_policy)?;
        }
        if wanted.minimum_free_bytes != running.minimum_free_bytes {
            let bytes = wanted.minimum_free_bytes.to_string();
            write_attribute(&self.mount_point, MINIMUM_FREE, &bytes)?;
        }
        if wanted.paths() != running.paths() {
            let branches = format_branches(&wanted.branches);
            write_attribute(&self.mount_point, "branches", &branches)?;
        }

        reload_systemd()
    }

    fn check_health(&self) -> Result<(), String> {
        let wanted = self.wanted()?;
        let running = Settings::read_running(&self.mount_point)?;
        if !wanted.matches(&running) {
            return Err("mergerfs did not take over the new settings.".to_owned());
        }
        if devices::space(&self.mount_point).is_none() {
            return Err("The pool does not answer.".to_owned());
        }

        Ok(())
    }
}
