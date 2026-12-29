use std::{
    collections::HashMap,
    fs,
    path::Path,
    time::{Duration, Instant},
};

use crate::{areas::services::change::is_unit_name, command};

const UNIT_DIRECTORY: &str = "/etc/systemd/system";
const CGROUPS: &str = "/sys/fs/cgroup";
const PREFIX: &str = "actions.runner.";
const SUFFIX: &str = ".service";
const TIMEOUT: Duration = Duration::from_secs(10);
const PROPERTIES: &str =
    "--property=Id,ActiveState,ControlGroup,MemoryCurrent,MemoryPeak,MemoryMax,CPUUsageNSec";

/// What the service manager says about one runner at one moment.
#[derive(Clone, Debug)]
pub struct Usage {
    pub unit: String,
    pub is_active: bool,
    pub memory_bytes: Option<u64>,
    pub memory_peak_bytes: Option<u64>,
    pub memory_limit_bytes: Option<u64>,
    pub processor_nanoseconds: Option<u64>,
    pub memory_kills: u64,
    pub read_at: Instant,
}

impl Usage {
    /// Missing when the service was restarted in between, because its count starts again.
    pub fn busy_threads_since(&self, before: &Self) -> Option<f64> {
        let used = self
            .processor_nanoseconds?
            .checked_sub(before.processor_nanoseconds?)?;
        let elapsed = self.read_at.duration_since(before.read_at);
        if elapsed.is_zero() {
            return None;
        }

        Some(Duration::from_nanos(used).as_secs_f64() / elapsed.as_secs_f64())
    }
}

/// The names of the runners' services.
pub fn find() -> Vec<String> {
    find_in(Path::new(UNIT_DIRECTORY))
}

pub fn find_in(directory: &Path) -> Vec<String> {
    let Ok(files) = fs::read_dir(directory) else {
        return Vec::new();
    };
    let mut units: Vec<_> = files
        .flatten()
        .filter_map(|file| file.file_name().into_string().ok())
        .filter(|name| name.starts_with(PREFIX) && name.ends_with(SUFFIX) && is_unit_name(name))
        .collect();
    units.sort_by(|first, second| runner_name(first).cmp(runner_name(second)));

    units
}

/// The service is named after the repository and the runner. Dots are common in the name of
/// a repository, so the runner is what follows the last one.
pub fn runner_name(unit: &str) -> &str {
    let name = unit.strip_suffix(SUFFIX).unwrap_or(unit);

    name.rsplit_once('.').map_or(name, |(_, runner)| runner)
}

pub fn read_usages(units: &[String]) -> Result<Vec<Usage>, String> {
    if units.is_empty() {
        return Ok(Vec::new());
    }
    let mut arguments = vec!["show", PROPERTIES, "--"];
    arguments.extend(units.iter().map(String::as_str));
    let printed = command::run("systemctl", &arguments, TIMEOUT)?;
    let read_at = Instant::now();

    units
        .iter()
        .zip(parse(&printed))
        .map(|(unit, properties)| {
            if properties.get("Id") != Some(&unit.as_str()) {
                return Err(format!("systemctl did not describe {unit}."));
            }
            Ok(to_usage(unit, &properties, read_at))
        })
        .collect()
}

/// One block of `NAME=VALUE` lines for each unit, with an empty line in between.
pub fn parse(printed: &str) -> Vec<HashMap<&str, &str>> {
    printed
        .split("\n\n")
        .map(|block| {
            block
                .lines()
                .filter_map(|line| line.split_once('='))
                .collect()
        })
        .collect()
}

pub fn to_usage(unit: &str, properties: &HashMap<&str, &str>, read_at: Instant) -> Usage {
    // "[not set]" and "infinity" are not numbers.
    let number = |name: &str| properties.get(name)?.parse::<u64>().ok();
    let group = properties.get("ControlGroup").copied().unwrap_or_default();

    Usage {
        unit: unit.to_owned(),
        is_active: properties.get("ActiveState") == Some(&"active"),
        memory_bytes: number("MemoryCurrent"),
        memory_peak_bytes: number("MemoryPeak"),
        memory_limit_bytes: number("MemoryMax"),
        processor_nanoseconds: number("CPUUsageNSec"),
        memory_kills: read_memory_kills(group),
        read_at,
    }
}

/// A service that does not run has no control group, and so no count.
fn read_memory_kills(group: &str) -> u64 {
    if group.is_empty() {
        return 0;
    }
    let events = fs::read_to_string(format!("{CGROUPS}{group}/memory.events"));

    events.map_or(0, |events| memory_kills(&events))
}

pub fn memory_kills(events: &str) -> u64 {
    events
        .lines()
        .find_map(|line| line.strip_prefix("oom_kill "))
        .and_then(|count| count.parse().ok())
        .unwrap_or(0)
}
