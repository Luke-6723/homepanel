use homepanel_protocol::{SessionSummary, SessionToken};
use rusqlite::{Connection, OptionalExtension, params};
use sha2::{Digest, Sha256};

use crate::database::DatabaseError;

const SECONDS_PER_HOUR: i64 = 60 * 60;
/// Writing on every request is needless when the period is counted in hours.
const TOUCH_INTERVAL_SECONDS: i64 = 60;

#[derive(Clone)]
pub struct Session {
    pub id: i64,
    pub username: String,
}

/// Only a hash of the token is stored, so a copy of the database cannot be used
/// to sign in.
pub fn create(
    connection: &Connection,
    token: &SessionToken,
    username: &str,
    client_address: &str,
    now: i64,
) -> Result<(), DatabaseError> {
    connection.execute(
        "INSERT INTO sessions (token_hash, username, client_address, created_at, last_used_at)
         VALUES (?1, ?2, ?3, ?4, ?4)",
        params![hash(token), username, client_address, now],
    )?;

    Ok(())
}

pub fn find(
    connection: &Connection,
    token: &SessionToken,
) -> Result<Option<Session>, DatabaseError> {
    let session = connection
        .query_row(
            "SELECT id, username FROM sessions WHERE token_hash = ?1",
            params![hash(token)],
            |row| {
                Ok(Session {
                    id: row.get(0)?,
                    username: row.get(1)?,
                })
            },
        )
        .optional()?;

    Ok(session)
}

/// Whether the session still exists, for work that goes on without new requests.
pub fn is_open(connection: &Connection, id: i64) -> Result<bool, DatabaseError> {
    let is_open = connection.query_row(
        "SELECT EXISTS (SELECT 1 FROM sessions WHERE id = ?1)",
        params![id],
        |row| row.get(0),
    )?;

    Ok(is_open)
}

pub fn touch(connection: &Connection, id: i64, now: i64) -> Result<(), DatabaseError> {
    connection.execute(
        "UPDATE sessions SET last_used_at = ?2 WHERE id = ?1 AND last_used_at <= ?3",
        params![id, now, now - TOUCH_INTERVAL_SECONDS],
    )?;

    Ok(())
}

pub fn list(
    connection: &Connection,
    current_id: i64,
) -> Result<Vec<SessionSummary>, DatabaseError> {
    let mut statement = connection.prepare(
        "SELECT id, username, client_address, created_at, last_used_at
         FROM sessions ORDER BY id = ?1 DESC, last_used_at DESC, id DESC",
    )?;
    let sessions = statement
        .query_map(params![current_id], |row| {
            let id = row.get(0)?;
            Ok(SessionSummary {
                id,
                username: row.get(1)?,
                client_address: row.get(2)?,
                created_at: row.get(3)?,
                last_used_at: row.get(4)?,
                is_current: id == current_id,
            })
        })?
        .collect::<Result<_, _>>()?;

    Ok(sessions)
}

/// Returns the username the session belonged to, or `None` if there was none.
pub fn end(connection: &Connection, id: i64) -> Result<Option<String>, DatabaseError> {
    let username = connection
        .query_row(
            "DELETE FROM sessions WHERE id = ?1 RETURNING username",
            params![id],
            |row| row.get(0),
        )
        .optional()?;

    Ok(username)
}

pub fn remove_expired(
    connection: &Connection,
    idle_hours: u32,
    now: i64,
) -> Result<(), DatabaseError> {
    connection.execute(
        "DELETE FROM sessions WHERE last_used_at <= ?1",
        params![now - i64::from(idle_hours) * SECONDS_PER_HOUR],
    )?;

    Ok(())
}

fn hash(token: &SessionToken) -> Vec<u8> {
    Sha256::digest(token.expose().as_bytes()).to_vec()
}
