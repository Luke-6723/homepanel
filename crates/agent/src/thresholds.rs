pub use homepanel_protocol::areas::alerts::Thresholds;
use rusqlite::Connection;

use crate::{database::DatabaseError, settings};

const SETTING: &str = "alerts.thresholds";

pub fn load(connection: &Connection) -> Result<Thresholds, DatabaseError> {
    let stored = settings::read(connection, SETTING)?;

    Ok(stored.unwrap_or_default())
}

pub fn save(connection: &Connection, thresholds: &Thresholds) -> Result<(), DatabaseError> {
    settings::write(connection, SETTING, thresholds)
}
