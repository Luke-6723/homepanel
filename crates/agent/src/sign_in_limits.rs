use std::net::IpAddr;

use rusqlite::{Connection, OptionalExtension, params};

use crate::database::DatabaseError;

const MAX_FAILURES: i64 = 5;
const WINDOW_SECONDS: i64 = 10 * 60;
const BLOCK_SECONDS: i64 = 10 * 60;

pub enum Attempt {
    Allowed,
    Refused { retry_after_seconds: i64 },
}

/// Counts the attempt as a failure before the password is checked. Otherwise many
/// attempts sent at once would all pass before the first failure was stored.
pub fn begin(
    connection: &Connection,
    subjects: &[String],
    now: i64,
) -> Result<Attempt, DatabaseError> {
    connection.execute(
        "DELETE FROM sign_in_failures WHERE at <= ?1",
        params![now - WINDOW_SECONDS],
    )?;
    connection.execute("DELETE FROM sign_in_blocks WHERE until <= ?1", params![now])?;

    for subject in subjects {
        if let Some(retry_after_seconds) = refusal(connection, subject, now)? {
            return Ok(Attempt::Refused {
                retry_after_seconds,
            });
        }
    }
    for subject in subjects {
        connection.execute(
            "INSERT INTO sign_in_failures (subject, at) VALUES (?1, ?2)",
            params![subject, now],
        )?;
    }

    Ok(Attempt::Allowed)
}

/// Returns whether this failure started a block.
pub fn fail(connection: &Connection, subjects: &[String], now: i64) -> Result<bool, DatabaseError> {
    let mut is_blocked = false;

    for subject in subjects {
        if count_failures(connection, subject)? < MAX_FAILURES {
            continue;
        }
        connection.execute(
            "INSERT INTO sign_in_blocks (subject, until) VALUES (?1, ?2)
             ON CONFLICT (subject) DO NOTHING",
            params![subject, now + BLOCK_SECONDS],
        )?;
        is_blocked = true;
    }

    Ok(is_blocked)
}

pub fn succeed(connection: &Connection, subjects: &[String]) -> Result<(), DatabaseError> {
    for subject in subjects {
        connection.execute(
            "DELETE FROM sign_in_failures WHERE subject = ?1",
            params![subject],
        )?;
        connection.execute(
            "DELETE FROM sign_in_blocks WHERE subject = ?1",
            params![subject],
        )?;
    }

    Ok(())
}

fn refusal(connection: &Connection, subject: &str, now: i64) -> Result<Option<i64>, DatabaseError> {
    let blocked_until: Option<i64> = connection
        .query_row(
            "SELECT until FROM sign_in_blocks WHERE subject = ?1",
            params![subject],
            |row| row.get(0),
        )
        .optional()?;
    if let Some(until) = blocked_until {
        return Ok(Some(until - now));
    }
    if count_failures(connection, subject)? >= MAX_FAILURES {
        return Ok(Some(BLOCK_SECONDS));
    }

    Ok(None)
}

fn count_failures(connection: &Connection, subject: &str) -> Result<i64, DatabaseError> {
    let count = connection.query_row(
        "SELECT COUNT(*) FROM sign_in_failures WHERE subject = ?1",
        params![subject],
        |row| row.get(0),
    )?;

    Ok(count)
}

/// Devices change the second half of their IPv6 address all the time.
pub fn network_of(address: IpAddr) -> String {
    match address.to_canonical() {
        IpAddr::V4(address) => address.to_string(),
        IpAddr::V6(address) => {
            let [first, second, third, fourth, ..] = address.segments();
            format!("{first:x}:{second:x}:{third:x}:{fourth:x}::/64")
        }
    }
}
