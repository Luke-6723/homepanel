//! Turns the state of the storage into problems that need attention.

use std::collections::BTreeSet;

use homepanel_protocol::{
    Problem, ProblemKind, Severity,
    areas::storage::{Disk, Overview, Reading, Space, Verdict},
};

use crate::thresholds::Thresholds;

/// How far a reading must fall below its limit before the problem ends, so that one that
/// hovers around the limit does not come and go.
const CLEAR_BELOW_CELSIUS: i64 = 3;
const CLEAR_BELOW_PERCENT: i64 = 2;

/// Names the readings that are over their limit now.
pub type OverLimit = BTreeSet<String>;

pub fn find(
    overview: &Overview,
    thresholds: Thresholds,
    over_limit: &mut OverLimit,
) -> Vec<Problem> {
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
        problems.extend(health_problem(disk));
        let Some(celsius) = disk
            .health
            .reading
            .as_ref()
            .and_then(|reading| reading.celsius)
        else {
            continue;
        };
        let key = format!("celsius {}", subject(disk));
        let limit = i64::from(thresholds.disk_celsius);
        if is_over(key, celsius, limit, CLEAR_BELOW_CELSIUS) {
            problems.push(warning(
                ProblemKind::Temperature,
                subject(disk),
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
        if !pool.has_redundancy && !pool.is_missing_redundancy_acknowledged {
            problems.push(warning(
                ProblemKind::NoRedundancy,
                &pool.mount_point,
                format!("The pool {} has no redundancy", pool.mount_point),
                "If a disk fails, the files on it are lost.".to_owned(),
            ));
        }
    }
    still_over.append(&mut still_unknown);
    *over_limit = still_over;

    problems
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

fn health_problem(disk: &Disk) -> Option<Problem> {
    let reading = disk.health.reading.as_ref()?;
    if reading.verdict == Verdict::Failing {
        return Some(Problem {
            severity: Severity::Failed,
            ..warning(
                ProblemKind::DiskHealth,
                subject(disk),
                format!("{} is failing", title_of(disk)),
                "The disk itself reports that it will fail soon. Copy its files elsewhere and replace it."
                    .to_owned(),
            )
        });
    }
    if bad_sectors(reading) == 0 || disk.health.are_sectors_acknowledged {
        return None;
    }

    Some(warning(
        ProblemKind::DiskHealth,
        subject(disk),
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

fn subject(disk: &Disk) -> &str {
    disk.serial.as_deref().unwrap_or(&disk.name)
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
