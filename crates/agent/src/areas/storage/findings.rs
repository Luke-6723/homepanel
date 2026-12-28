//! Turns the state of the storage into problems that need attention.

use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    time::{Duration, Instant},
};

use homepanel_protocol::{
    Problem, ProblemKind, Severity,
    areas::storage::{DegradedRaid, Disk, Overview, Reading, Space, Verdict},
};

use super::mergerfs;
use crate::thresholds::Thresholds;

/// How far a reading must fall below its limit before the problem ends, so that one that
/// hovers around the limit does not come and go.
const CLEAR_BELOW_CELSIUS: i64 = 3;
const CLEAR_BELOW_PERCENT: i64 = 2;

/// Disks that need long to start are mounted a while after the agent runs, and systemd
/// itself waits 90 seconds for one.
const MISSING_GRACE: Duration = Duration::from_secs(3 * 60);
/// One failed question can be bad luck.
const FAILED_READS_LIMIT: i64 = 3;

/// Names the readings that are over their limit now, and what is known to be missing.
pub type OverLimit = BTreeSet<String>;

#[derive(Default)]
pub struct Memory {
    /// Kept across restarts of the agent, so that these problems do not end and come back.
    pub over_limit: OverLimit,
    missing_since: HashMap<String, Instant>,
}

pub fn find(
    overview: &Overview,
    thresholds: Thresholds,
    memory: &mut Memory,
    now: Instant,
) -> Vec<Problem> {
    let over_limit = &mut memory.over_limit;
    let mut problems = Vec::new();
    let mut still_over = OverLimit::new();
    let mut still_unknown = OverLimit::new();
    let mut is_over = |key: String, value: i64, limit: i64, margin: i64| {
        let was_over = over_limit.contains(&key);
        let is_over = value >= limit || (was_over && value > limit - margin);
        if is_over {
            still_over.insert(key);
        }
        is_over
    };

    for disk in &overview.disks {
        let subject = &subject(overview, disk);
        let key = format!("silent {subject}");
        let failed_reads = i64::from(disk.health.failed_reads);
        let is_silent = is_over(key, failed_reads, FAILED_READS_LIMIT, FAILED_READS_LIMIT);
        problems.extend(health_problem(disk, subject, is_silent));
        let Some(celsius) = disk
            .health
            .reading
            .as_ref()
            .and_then(|reading| reading.celsius)
        else {
            continue;
        };
        let key = format!("celsius {subject}");
        let limit = i64::from(celsius_limit(disk, thresholds));
        if is_over(key, celsius, limit, CLEAR_BELOW_CELSIUS) {
            problems.push(warning(
                ProblemKind::Temperature,
                subject,
                format!("{} is hot", title_of(disk)),
                format!("{celsius} °C. The limit is {limit} °C."),
            ));
        }
    }

    for (mount_point, space) in watched_spaces(overview) {
        let key = format!("used {mount_point}");
        let limit = i64::from(thresholds.disk_used_percent);
        let detail = match space.map(used_percent) {
            Some(percent) if is_over(key.clone(), percent, limit, CLEAR_BELOW_PERCENT) => {
                format!("{percent}% is used. The limit is {limit}%.")
            }
            // Not being able to look does not mean that there is room again.
            None if over_limit.contains(&key) => {
                still_unknown.insert(key);
                "It was almost full when it last answered. It does not answer now.".to_owned()
            }
            _ => continue,
        };
        problems.push(warning(
            ProblemKind::DiskSpace,
            mount_point,
            format!("{mount_point} is almost full"),
            detail,
        ));
    }

    for pool in &overview.pools {
        if !pool.has_redundancy && !pool.is_degraded && !pool.is_missing_redundancy_acknowledged {
            problems.push(warning(
                ProblemKind::NoRedundancy,
                &pool.mount_point,
                format!("The pool {} has no redundancy", pool.mount_point),
                "If a disk fails, the files on it are lost.".to_owned(),
            ));
        }
    }
    problems.extend(overview.degraded_raids.iter().map(raid_problem));

    let mut missing_since = HashMap::new();
    for (path, problem) in missing(overview) {
        let key = format!("missing {path}");
        let since = memory.missing_since.get(&path).copied().unwrap_or(now);
        missing_since.insert(path, since);
        if over_limit.contains(&key) || now.duration_since(since) >= MISSING_GRACE {
            still_over.insert(key);
            problems.push(problem);
        }
    }
    memory.missing_since = missing_since;
    still_over.append(&mut still_unknown);
    memory.over_limit = still_over;

    problems
}

fn celsius_limit(disk: &Disk, thresholds: Thresholds) -> u8 {
    if disk.is_rotational {
        return thresholds.disk_celsius;
    }

    thresholds.ssd_celsius
}

