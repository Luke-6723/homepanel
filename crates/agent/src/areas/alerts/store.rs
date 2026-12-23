use std::net::IpAddr;

use homepanel_protocol::{
    AuditAction, AuditResult, Problem, ProblemKind,
    areas::alerts::{Alert, AlertEvent, Channel, Delivery, DeliveryStatus, HistoryPage},
};
use rusqlite::{Connection, OptionalExtension, params};

use super::{
    delivery::{DeliveryError, Target},
    discord::Discord,
    discord_app::DiscordApp,
    email::Email,
};
use crate::{
    audit::{from_name, to_name},
    database::DatabaseError,
    settings,
};

pub const DISCORD_APP: &str = "alerts.discord_app";
pub const DISCORD: &str = "alerts.discord";
pub const EMAIL: &str = "alerts.email";
const RULES: &str = "alerts.rules";
/// The audit entry of the newest sign-in that was checked. A step in `MIGRATIONS` uses it.
const LAST_SIGN_IN: &str = "alerts.last_sign_in";

pub const ALL_CHANNELS: [Channel; 3] = [Channel::DiscordApp, Channel::Discord, Channel::Email];

const PAGE_SIZE: usize = 50;
const SECONDS_PER_DAY: i64 = 24 * 60 * 60;
const HISTORY_SECONDS: i64 = 90 * SECONDS_PER_DAY;
/// After this long a message is no longer news.
const GIVE_UP_SECONDS: i64 = SECONDS_PER_DAY;
const FIRST_WAIT_SECONDS: i64 = 30;
const LONGEST_WAIT_SECONDS: i64 = 60 * 60;

pub const MIGRATIONS: &[&str] = &[
    "
    CREATE TABLE alert_problems (
        area TEXT NOT NULL,
        kind TEXT NOT NULL,
        subject TEXT NOT NULL,
        title TEXT NOT NULL,
        is_announced INTEGER NOT NULL,
        PRIMARY KEY (area, kind, subject)
    ) STRICT;

    CREATE TABLE alerts (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        at INTEGER NOT NULL,
        event TEXT NOT NULL,
        kind TEXT,
        subject TEXT NOT NULL,
        title TEXT NOT NULL,
        detail TEXT NOT NULL
    ) STRICT;

    CREATE TABLE alert_deliveries (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        alert_id INTEGER NOT NULL,
        channel TEXT NOT NULL,
        status TEXT NOT NULL,
        attempts INTEGER NOT NULL,
        next_attempt_at INTEGER NOT NULL,
        error TEXT
    ) STRICT;
    CREATE INDEX alert_deliveries_alert ON alert_deliveries (alert_id);
    CREATE INDEX alert_deliveries_status ON alert_deliveries (status, channel);

    CREATE TABLE alert_failures (
        channel TEXT PRIMARY KEY,
        error TEXT NOT NULL
    ) STRICT;

    CREATE TABLE alert_known_addresses (
        username TEXT NOT NULL,
        address TEXT NOT NULL,
        PRIMARY KEY (username, address)
    ) STRICT;
    INSERT OR IGNORE INTO alert_known_addresses (username, address)
        SELECT username, client_address FROM audit
        WHERE action = 'sign_in' AND result = 'succeeded' AND username IS NOT NULL
          AND client_address NOT LIKE '%:%';
",
    // Sign-ins from before this step were already checked.
    "
    INSERT OR REPLACE INTO settings (name, value)
        SELECT 'alerts.last_sign_in', CAST(COALESCE(MAX(id), 0) AS TEXT) FROM audit;
",
];

/// A problem that was there when its area last reported.
pub struct OpenProblem {
    pub kind: ProblemKind,
    pub subject: String,
    pub title: String,
    pub is_announced: bool,
}

pub struct SignIn {
    pub at: i64,
    pub username: String,
    pub address: IpAddr,
}

pub struct NewAlert<'a> {
    pub at: i64,
    pub event: AlertEvent,
    pub kind: Option<ProblemKind>,
    pub subject: &'a str,
    pub title: &'a str,
    pub detail: &'a str,
}

/// One message that has not arrived yet.
pub struct Waiting {
    pub id: i64,
    pub at: i64,
    pub event: AlertEvent,
    pub title: String,
    pub detail: String,
    attempts: u32,
}

pub enum Next {
    Due(Waiting),
    InSeconds(u64),
    Nothing,
}

pub use homepanel_protocol::areas::alerts::Rules;

