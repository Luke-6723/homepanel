//! Which jobs are under way, kept in the database so that a job that ended together with
//! the agent is noticed at the next start.

use std::sync::Arc;

use homepanel_protocol::{AuditAction, AuditResult};
use rusqlite::{Connection, Row, params};

use crate::{
    audit::{self, Actor, NewEntry},
    database::{Database, DatabaseError},
    service::unix_time,
};

/// The table is one of those in `stacks`.
pub struct JobRecords {
    database: Arc<Database>,
}

pub struct InterruptedJob {
    id: i64,
    pub stack: String,
    pub title: String,
    pub started_at: i64,
    actor: Actor,
    is_recorded: bool,
}

impl JobRecords {
    pub fn new(database: Arc<Database>) -> Self {
        Self { database }
    }

    /// Replaces what was known about the stack, so that an old interruption is forgotten.
    pub fn begin(
        &self,
        actor: &Actor,
        stack: &str,
        title: &str,
        started_at: i64,
    ) -> Result<(), DatabaseError> {
        self.database.lock().execute(
            "INSERT OR REPLACE INTO docker_jobs
                (stack, title, started_at, username, client_address, is_interrupted)
             VALUES (?1, ?2, ?3, ?4, ?5, 0)",
            params![
                stack,
                title,
                started_at,
                actor.username,
                actor.client_address
            ],
        )?;

        Ok(())
    }

    pub fn end(&self, stack: &str) -> Result<(), DatabaseError> {
        self.database
            .lock()
            .execute("DELETE FROM docker_jobs WHERE stack = ?1", params![stack])?;

        Ok(())
    }

    /// Everything that is left at the start of the agent. A new one goes in the audit log.
    pub fn interrupted(&self) -> Result<Vec<InterruptedJob>, DatabaseError> {
        let mut connection = self.database.lock();
        let transaction = connection.transaction()?;
        let jobs = list(&transaction)?;
        for job in jobs.iter().filter(|job| !job.is_recorded) {
            let entry = NewEntry {
                at: unix_time(),
                actor: &job.actor,
                action: AuditAction::Perform,
                target: &job.title,
                result: AuditResult::Failed,
                detail: "homepanel stopped before it was done",
            };
            audit::record(&transaction, &entry)?;
            transaction.execute(
                "UPDATE docker_jobs SET is_interrupted = 1 WHERE id = ?1",
                params![job.id],
            )?;
        }
        transaction.commit()?;

        Ok(jobs)
    }
}

fn list(connection: &Connection) -> Result<Vec<InterruptedJob>, DatabaseError> {
    let mut statement = connection.prepare(
        "SELECT id, stack, title, started_at, username, client_address, is_interrupted
         FROM docker_jobs ORDER BY id",
    )?;
    let jobs = statement.query_map([], read)?;

    Ok(jobs.collect::<Result<_, _>>()?)
}

fn read(row: &Row<'_>) -> rusqlite::Result<InterruptedJob> {
    Ok(InterruptedJob {
        id: row.get(0)?,
        stack: row.get(1)?,
        title: row.get(2)?,
        started_at: row.get(3)?,
        actor: Actor {
            username: row.get(4)?,
            client_address: row.get(5)?,
        },
        is_recorded: row.get(6)?,
    })
}
