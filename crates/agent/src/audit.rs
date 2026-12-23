use homepanel_protocol::{AuditAction, AuditEntry, AuditPage, AuditResult};
use rusqlite::{Connection, Row, params};
use serde::{Serialize, de::DeserializeOwned};
use serde_json::Value;

use crate::database::DatabaseError;

const PAGE_SIZE: usize = 50;
const SECONDS_PER_DAY: i64 = 24 * 60 * 60;

/// Who asked for something, and from where.
#[derive(Clone, Debug)]
pub struct Actor {
    pub username: Option<String>,
    pub client_address: String,
}

pub struct NewEntry<'a> {
    pub at: i64,
    pub actor: &'a Actor,
    pub action: AuditAction,
    pub target: &'a str,
    pub result: AuditResult,
    pub detail: &'a str,
}

/// Callers must never put a secret in `target` or `detail`.
pub fn record(connection: &Connection, entry: &NewEntry<'_>) -> Result<(), DatabaseError> {
    connection.execute(
        "INSERT INTO audit (at, username, client_address, action, target, result, detail)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![
            entry.at,
            entry.actor.username,
            entry.actor.client_address,
            to_name(&entry.action)?,
            entry.target,
            to_name(&entry.result)?,
            entry.detail,
        ],
    )?;

    Ok(())
}

pub fn list(
    connection: &Connection,
    before: Option<i64>,
    now: i64,
) -> Result<AuditPage, DatabaseError> {
    let mut statement = connection.prepare(
        "SELECT id, at, username, client_address, action, target, result, detail
         FROM audit WHERE id < ?1 ORDER BY id DESC LIMIT ?2",
    )?;
    let mut rows = statement.query(params![before.unwrap_or(i64::MAX), PAGE_SIZE as i64 + 1])?;

    let mut entries = Vec::new();
    while let Some(row) = rows.next()? {
        entries.push(read_entry(row)?);
    }
    let has_more = entries.len() > PAGE_SIZE;
    entries.truncate(PAGE_SIZE);

    let failures_last_day = connection.query_row(
        "SELECT COUNT(*) FROM audit WHERE result = ?1 AND at > ?2",
        params![to_name(&AuditResult::Failed)?, now - SECONDS_PER_DAY],
        |row| row.get(0),
    )?;

    Ok(AuditPage {
        entries,
        has_more,
        failures_last_day,
    })
}

fn read_entry(row: &Row<'_>) -> Result<AuditEntry, DatabaseError> {
    Ok(AuditEntry {
        id: row.get(0)?,
        at: row.get(1)?,
        username: row.get(2)?,
        client_address: row.get(3)?,
        action: from_name(row.get(4)?)?,
        target: row.get(5)?,
        result: from_name(row.get(6)?)?,
        detail: row.get(7)?,
    })
}

pub(crate) fn to_name(value: &impl Serialize) -> Result<String, DatabaseError> {
    let name = serde_json::to_value(value)?;

    Ok(name.as_str().unwrap_or_default().to_owned())
}

pub(crate) fn from_name<T: DeserializeOwned>(name: String) -> Result<T, DatabaseError> {
    Ok(serde_json::from_value(Value::String(name))?)
}
