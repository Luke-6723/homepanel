use std::{sync::Arc, thread, time::Duration};

use homepanel_protocol::{
    AgentError,
    areas::services::{AccessRole, ChangeOutcome, UnitAction, UnitChange, UnitKind},
};

use super::{access, list::kind_of};
use crate::{areas::Context, command, database::Database};

const LOOKUP_TIMEOUT: Duration = Duration::from_secs(20);
/// Less than the web service waits for an answer.
const CHANGE_TIMEOUT: Duration = Duration::from_secs(110);
/// Lets the answer reach the browser before its connection is cut.
const SCHEDULE_DELAY: Duration = Duration::from_secs(1);
const MAX_NAME_BYTES: usize = 255;

struct Words {
    verb: &'static str,
    past: &'static str,
}

fn words(action: UnitAction) -> Words {
    let (verb, past) = match action {
        UnitAction::Start => ("start", "started"),
        UnitAction::Stop => ("stop", "stopped"),
        UnitAction::Restart => ("restart", "restarted"),
        UnitAction::Enable => ("enable", "enabled"),
        UnitAction::Disable => ("disable", "disabled"),
    };

    Words { verb, past }
}

pub fn change(
    context: &Context<'_>,
    database: &Arc<Database>,
    request: &UnitChange,
) -> Result<ChangeOutcome, AgentError> {
    check_name(&request.unit)?;
    let unit = find_real_name(&request.unit)?;
    let role = access::Roles::detect().of(&unit);
    if role.is_some() && is_risky(request.action) && !request.is_access_risk_accepted {
        return Err(AgentError::InvalidInput(format!(
            "You may lose access to this server without {unit}. Confirm that first."
        )));
    }

    if cuts_connection(role, request.action) {
        schedule(context, database, unit, request.action);
        return Ok(ChangeOutcome::Scheduled);
    }

    let outcome = run(&unit, request.action, &[]);
    context.record(&phrase(&unit, request.action), &outcome);

    outcome.map(|()| ChangeOutcome::Done)
}

/// Only names of units that this area may change. Nothing that starts with a dash, a
/// path or a pattern gets through.
pub fn check_name(name: &str) -> Result<(), AgentError> {
    if is_unit_name(name) && !name.contains("@.") && kind_of(name) != UnitKind::Other {
        return Ok(());
    }

    Err(AgentError::InvalidInput(
        "That is not the name of a service, timer or socket.".to_owned(),
    ))
}

pub fn is_unit_name(name: &str) -> bool {
    let is_allowed = |character: char| {
        character.is_ascii_alphanumeric() || matches!(character, ':' | '_' | '.' | '\\' | '@' | '-')
    };
    let starts_well = name
        .chars()
        .next()
        .is_some_and(|first| first.is_ascii_alphanumeric() || first == '_');

    starts_well && name.len() <= MAX_NAME_BYTES && name.chars().all(is_allowed)
}

/// A unit can have other names. Without this, one of them would avoid the warning.
fn find_real_name(name: &str) -> Result<String, AgentError> {
    let arguments = ["show", "--property=Id,LoadState", "--", name];
    let printed = command::run("systemctl", &arguments, LOOKUP_TIMEOUT).map_err(|detail| {
        AgentError::ToolFailed {
            message: format!("{name} could not be looked up."),
            detail,
        }
    })?;
    let property = |key: &str| {
        printed
            .lines()
            .find_map(|line| line.strip_prefix(key)?.strip_prefix('='))
    };

    match (property("Id"), property("LoadState")) {
        (Some(id), Some(state)) if state != "not-found" => Ok(id.to_owned()),
        _ => Err(AgentError::NotFound(format!(
            "There is no unit called {name}."
        ))),
    }
}

fn is_risky(action: UnitAction) -> bool {
    matches!(
        action,
        UnitAction::Stop | UnitAction::Restart | UnitAction::Disable
    )
}

/// Open SSH connections survive a restart of SSH, and the panel does not use it.
fn cuts_connection(role: Option<AccessRole>, action: UnitAction) -> bool {
    let interrupts = matches!(action, UnitAction::Stop | UnitAction::Restart);

    interrupts && role.is_some_and(|role| role != AccessRole::Ssh)
}

fn schedule(context: &Context<'_>, database: &Arc<Database>, unit: String, action: UnitAction) {
    let actor = context.actor.clone();
    let username = context.username.to_owned();
    let session_id = context.session_id;
    let database = Arc::clone(database);
    let phrase = phrase(&unit, action);
    let is_own_unit = access::own_unit().as_deref() == Some(unit.as_str());

    thread::spawn(move || {
        thread::sleep(SCHEDULE_DELAY);
        let context = Context {
            actor: &actor,
            username: &username,
            session_id,
            database: &database,
        };
        if is_own_unit {
            // This process ends before it could learn the result, and waiting for the
            // result would keep it from ending.
            context.record(&phrase, &Ok(()));
            let _ = run(&unit, action, &["--no-block"]);
            return;
        }
        context.record(&phrase, &run(&unit, action, &[]));
    });
}

fn phrase(unit: &str, action: UnitAction) -> String {
    format!("{} {unit}", words(action).verb)
}

fn run(unit: &str, action: UnitAction, options: &[&str]) -> Result<(), AgentError> {
    let Words { verb, past } = words(action);
    let arguments = [&[verb, "--no-ask-password"], options, &["--", unit]].concat();

    command::run("systemctl", &arguments, CHANGE_TIMEOUT)
        .map(|_| ())
        .map_err(|detail| {
            tracing::warn!("could not {verb} {unit}: {detail}");
            AgentError::ToolFailed {
                message: format!("{unit} could not be {past}."),
                detail,
            }
        })
}
