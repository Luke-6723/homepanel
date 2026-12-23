use homepanel_protocol::{AgentError, Settings, SettingsChange};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Serialize, de::DeserializeOwned};

use crate::database::DatabaseError;

const SESSION_IDLE_HOURS: &str = "session_idle_hours";
const THEME: &str = "theme";
const MAX_SESSION_IDLE_HOURS: u32 = 720;

pub fn load(connection: &Connection) -> Result<Settings, DatabaseError> {
    let defaults = Settings::default();

    Ok(Settings {
        session_idle_hours: read(connection, SESSION_IDLE_HOURS)?
            .unwrap_or(defaults.session_idle_hours),
        theme: read(connection, THEME)?.unwrap_or(defaults.theme),
    })
}

pub fn validate(change: &SettingsChange) -> Result<(), AgentError> {
    let Some(hours) = change.session_idle_hours else {
        return Ok(());
    };
    if !(1..=MAX_SESSION_IDLE_HOURS).contains(&hours) {
        return Err(AgentError::InvalidInput(format!(
            "Choose between 1 and {MAX_SESSION_IDLE_HOURS} hours."
        )));
    }

    Ok(())
}

/// Saves the change and returns one description per setting whose value differs.
pub fn save(
    connection: &Connection,
    change: &SettingsChange,
) -> Result<Vec<(&'static str, String)>, DatabaseError> {
    let current = load(connection)?;
    let mut changes = Vec::new();

    if let Some(hours) = change.session_idle_hours
        && hours != current.session_idle_hours
    {
        write(connection, SESSION_IDLE_HOURS, &hours)?;
        let detail = format!("{} to {hours}", current.session_idle_hours);
        changes.push((SESSION_IDLE_HOURS, detail));
    }
    if let Some(theme) = change.theme
        && theme != current.theme
    {
        write(connection, THEME, &theme)?;
        let detail = format!("{:?} to {theme:?}", current.theme).to_lowercase();
        changes.push((THEME, detail));
    }

    Ok(changes)
}

/// Areas keep their own settings here too, under names that start with the area.
pub fn read<T: DeserializeOwned>(
    connection: &Connection,
    name: &str,
) -> Result<Option<T>, DatabaseError> {
    let value: Option<String> = connection
        .query_row(
            "SELECT value FROM settings WHERE name = ?1",
            params![name],
            |row| row.get(0),
        )
        .optional()?;
    let Some(value) = value else {
        return Ok(None);
    };

    Ok(Some(serde_json::from_str(&value)?))
}

pub fn write(
    connection: &Connection,
    name: &str,
    value: &impl Serialize,
) -> Result<(), DatabaseError> {
    connection.execute(
        "INSERT INTO settings (name, value) VALUES (?1, ?2)
         ON CONFLICT (name) DO UPDATE SET value = excluded.value",
        params![name, serde_json::to_string(value)?],
    )?;

    Ok(())
}
