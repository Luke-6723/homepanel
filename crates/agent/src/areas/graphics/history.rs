use homepanel_protocol::areas::graphics::{History, HistoryPoint, HistoryRange, Reading};
use rusqlite::{Connection, params};

use crate::{areas::metrics::history as metrics_history, database::DatabaseError};

pub const MIGRATIONS: &[&str] = &["
    CREATE TABLE graphics_minutes (
        at INTEGER PRIMARY KEY,
        average_celsius REAL,
        highest_celsius REAL,
        fan_percent REAL,
        load_percent REAL,
        memory_used_bytes REAL
    ) STRICT;
"];

const MINUTE: i64 = 60;

#[derive(Default)]
struct Average {
    sum: f64,
    count: u32,
}

impl Average {
    fn add(&mut self, value: impl Into<f64>) {
        self.sum += value.into();
        self.count += 1;
    }

    fn value(&self) -> Option<f64> {
        if self.count == 0 {
            return None;
        }

        Some(self.sum / f64::from(self.count))
    }
}

#[derive(Default)]
pub struct Minute {
    at: i64,
    celsius: Average,
    highest_celsius: Option<f64>,
    fan_percent: Average,
    load_percent: Average,
    memory_used_bytes: Average,
}

impl Minute {
    pub fn start(now: i64) -> Self {
        Self {
            at: now / MINUTE * MINUTE,
            ..Self::default()
        }
    }

    pub fn has(&self, now: i64) -> bool {
        self.at == now / MINUTE * MINUTE
    }

    /// Without a card nothing is saved.
    pub fn is_empty(&self) -> bool {
        self.celsius.count == 0
    }

    pub fn add(&mut self, reading: &Reading) {
        self.celsius.add(reading.celsius);
        self.highest_celsius = Some(
            self.highest_celsius
                .unwrap_or(reading.celsius)
                .max(reading.celsius),
        );
        self.memory_used_bytes.add(reading.memory_used_bytes as f64);
        if let Some(percent) = reading.fan_percent {
            self.fan_percent.add(percent);
        }
        if let Some(percent) = reading.load_percent {
            self.load_percent.add(percent);
        }
    }
}

/// Adds one minute and removes those that are older than the history of all readings.
pub fn save(connection: &Connection, minute: &Minute) -> Result<(), DatabaseError> {
    connection.execute(
        "INSERT OR REPLACE INTO graphics_minutes
            (at, average_celsius, highest_celsius, fan_percent, load_percent, memory_used_bytes)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![
            minute.at,
            minute.celsius.value(),
            minute.highest_celsius,
            minute.fan_percent.value(),
            minute.load_percent.value(),
            minute.memory_used_bytes.value(),
        ],
    )?;
    let days = metrics_history::retention_days(connection)?;
    connection.execute(
        "DELETE FROM graphics_minutes WHERE at < ?1",
        params![metrics_history::cutoff(days, minute.at)],
    )?;

    Ok(())
}

pub fn load(
    connection: &Connection,
    range: HistoryRange,
    now: i64,
) -> Result<History, DatabaseError> {
    let (length, seconds_per_point) = metrics_history::dimensions(range);
    let from = (now - length) / seconds_per_point * seconds_per_point;
    let mut statement = connection.prepare(
        "SELECT at / ?3 * ?3, AVG(average_celsius), MAX(highest_celsius), AVG(fan_percent),
            AVG(load_percent), AVG(memory_used_bytes)
         FROM graphics_minutes WHERE at BETWEEN ?1 AND ?2 GROUP BY 1 ORDER BY 1",
    )?;
    let points = statement
        .query_map(params![from, now, seconds_per_point], |row| {
            Ok(HistoryPoint {
                at: row.get(0)?,
                average_celsius: row.get(1)?,
                highest_celsius: row.get(2)?,
                fan_percent: row.get(3)?,
                load_percent: row.get(4)?,
                memory_used_bytes: row.get(5)?,
            })
        })?
        .collect::<Result<_, _>>()?;

    Ok(History {
        from,
        to: now,
        seconds_per_point,
        points,
        retention_days: metrics_history::retention_days(connection)?,
    })
}
