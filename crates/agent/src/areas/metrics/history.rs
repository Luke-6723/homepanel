use homepanel_protocol::areas::metrics::{
    Averages, History, HistoryPoint, HistoryRange, HistorySummary,
};
use rusqlite::{Connection, OptionalExtension, Row, params};

use crate::{database::DatabaseError, settings};

pub const MIGRATIONS: &[&str] = &["
    CREATE TABLE metrics_minutes (
        at INTEGER PRIMARY KEY,
        processor_percent REAL NOT NULL,
        memory_percent REAL NOT NULL,
        network_received REAL NOT NULL,
        network_sent REAL NOT NULL,
        disk_read REAL NOT NULL,
        disk_written REAL NOT NULL,
        processor_celsius REAL
    ) STRICT;
"];

pub const MAX_RETENTION_DAYS: u32 = 365;
const DEFAULT_RETENTION_DAYS: u32 = 30;
const RETENTION_DAYS: &str = "metrics.retention_days";

const MINUTE: i64 = 60;
const HOUR: i64 = 60 * MINUTE;
const DAY: i64 = 24 * HOUR;

/// The length of a range and of each of its points, in seconds.
pub fn dimensions(range: HistoryRange) -> (i64, i64) {
    match range {
        HistoryRange::Hour => (HOUR, MINUTE),
        HistoryRange::Day => (DAY, 5 * MINUTE),
        HistoryRange::Week => (7 * DAY, 30 * MINUTE),
        HistoryRange::Month => (30 * DAY, 2 * HOUR),
        HistoryRange::Year => (365 * DAY, DAY),
    }
}

pub fn retention_days(connection: &Connection) -> Result<u32, DatabaseError> {
    let stored = settings::read(connection, RETENTION_DAYS)?;

    Ok(stored.unwrap_or(DEFAULT_RETENTION_DAYS))
}

pub fn cutoff(days: u32, now: i64) -> i64 {
    now - i64::from(days) * DAY
}

pub fn loses_history(connection: &Connection, days: u32, now: i64) -> Result<bool, DatabaseError> {
    let oldest: Option<i64> =
        connection.query_row("SELECT MIN(at) FROM metrics_minutes", [], |row| row.get(0))?;

    Ok(oldest.is_some_and(|oldest| oldest < cutoff(days, now)))
}

pub fn change_retention(
    connection: &mut Connection,
    days: u32,
    now: i64,
) -> Result<(), DatabaseError> {
    let transaction = connection.transaction()?;
    settings::write(&transaction, RETENTION_DAYS, &days)?;
    remove_old(&transaction, days, now)?;
    transaction.commit()?;

    Ok(())
}

fn remove_old(connection: &Connection, days: u32, now: i64) -> Result<(), DatabaseError> {
    connection.execute(
        "DELETE FROM metrics_minutes WHERE at < ?1",
        params![cutoff(days, now)],
    )?;

    Ok(())
}

/// Adds one minute and removes the minutes that are too old.
pub fn add(
    connection: &mut Connection,
    point: &HistoryPoint,
    now: i64,
) -> Result<(), DatabaseError> {
    let averages = &point.averages;
    let transaction = connection.transaction()?;
    transaction.execute(
        "INSERT OR REPLACE INTO metrics_minutes (
            at, processor_percent, memory_percent, network_received, network_sent,
            disk_read, disk_written, processor_celsius
        ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        params![
            point.at,
            averages.processor_percent,
            averages.memory_percent,
            averages.network_received,
            averages.network_sent,
            averages.disk_read,
            averages.disk_written,
            averages.processor_celsius,
        ],
    )?;
    let days = retention_days(&transaction)?;
    remove_old(&transaction, days, now)?;
    transaction.commit()?;

    Ok(())
}

pub fn load(
    connection: &Connection,
    range: HistoryRange,
    now: i64,
) -> Result<History, DatabaseError> {
    let (length, seconds_per_point) = dimensions(range);
    let from = (now - length) / seconds_per_point * seconds_per_point;

    Ok(History {
        from,
        to: now,
        seconds_per_point,
        points: load_points(connection, from, now, seconds_per_point)?,
        summary: load_summary(connection, from, now)?,
        retention_days: retention_days(connection)?,
    })
}

fn load_points(
    connection: &Connection,
    from: i64,
    to: i64,
    seconds_per_point: i64,
) -> Result<Vec<HistoryPoint>, DatabaseError> {
    let mut statement = connection.prepare(
        "SELECT at / ?3 * ?3,
            AVG(processor_percent), AVG(memory_percent), AVG(network_received),
            AVG(network_sent), AVG(disk_read), AVG(disk_written), AVG(processor_celsius)
         FROM metrics_minutes WHERE at BETWEEN ?1 AND ?2 GROUP BY 1 ORDER BY 1",
    )?;
    let points = statement
        .query_map(params![from, to, seconds_per_point], |row| {
            Ok(HistoryPoint {
                at: row.get(0)?,
                averages: to_averages(row, 1)?,
            })
        })?
        .collect::<Result<_, _>>()?;

    Ok(points)
}

fn load_summary(
    connection: &Connection,
    from: i64,
    to: i64,
) -> Result<Option<HistorySummary>, DatabaseError> {
    let summary = connection
        .query_row(
            "SELECT
                AVG(processor_percent), AVG(memory_percent), AVG(network_received),
                AVG(network_sent), AVG(disk_read), AVG(disk_written), AVG(processor_celsius),
                MAX(processor_percent), MAX(memory_percent), MAX(network_received),
                MAX(network_sent), MAX(disk_read), MAX(disk_written), MAX(processor_celsius)
             FROM metrics_minutes WHERE at BETWEEN ?1 AND ?2 HAVING COUNT(*) > 0",
            params![from, to],
            |row| {
                Ok(HistorySummary {
                    average: to_averages(row, 0)?,
                    highest: to_averages(row, 7)?,
                })
            },
        )
        .optional()?;

    Ok(summary)
}

fn to_averages(row: &Row<'_>, first: usize) -> rusqlite::Result<Averages> {
    Ok(Averages {
        processor_percent: row.get(first)?,
        memory_percent: row.get(first + 1)?,
        network_received: row.get(first + 2)?,
        network_sent: row.get(first + 3)?,
        disk_read: row.get(first + 4)?,
        disk_written: row.get(first + 5)?,
        processor_celsius: row.get(first + 6)?,
    })
}
