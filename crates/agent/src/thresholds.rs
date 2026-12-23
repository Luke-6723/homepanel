use rusqlite::Connection;
use serde::{Deserialize, Serialize};

use crate::{database::DatabaseError, settings};

const SETTING: &str = "alerts.thresholds";

/// When a reading becomes a problem. The alerts area lets the user change these, and
/// the areas that take the readings load them for every check.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct Thresholds {
    pub disk_used_percent: u8,
    pub disk_celsius: u8,
    pub processor_celsius: u8,
}

impl Default for Thresholds {
    fn default() -> Self {
        Self {
            disk_used_percent: 90,
            disk_celsius: 50,
            processor_celsius: 85,
        }
    }
}

pub fn load(connection: &Connection) -> Result<Thresholds, DatabaseError> {
    let stored = settings::read(connection, SETTING)?;

    Ok(stored.unwrap_or_default())
}

pub fn save(connection: &Connection, thresholds: &Thresholds) -> Result<(), DatabaseError> {
    settings::write(connection, SETTING, thresholds)
}
