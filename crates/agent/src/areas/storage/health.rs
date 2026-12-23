//! The disks' own reports, read with `smartctl` without ever waking one.

use std::{fs, time::Duration};

use homepanel_protocol::areas::storage::{Reading, Verdict};
use rusqlite::{Connection, params};
use serde_json::Value;

use crate::{command, database::DatabaseError};

const LIMIT: Duration = Duration::from_secs(60);
/// `smartctl` ends with this when it left a sleeping disk alone. It has no other use for
/// all bits at once.
const ASLEEP_STATUS: u64 = 255;
const USAGE_ERROR_BIT: u64 = 1;
const REALLOCATED: u64 = 5;
const PENDING: u64 = 197;

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Answer {
    Asleep,
    Read(Reading),
    /// Nothing usable this time. That says nothing about the disk's health.
    Nothing,
}

pub fn is_available() -> bool {
    [
        "/usr/sbin/smartctl",
        "/usr/bin/smartctl",
        "/usr/local/sbin/smartctl",
    ]
    .iter()
    .any(|path| fs::exists(path).unwrap_or(false))
}

pub fn ask(device: &str, now: i64) -> Answer {
    let standby = format!("standby,{ASLEEP_STATUS}");
    let arguments = ["--json=c", "-n", &standby, "-i", "-H", "-A", device];
    // Its exit status is a set of findings, and the report is complete either way.
    let report = match command::run("smartctl", &arguments, LIMIT) {
        Ok(report) | Err(report) => report,
    };

    interpret(&report, now)
}

pub fn interpret(report: &str, now: i64) -> Answer {
    let Ok(report) = serde_json::from_str::<Value>(report) else {
        return Answer::Nothing;
    };
    let Some(status) = report["smartctl"]["exit_status"].as_u64() else {
        return Answer::Nothing;
    };
    if status == ASLEEP_STATUS {
        return Answer::Asleep;
    }

    let has_no_support =
        status & USAGE_ERROR_BIT != 0 || report["smart_support"]["available"] == Value::Bool(false);
    let verdict = match report["smart_status"]["passed"].as_bool() {
        Some(true) => Verdict::Passed,
        Some(false) => Verdict::Failing,
        None if has_no_support => Verdict::Unsupported,
        None => return Answer::Nothing,
    };

    Answer::Read(Reading {
        at: now,
        verdict,
        celsius: report["temperature"]["current"].as_i64(),
        power_on_hours: report["power_on_time"]["hours"].as_u64(),
        reallocated_sectors: attribute(&report, REALLOCATED)
            .or_else(|| report["scsi_grown_defect_list"].as_u64()),
        pending_sectors: attribute(&report, PENDING),
    })
}

fn attribute(report: &Value, id: u64) -> Option<u64> {
    report["ata_smart_attributes"]["table"]
        .as_array()?
        .iter()
        .find(|attribute| attribute["id"].as_u64() == Some(id))?["raw"]["value"]
        .as_u64()
}

/// Counts what the disk has read and written. Asking for its health does not count.
pub fn activity(name: &str) -> Option<u64> {
    let counters = fs::read_to_string(format!("/sys/class/block/{name}/stat")).ok()?;
    let counters: Vec<u64> = counters
        .split_ascii_whitespace()
        .filter_map(|counter| counter.parse().ok())
        .collect();

    Some(counters.first()? + counters.get(4)?)
}

pub fn load_all(connection: &Connection) -> Result<Vec<(String, Reading)>, DatabaseError> {
    let mut statement = connection.prepare("SELECT disk, reading FROM storage_readings")?;
    let rows = statement.query_map([], |row| {
        Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
    })?;

    rows.map(|row| {
        let (disk, reading) = row?;
        Ok((disk, serde_json::from_str(&reading)?))
    })
    .collect()
}

pub fn save(connection: &Connection, disk: &str, reading: &Reading) -> Result<(), DatabaseError> {
    connection.execute(
        "INSERT INTO storage_readings (disk, reading) VALUES (?1, ?2)
         ON CONFLICT (disk) DO UPDATE SET reading = excluded.reading",
        params![disk, serde_json::to_string(reading)?],
    )?;

    Ok(())
}

/// Moves what is saved about a disk, unless there is something under its new name already.
pub fn rename(
    connection: &Connection,
    before: &str,
    after: &str,
    fact: &str,
) -> Result<(), DatabaseError> {
    connection.execute(
        "UPDATE OR IGNORE storage_readings SET disk = ?2 WHERE disk = ?1",
        params![before, after],
    )?;
    connection.execute(
        "UPDATE OR IGNORE storage_acknowledgements SET subject = ?2
         WHERE subject = ?1 AND fact = ?3",
        params![before, after, fact],
    )?;

    Ok(())
}
