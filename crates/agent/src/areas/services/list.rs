use std::{
    collections::{BTreeMap, HashMap},
    sync::{Mutex, PoisonError},
    time::Duration,
};

use homepanel_protocol::areas::services::{Startup, Unit, UnitKind, UnitState};
use serde::{Deserialize, de::DeserializeOwned};

use super::access;
use crate::command;

const TIMEOUT: Duration = Duration::from_secs(20);
const TYPES: &str = "--type=service,timer,socket";
const MICROSECONDS_PER_SECOND: i64 = 1_000_000;

#[derive(Deserialize)]
struct LoadedUnit {
    unit: String,
    load: String,
    active: String,
    sub: String,
    description: String,
}

#[derive(Deserialize)]
struct UnitFile {
    unit_file: String,
    state: String,
}

#[derive(Deserialize)]
struct TimerRun {
    unit: String,
    next: Option<i64>,
    last: Option<i64>,
}

/// Reading every unit file is slow, and they rarely change.
#[derive(Default)]
pub struct UnitFileCache(Mutex<Option<HashMap<String, Startup>>>);

impl UnitFileCache {
    pub fn clear(&self) {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = None;
    }

    fn get(&self) -> Result<HashMap<String, Startup>, String> {
        let mut cached = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(files) = &*cached {
            return Ok(files.clone());
        }

        let files: Vec<UnitFile> = systemctl_json(&["list-unit-files", TYPES])?;
        let files: HashMap<_, _> = files
            .into_iter()
            .filter(|file| file.state != "alias" && !file.unit_file.contains("@."))
            .map(|file| (file.unit_file, to_startup(&file.state)))
            .collect();
        *cached = Some(files.clone());

        Ok(files)
    }
}

pub fn list(unit_files: &UnitFileCache) -> Result<Vec<Unit>, String> {
    let loaded: Vec<LoadedUnit> = systemctl_json(&["list-units", "--all", TYPES])?;
    let failed: Vec<LoadedUnit> = systemctl_json(&["list-units", "--failed"])?;
    let timers: Vec<TimerRun> = systemctl_json(&["list-timers", "--all"])?;
    let unit_files = unit_files.get()?;
    let roles = access::Roles::detect();

    let mut units = BTreeMap::new();
    for (name, startup) in &unit_files {
        units.insert(name.clone(), stopped_unit(name, *startup));
    }
    for loaded in loaded.into_iter().chain(failed) {
        if loaded.load == "not-found" && loaded.active == "inactive" {
            continue;
        }
        let startup = unit_files.get(&loaded.unit).copied();
        units.insert(loaded.unit.clone(), to_unit(loaded, startup));
    }
    for timer in timers {
        if let Some(unit) = units.get_mut(&timer.unit) {
            unit.next_run = to_seconds(timer.next);
            unit.last_run = to_seconds(timer.last);
        }
    }

    Ok(units
        .into_values()
        .map(|unit| Unit {
            access: roles.of(&unit.name),
            ..unit
        })
        .collect())
}

fn systemctl_json<T: DeserializeOwned>(arguments: &[&str]) -> Result<T, String> {
    let arguments = [arguments, &["--output=json", "--no-pager"]].concat();
    let printed = command::run("systemctl", &arguments, TIMEOUT)?;

    serde_json::from_str(&printed).map_err(|error| format!("systemctl: {error}"))
}

fn stopped_unit(name: &str, startup: Startup) -> Unit {
    Unit {
        name: name.to_owned(),
        kind: kind_of(name),
        description: String::new(),
        state: UnitState::Inactive,
        detail: "dead".to_owned(),
        startup,
        access: None,
        next_run: None,
        last_run: None,
    }
}

fn to_unit(loaded: LoadedUnit, startup: Option<Startup>) -> Unit {
    let mut unit = stopped_unit(&loaded.unit, startup.unwrap_or(Startup::Fixed));
    unit.state = to_state(&loaded.active);
    unit.detail = loaded.sub;
    if loaded.load == "masked" {
        unit.startup = Startup::Masked;
    }
    if loaded.description != loaded.unit {
        unit.description = loaded.description;
    }

    unit
}

pub fn kind_of(name: &str) -> UnitKind {
    match name.rsplit_once('.') {
        Some((_, "service")) => UnitKind::Service,
        Some((_, "timer")) => UnitKind::Timer,
        Some((_, "socket")) => UnitKind::Socket,
        _ => UnitKind::Other,
    }
}

fn to_state(active: &str) -> UnitState {
    match active {
        "active" => UnitState::Active,
        "inactive" => UnitState::Inactive,
        "failed" => UnitState::Failed,
        _ => UnitState::Changing,
    }
}

pub fn to_startup(state: &str) -> Startup {
    match state {
        "enabled" | "enabled-runtime" => Startup::Enabled,
        "disabled" | "indirect" | "linked" | "linked-runtime" => Startup::Disabled,
        "masked" | "masked-runtime" => Startup::Masked,
        _ => Startup::Fixed,
    }
}

/// The service manager gives 0 for a timer that has not run or is not planned.
fn to_seconds(microseconds: Option<i64>) -> Option<i64> {
    microseconds
        .filter(|time| *time > 0)
        .map(|time| time / MICROSECONDS_PER_SECOND)
}