pub fn rules(connection: &Connection) -> Result<Rules, DatabaseError> {
    Ok(settings::read(connection, RULES)?.unwrap_or_default())
}

pub fn save_rules(connection: &Connection, rules: &Rules) -> Result<(), DatabaseError> {
    settings::write(connection, RULES, rules)
}

pub fn target(connection: &Connection, channel: Channel) -> Result<Option<Target>, DatabaseError> {
    Ok(match channel {
        // Until somebody signed in with Discord there is nobody to write to.
        Channel::DiscordApp => settings::read::<DiscordApp>(connection, DISCORD_APP)?
            .filter(|app| app.recipient.is_some())
            .map(Target::DiscordApp),
        Channel::Discord => settings::read::<Discord>(connection, DISCORD)?.map(Target::Discord),
        Channel::Email => settings::read::<Email>(connection, EMAIL)?.map(Target::Email),
    })
}

pub fn channels(connection: &Connection) -> Result<Vec<Channel>, DatabaseError> {
    let mut channels = Vec::new();
    for channel in ALL_CHANNELS {
        if target(connection, channel)?.is_some() {
            channels.push(channel);
        }
    }

    Ok(channels)
}

/// After the settings of a channel changed, whatever waits is tried again at once.
pub fn restart_channel(
    connection: &Connection,
    channel: Channel,
    now: i64,
) -> Result<(), DatabaseError> {
    clear_failure(connection, channel)?;
    connection.execute(
        "UPDATE alert_deliveries SET next_attempt_at = ?1 WHERE channel = ?2 AND status = ?3",
        params![now, to_name(&channel)?, to_name(&DeliveryStatus::Waiting)?],
    )?;

    Ok(())
}

pub fn remove_channel(connection: &Connection, channel: Channel) -> Result<(), DatabaseError> {
    let name = match channel {
        Channel::DiscordApp => DISCORD_APP,
        Channel::Discord => DISCORD,
        Channel::Email => EMAIL,
    };
    connection.execute("DELETE FROM settings WHERE name = ?1", params![name])?;
    clear_failure(connection, channel)?;
    connection.execute(
        "UPDATE alert_deliveries SET status = ?1, error = ?2 WHERE channel = ?3 AND status = ?4",
        params![
            to_name(&DeliveryStatus::Failed)?,
            "This way of sending was removed before the message arrived.",
            to_name(&channel)?,
            to_name(&DeliveryStatus::Waiting)?,
        ],
    )?;

    Ok(())
}

pub fn failure(connection: &Connection, channel: Channel) -> Result<Option<String>, DatabaseError> {
    let error = connection
        .query_row(
            "SELECT error FROM alert_failures WHERE channel = ?1",
            params![to_name(&channel)?],
            |row| row.get(0),
        )
        .optional()?;

    Ok(error)
}

pub fn set_failure(
    connection: &Connection,
    channel: Channel,
    error: &str,
) -> Result<(), DatabaseError> {
    connection.execute(
        "INSERT INTO alert_failures (channel, error) VALUES (?1, ?2)
         ON CONFLICT (channel) DO UPDATE SET error = excluded.error",
        params![to_name(&channel)?, error],
    )?;

    Ok(())
}

pub fn clear_failure(connection: &Connection, channel: Channel) -> Result<(), DatabaseError> {
    connection.execute(
        "DELETE FROM alert_failures WHERE channel = ?1",
        params![to_name(&channel)?],
    )?;

    Ok(())
}

pub fn open_problems(
    connection: &Connection,
    area: &str,
) -> Result<Vec<OpenProblem>, DatabaseError> {
    let mut statement = connection
        .prepare("SELECT kind, subject, title, is_announced FROM alert_problems WHERE area = ?1")?;
    let mut rows = statement.query(params![area])?;

    let mut problems = Vec::new();
    while let Some(row) = rows.next()? {
        problems.push(OpenProblem {
            kind: from_name(row.get(0)?)?,
            subject: row.get(1)?,
            title: row.get(2)?,
            is_announced: row.get(3)?,
        });
    }

    Ok(problems)
}

pub fn save_problem(
    connection: &Connection,
    area: &str,
    problem: &Problem,
    is_announced: bool,
) -> Result<(), DatabaseError> {
    connection.execute(
        "INSERT INTO alert_problems (area, kind, subject, title, is_announced)
         VALUES (?1, ?2, ?3, ?4, ?5)
         ON CONFLICT (area, kind, subject)
         DO UPDATE SET title = excluded.title, is_announced = excluded.is_announced",
        params![
            area,
            to_name(&problem.kind)?,
            problem.subject,
            problem.title,
            is_announced,
        ],
    )?;

    Ok(())
}