/// Every pool and member that should be mounted and is not, by its path.
fn missing(overview: &Overview) -> BTreeMap<String, Problem> {
    let mut found = BTreeMap::new();

    for pool in &overview.pools {
        if pool.is_missing {
            let path = &pool.mount_point;
            let title = format!("The pool {path} is not mounted");
            let detail = "Shares and programs that use it find an empty folder, and what they write there goes to the system disk.";
            found.insert(path.clone(), missing_problem(path, title, detail));
        }
        if !pool.is_missing && !pool.is_mounted {
            continue;
        }
        for member in &pool.members {
            // The line of a pool that is not mounted can hold patterns instead of paths.
            if member.is_mounted || mergerfs::has_pattern(&member.path) {
                continue;
            }
            let path = &member.path;
            let title = format!("{path} of the pool {} is not mounted", pool.mount_point);
            let detail = "The files on this member are missing from the pool. Its disk may have failed or been disconnected.";
            found
                .entry(path.clone())
                .or_insert_with(|| missing_problem(path, title, detail));
        }
    }

    found
}

fn missing_problem(path: &str, title: String, detail: &str) -> Problem {
    Problem {
        severity: Severity::Failed,
        ..warning(ProblemKind::StorageMissing, path, title, detail.to_owned())
    }
}

fn raid_problem(raid: &DegradedRaid) -> Problem {
    Problem {
        severity: Severity::Failed,
        ..warning(
            ProblemKind::DiskHealth,
            &raid.name,
            format!("The RAID {} is not complete", raid.name),
            format!(
                "Disks that are missing or not in sync yet: {}. If another one fails, its files may be lost.",
                raid.missing_disks
            ),
        )
    }
}

/// Pool members are left out, because mergerfs moves on to another one when one is full.
fn watched_spaces(overview: &Overview) -> impl Iterator<Item = (&str, Option<Space>)> {
    let is_member = |path: &str| {
        overview
            .pools
            .iter()
            .flat_map(|pool| &pool.members)
            .any(|member| member.path == path)
    };
    let filesystems = overview
        .filesystems
        .iter()
        .filter(move |filesystem| !is_member(&filesystem.mount_point))
        .map(|filesystem| (filesystem.mount_point.as_str(), filesystem.space));
    let pools = overview
        .pools
        .iter()
        .map(|pool| (pool.mount_point.as_str(), pool.space));

    filesystems.chain(pools)
}

/// As `df` counts: space that only root may use is not available.
fn used_percent(space: Space) -> i64 {
    let usable = u128::from(space.used) + u128::from(space.available);
    if usable == 0 {
        return 0;
    }

    i64::try_from(u128::from(space.used) * 100 / usable).unwrap_or(100)
}

fn health_problem(disk: &Disk, subject: &str, is_silent: bool) -> Option<Problem> {
    let reading = disk.health.reading.as_ref()?;
    if reading.verdict == Verdict::Failing {
        return Some(Problem {
            severity: Severity::Failed,
            ..warning(
                ProblemKind::DiskHealth,
                subject,
                format!("{} is failing", title_of(disk)),
                "The disk itself reports that it will fail soon. Copy its files elsewhere and replace it."
                    .to_owned(),
            )
        });
    }
    if is_silent && reading.verdict != Verdict::Unsupported {
        return Some(warning(
            ProblemKind::DiskHealth,
            subject,
            format!("{} does not report its health any more", title_of(disk)),
            "It is awake, but did not answer several times in a row. It may be failing or badly connected."
                .to_owned(),
        ));
    }
    if bad_sectors(reading) == 0 || disk.health.are_sectors_acknowledged {
        return None;
    }

    Some(warning(
        ProblemKind::DiskHealth,
        subject,
        format!("{} has bad sectors", title_of(disk)),
        format!(
            "Reallocated: {}. Pending: {}. A growing number means that the disk is wearing out.",
            reading.reallocated_sectors.unwrap_or(0),
            reading.pending_sectors.unwrap_or(0)
        ),
    ))
}

pub fn bad_sectors(reading: &Reading) -> u64 {
    let reallocated = reading.reallocated_sectors.unwrap_or(0);

    reallocated.saturating_add(reading.pending_sectors.unwrap_or(0))
}

/// The serial number, with the name as well when that is not the only disk that has it.
fn subject(overview: &Overview, disk: &Disk) -> String {
    let Some(serial) = &disk.serial else {
        return disk.name.clone();
    };
    let is_shared = overview
        .disks
        .iter()
        .any(|other| other.name != disk.name && other.serial.as_ref() == Some(serial));
    if is_shared {
        return format!("{serial} {}", disk.name);
    }

    serial.clone()
}

fn title_of(disk: &Disk) -> String {
    match &disk.model {
        Some(model) => format!("Disk {} ({model})", disk.name),
        None => format!("Disk {}", disk.name),
    }
}

fn warning(kind: ProblemKind, subject: &str, title: String, detail: String) -> Problem {
    Problem {
        kind,
        subject: subject.to_owned(),
        severity: Severity::Warning,
        title,
        detail,
    }
}
