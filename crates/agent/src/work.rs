use std::sync::{Arc, Mutex, PoisonError};

use homepanel_protocol::AgentError;

/// Long work that must not be cut off, such as erasing a disk. While any runs, nothing
/// that can restart the agent or the server may start, and the other way round.
#[derive(Clone, Default)]
pub struct WorkBoard(Arc<Mutex<State>>);

#[derive(Default)]
struct State {
    next_id: u64,
    running: Vec<Entry>,
}

struct Entry {
    id: u64,
    phrase: String,
    is_disruptive: bool,
}

/// Dropping this says that the work is over.
#[must_use]
pub struct WorkGuard {
    board: WorkBoard,
    id: u64,
}

impl WorkBoard {
    /// For work that must not be cut off. `phrase` completes "The server is busy: ", for
    /// example "preparing a disk". Several of these may run at the same time.
    pub fn begin(&self, phrase: &str) -> Result<WorkGuard, AgentError> {
        self.add(phrase, false)
    }

    /// For work that may restart the agent or the server. It only runs alone.
    pub fn begin_disruptive(&self, phrase: &str) -> Result<WorkGuard, AgentError> {
        self.add(phrase, true)
    }

    fn add(&self, phrase: &str, is_disruptive: bool) -> Result<WorkGuard, AgentError> {
        let mut state = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let conflict = state
            .running
            .iter()
            .find(|entry| is_disruptive || entry.is_disruptive);
        if let Some(entry) = conflict {
            return Err(AgentError::InvalidInput(format!(
                "The server is busy: {}. Try again when that is done.",
                entry.phrase
            )));
        }

        let id = state.next_id;
        state.next_id += 1;
        state.running.push(Entry {
            id,
            phrase: phrase.to_owned(),
            is_disruptive,
        });

        Ok(WorkGuard {
            board: self.clone(),
            id,
        })
    }
}

impl Drop for WorkGuard {
    fn drop(&mut self) {
        let mut state = self.board.0.lock().unwrap_or_else(PoisonError::into_inner);
        state.running.retain(|entry| entry.id != self.id);
    }
}