pub fn remove_problem(
    connection: &Connection,
    area: &str,
    problem: &OpenProblem,
) -> Result<(), DatabaseError> {
    connection.execute(
        "DELETE FROM alert_problems WHERE area = ?1 AND kind = ?2 AND subject = ?3",
        params![area, to_name(&problem.kind)?, problem.subject],
    )?;

    Ok(())
}

/// Adds the alert to the history, with one delivery for every channel.
pub fn add_alert(
    connection: &Connection,
    alert: &NewAlert<'_>,
    channels: &[Channel],
) -> Result<(), DatabaseError> {
    let kind = alert.kind.as_ref().map(to_name).transpose()?;
    connection.execute(
        "INSERT INTO alerts (at, event, kind, subject, title, detail)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![
            alert.at,
            to_name(&alert.event)?,
            kind,
            alert.subject,
            alert.title,
            alert.detail,
        ],
    )?;
    let alert_id = connection.last_insert_rowid();
    for channel in channels {
        connection.execute(
            "INSERT INTO alert_deliveries (alert_id, channel, status, attempts, next_attempt_at)
             VALUES (?1, ?2, ?3, 0, ?4)",
            params![
                alert_id,
                to_name(channel)?,
                to_name(&DeliveryStatus::Waiting)?,
                alert.at,
            ],
        )?;
    }

    remove_old_history(connection, alert.at)
}

fn remove_old_history(connection: &Connection, now: i64) -> Result<(), DatabaseError> {
    let oldest = now - HISTORY_SECONDS;
    connection.execute(
        "DELETE FROM alert_deliveries
         WHERE alert_id IN (SELECT id FROM alerts WHERE at < ?1)",
        params![oldest],
    )?;
    connection.execute("DELETE FROM alerts WHERE at < ?1", params![oldest])?;

    Ok(())
}

/// The next message for a channel. Messages about one problem keep their order, and a
/// message that is refused does not hold up those about other problems.
pub fn next_delivery(
    connection: &Connection,
    channel: Channel,
    now: i64,
) -> Result<Next, DatabaseError> {
    let mut statement = connection.prepare(
        "SELECT delivery.id, delivery.attempts, delivery.next_attempt_at,
                alert.at, alert.event, alert.title, alert.detail
         FROM alert_deliveries AS delivery JOIN alerts AS alert ON alert.id = delivery.alert_id
         WHERE delivery.channel = ?1 AND delivery.status = ?2 AND NOT EXISTS (
             SELECT 1 FROM alert_deliveries AS earlier
             JOIN alerts AS other ON other.id = earlier.alert_id
             WHERE earlier.channel = ?1 AND earlier.status = ?2 AND earlier.id < delivery.id
               AND other.kind = alert.kind AND other.subject = alert.subject
         )
         ORDER BY delivery.next_attempt_at, delivery.id LIMIT 1",
    )?;
    let mut rows = statement.query(params![
        to_name(&channel)?,
        to_name(&DeliveryStatus::Waiting)?
    ])?;
    let Some(row) = rows.next()? else {
        return Ok(Next::Nothing);
    };

    let next_attempt_at: i64 = row.get(2)?;
    if next_attempt_at > now {
        // Not longer than one wait, in case the clock was wrong when this was planned.
        let seconds = (next_attempt_at - now).min(LONGEST_WAIT_SECONDS);
        return Ok(Next::InSeconds(seconds.unsigned_abs()));
    }

    Ok(Next::Due(Waiting {
        id: row.get(0)?,
        attempts: row.get(1)?,
        at: row.get(3)?,
        event: from_name(row.get(4)?)?,
        title: row.get(5)?,
        detail: row.get(6)?,
    }))
}

