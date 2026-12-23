use std::collections::VecDeque;

use homepanel_protocol::areas::{
    cooling::{History, HistoryPoint, HistoryRange},
    metrics,
};
use rusqlite::{Connection, params};

use super::controller::Sample;
use crate::{areas::metrics::history as metrics_history, database::DatabaseError};

/// The average temperature is already in `metrics_minutes`.
pub const MIGRATIONS: &[&str] = &["
    CREATE TABLE cooling_minutes (
        at INTEGER PRIMARY KEY,
        highest_celsius REAL,
        rpm REAL
    ) STRICT;
"];

const RECENT_SECONDS: i64 = 600;
const MINUTE: i64 = 60;

/// Minutes are too coarse to see a burst, so the last few are kept in memory.
#[derive(Default)]
pub struct Recent {
    points: VecDeque<HistoryPoint>,
}

impl Recent {
    pub fn add(&mut self, at: i64, sample: &Sample) {
        self.points.push_back(HistoryPoint {
            at,
            average_celsius: sample.average_celsius,
            highest_celsius: sample.celsius,
            rpm: sample.rpm.map(f64::from),
        });
        while self
            .points
            .front()
            .is_some_and(|point| point.at < at - RECENT_SECONDS)
        {
            self.points.pop_front();
        }
    }

    pub fn history(&self, now: i64, retention_days: u32) -> History {
        History {
            from: now - RECENT_SECONDS,
            to: now,
            // Ticks are a little over a second apart, so now and then a second has none.
            seconds_per_point: 2,
            points: self.points.iter().cloned().collect(),
            retention_days,
        }
    }
}

pub struct Minute {
    pub at: i64,
    highest_celsius: Option<f64>,
    rpm_sum: f64,
    rpm_count: u32,
}

impl Minute {
    pub fn start(now: i64) -> Self {
        Self {
            at: now / MINUTE * MINUTE,
            highest_celsius: None,
            rpm_sum: 0.0,
            rpm_count: 0,
        }
    }

    pub fn has(&self, now: i64) -> bool {
        self.at == now / MINUTE * MINUTE
    }

    pub fn add(&mut self, sample: &Sample) {
        if let Some(celsius) = sample.celsius {
            self.highest_celsius = Some(self.highest_celsius.unwrap_or(celsius).max(celsius));
        }
        if let Some(rpm) = sample.rpm {
            self.rpm_sum += f64::from(rpm);
            self.rpm_count += 1;
        }
    }

    fn rpm(&self) -> Option<f64> {
        if self.rpm_count == 0 {
            return None;
        }

        Some(self.rpm_sum / f64::from(self.rpm_count))
    }
}

/// Adds one minute and removes those that are older than the history of all readings.
pub fn save(connection: &Connection, minute: &Minute) -> Result<(), DatabaseError> {
    connection.execute(
        "INSERT OR REPLACE INTO cooling_minutes (at, highest_celsius, rpm) VALUES (?1, ?2, ?3)",
        params![minute.at, minute.highest_celsius, minute.rpm()],
    )?;
    let days = metrics_history::retention_days(connection)?;
    connection.execute(
        "DELETE FROM cooling_minutes WHERE at < ?1",
        params![metrics_history::cutoff(days, minute.at)],
    )?;

    Ok(())
}

/// The range of the stored history. The recent history is not stored.
pub fn stored_range(range: HistoryRange) -> Option<metrics::HistoryRange> {
    match range {
        HistoryRange::Recent => None,
        HistoryRange::Hour => Some(metrics::HistoryRange::Hour),
        HistoryRange::Day => Some(metrics::HistoryRange::Day),
        HistoryRange::Week => Some(metrics::HistoryRange::Week),
        HistoryRange::Month => Some(metrics::HistoryRange::Month),
        HistoryRange::Year => Some(metrics::HistoryRange::Year),
    }
}

pub fn load(
    connection: &Connection,
    range: metrics::HistoryRange,
    now: i64,
) -> Result<History, DatabaseError> {
    let (length, seconds_per_point) = metrics_history::dimensions(range);
    let from = (now - length) / seconds_per_point * seconds_per_point;

    Ok(History {
        from,
        to: now,
        seconds_per_point,
        points: load_points(connection, from, now, seconds_per_point)?,
        retention_days: metrics_history::retention_days(connection)?,
    })
}

fn load_points(
    connection: &Connection,
    from: i64,
    to: i64,
    seconds_per_point: i64,
) -> Result<Vec<HistoryPoint>, DatabaseError> {
    let mut statement = connection.prepare(
        "SELECT readings.at / ?3 * ?3,
            AVG(processor_celsius), MAX(highest_celsius), AVG(rpm)
         FROM metrics_minutes AS readings
         LEFT JOIN cooling_minutes AS cooling ON cooling.at = readings.at
         WHERE readings.at BETWEEN ?1 AND ?2 GROUP BY 1 ORDER BY 1",
    )?;
    let points = statement
        .query_map(params![from, to, seconds_per_point], |row| {
            Ok(HistoryPoint {
                at: row.get(0)?,
                average_celsius: row.get(1)?,
                highest_celsius: row.get(2)?,
                rpm: row.get(3)?,
            })
        })?
        .collect::<Result<_, _>>()?;

    Ok(points)
}
