use std::{
    fs::{OpenOptions, Permissions},
    os::unix::fs::{OpenOptionsExt, PermissionsExt},
    path::Path,
    sync::{Mutex, MutexGuard, PoisonError},
    time::Duration,
};

use rusqlite::{Connection, OptionalExtension, params};

const MIGRATIONS: &[&str] = &["
    CREATE TABLE settings (
        name TEXT PRIMARY KEY,
        value TEXT NOT NULL
    ) STRICT;

    CREATE TABLE sessions (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        token_hash BLOB NOT NULL UNIQUE,
        username TEXT NOT NULL,
        client_address TEXT NOT NULL,
        created_at INTEGER NOT NULL,
        last_used_at INTEGER NOT NULL
    ) STRICT;

    CREATE TABLE sign_in_failures (
        id INTEGER PRIMARY KEY,
        subject TEXT NOT NULL,
        at INTEGER NOT NULL
    ) STRICT;
    CREATE INDEX sign_in_failures_subject ON sign_in_failures (subject, at);

    CREATE TABLE sign_in_blocks (
        subject TEXT PRIMARY KEY,
        until INTEGER NOT NULL
    ) STRICT;

    CREATE TABLE audit (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        at INTEGER NOT NULL,
        username TEXT,
        client_address TEXT NOT NULL,
        action TEXT NOT NULL,
        target TEXT NOT NULL,
        result TEXT NOT NULL,
        detail TEXT NOT NULL
    ) STRICT;
    CREATE INDEX audit_result ON audit (result, at);
"];

#[derive(Debug, thiserror::Error)]
pub enum DatabaseError {
    #[error("{0}")]
    Io(#[from] std::io::Error),
    #[error("{0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("stored value cannot be read: {0}")]
    Json(#[from] serde_json::Error),
    #[error("the database was written by a newer homepanel (schema {0})")]
    TooNew(usize),
}

pub struct Database {
    connection: Mutex<Connection>,
}

impl Database {
    pub fn open(path: &Path) -> Result<Self, DatabaseError> {
        restrict_to_owner(path)?;

        let mut connection = Connection::open(path)?;
        connection.busy_timeout(Duration::from_secs(5))?;
        connection.pragma_update(None, "journal_mode", "WAL")?;
        migrate(&mut connection)?;

        Ok(Self {
            connection: Mutex::new(connection),
        })
    }

    pub fn lock(&self) -> MutexGuard<'_, Connection> {
        self.connection
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }
}

/// SQLite gives its journal files the same mode as the database file.
fn restrict_to_owner(path: &Path) -> std::io::Result<()> {
    let file = OpenOptions::new()
        .create(true)
        .append(true)
        .mode(0o600)
        .open(path)?;

    file.set_permissions(Permissions::from_mode(0o600))
}

impl Database {
    /// Brings the tables of one area up to date. Each step runs once, in order, so
    /// add steps at the end and never change one that has been released.
    pub fn migrate_area(&self, area: &str, steps: &[&str]) -> Result<(), DatabaseError> {
        let mut connection = self.lock();
        connection.execute_batch(
            "CREATE TABLE IF NOT EXISTS area_versions (
                area TEXT PRIMARY KEY,
                version INTEGER NOT NULL
            ) STRICT",
        )?;
        let version: Option<i64> = connection
            .query_row(
                "SELECT version FROM area_versions WHERE area = ?1",
                params![area],
                |row| row.get(0),
            )
            .optional()?;
        let applied = usize::try_from(version.unwrap_or(0)).unwrap_or(0);

        for (index, step) in steps.iter().enumerate().skip(applied) {
            let transaction = connection.transaction()?;
            transaction.execute_batch(step)?;
            transaction.execute(
                "INSERT INTO area_versions (area, version) VALUES (?1, ?2)
                 ON CONFLICT (area) DO UPDATE SET version = excluded.version",
                params![area, index as i64 + 1],
            )?;
            transaction.commit()?;
        }

        Ok(())
    }
}

fn migrate(connection: &mut Connection) -> Result<(), DatabaseError> {
    let version: i64 = connection.pragma_query_value(None, "user_version", |row| row.get(0))?;
    let applied = usize::try_from(version).unwrap_or(0);
    if applied > MIGRATIONS.len() {
        return Err(DatabaseError::TooNew(applied));
    }

    for (index, migration) in MIGRATIONS.iter().enumerate().skip(applied) {
        let transaction = connection.transaction()?;
        transaction.execute_batch(migration)?;
        transaction.pragma_update(None, "user_version", index as i64 + 1)?;
        transaction.commit()?;
    }

    Ok(())
}