pub fn finish_delivery(
    connection: &Connection,
    delivery: &Waiting,
    result: &Result<(), DeliveryError>,
    now: i64,
) -> Result<(), DatabaseError> {
    let mut attempts = delivery.attempts.saturating_add(1);
    let mut next_attempt_at = now;
    let mut status = DeliveryStatus::Sent;
    let mut message = None;

    if let Err(error) = result {
        status = DeliveryStatus::Waiting;
        message = Some(&error.message);
        if let Some(seconds) = error.retry_after_seconds {
            attempts = delivery.attempts;
            next_attempt_at = now + seconds;
        } else {
            next_attempt_at = now + wait_after(attempts);
        }
        if now - delivery.at >= GIVE_UP_SECONDS {
            status = DeliveryStatus::Failed;
        }
    }

    connection.execute(
        "UPDATE alert_deliveries
         SET status = ?2, attempts = ?3, next_attempt_at = ?4, error = ?5
         WHERE id = ?1 AND status = ?6",
        params![
            delivery.id,
            to_name(&status)?,
            attempts,
            next_attempt_at,
            message,
            to_name(&DeliveryStatus::Waiting)?,
        ],
    )?;

    Ok(())
}

/// 30 seconds, then twice as long after every failure, up to an hour.
fn wait_after(attempts: u32) -> i64 {
    let doublings = attempts.saturating_sub(1).min(7);

    (FIRST_WAIT_SECONDS << doublings).min(LONGEST_WAIT_SECONDS)
}

/// The sign-ins since the last call. The audit log has them from the moment they happen,
/// so none is lost when the check fails or the agent restarts.
pub fn take_new_sign_ins(connection: &Connection) -> Result<Vec<SignIn>, DatabaseError> {
    let mut last: i64 = settings::read(connection, LAST_SIGN_IN)?.unwrap_or(0);
    let mut statement = connection.prepare_cached(
        "SELECT id, at, username, client_address FROM audit
         WHERE id > ?1 AND action = ?2 AND result = ?3 AND username IS NOT NULL
         ORDER BY id",
    )?;
    let mut rows = statement.query(params![
        last,
        to_name(&AuditAction::SignIn)?,
        to_name(&AuditResult::Succeeded)?
    ])?;

    let mut sign_ins = Vec::new();
    while let Some(row) = rows.next()? {
        last = row.get(0)?;
        let address: String = row.get(3)?;
        let Ok(address) = address.parse() else {
            tracing::error!("a sign-in in the audit log has no valid address");
            continue;
        };
        sign_ins.push(SignIn {
            at: row.get(1)?,
            username: row.get(2)?,
            address,
        });
    }
    if !sign_ins.is_empty() {
        settings::write(connection, LAST_SIGN_IN, &last)?;
    }

    Ok(sign_ins)
}

/// Remembers the address and returns whether it is the first time for this user.
pub fn remember_address(
    connection: &Connection,
    username: &str,
    address: &str,
) -> Result<bool, DatabaseError> {
    let added = connection.execute(
        "INSERT INTO alert_known_addresses (username, address) VALUES (?1, ?2)
         ON CONFLICT DO NOTHING",
        params![username, address],
    )?;

    Ok(added > 0)
}

pub fn history(connection: &Connection, before: Option<i64>) -> Result<HistoryPage, DatabaseError> {
    let mut statement = connection.prepare(
        "SELECT id, at, event, title, detail FROM alerts
         WHERE id < ?1 ORDER BY id DESC LIMIT ?2",
    )?;
    let mut rows = statement.query(params![before.unwrap_or(i64::MAX), PAGE_SIZE as i64 + 1])?;

    let mut alerts = Vec::new();
    while let Some(row) = rows.next()? {
        let id = row.get(0)?;
        alerts.push(Alert {
            id,
            at: row.get(1)?,
            event: from_name(row.get(2)?)?,
            title: row.get(3)?,
            detail: row.get(4)?,
            deliveries: deliveries(connection, id)?,
        });
    }
    let has_more = alerts.len() > PAGE_SIZE;
    alerts.truncate(PAGE_SIZE);

    Ok(HistoryPage { alerts, has_more })
}

fn deliveries(connection: &Connection, alert_id: i64) -> Result<Vec<Delivery>, DatabaseError> {
    let mut statement = connection.prepare_cached(
        "SELECT channel, status, attempts, next_attempt_at, error
         FROM alert_deliveries WHERE alert_id = ?1 ORDER BY id",
    )?;
    let mut rows = statement.query(params![alert_id])?;

    let mut deliveries = Vec::new();
    while let Some(row) = rows.next()? {
        let status = from_name(row.get(1)?)?;
        let next_attempt_at: i64 = row.get(3)?;
        deliveries.push(Delivery {
            channel: from_name(row.get(0)?)?,
            status,
            attempts: row.get(2)?,
            next_attempt_at: (status == DeliveryStatus::Waiting).then_some(next_attempt_at),
            error: row.get(4)?,
        });
    }

    Ok(deliveries)
}
