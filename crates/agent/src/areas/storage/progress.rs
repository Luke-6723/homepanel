//! Remembers a disk that is being prepared, so that the next start of the agent can tell
//! that the last one stopped in the middle of it.

use homepanel_protocol::areas::storage::Preparation;
use rusqlite::Connection;
use serde::{Deserialize, Serialize};

use crate::{audit::Actor, database::DatabaseError, settings};

const PREPARATION: &str = "storage.preparation";
const INTERRUPTED: &str = "The homepanel agent stopped before this was done, for example \
     because the server restarted. Nothing continues by itself.";

#[derive(Deserialize, Serialize)]
struct Stored {
    preparation: Preparation,
    username: Option<String>,
    client_address: String,
}

pub fn save(
    connection: &Connection,
    actor: &Actor,
    preparation: &Preparation,
) -> Result<(), DatabaseError> {
    let stored = Stored {
        preparation: preparation.clone(),
        username: actor.username.clone(),
        client_address: actor.client_address.clone(),
    };

    settings::write(connection, PREPARATION, &Some(stored))
}

pub fn clear(connection: &Connection) -> Result<(), DatabaseError> {
    settings::write(connection, PREPARATION, &None::<Stored>)
}

/// What the last run of the agent did not finish, and who asked for it.
pub fn interrupted(connection: &Connection) -> Result<Option<(Preparation, Actor)>, DatabaseError> {
    let stored: Option<Option<Stored>> = settings::read(connection, PREPARATION)?;
    let Some(stored) = stored.flatten() else {
        return Ok(None);
    };
    let preparation = Preparation {
        is_finished: true,
        is_interrupted: true,
        error: Some(INTERRUPTED.to_owned()),
        ..stored.preparation
    };
    let actor = Actor {
        username: stored.username,
        client_address: stored.client_address,
    };

    Ok(Some((preparation, actor)))
}
