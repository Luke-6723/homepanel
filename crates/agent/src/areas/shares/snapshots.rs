use std::{
    collections::VecDeque,
    sync::{Mutex, PoisonError},
};

use homepanel_protocol::AgentError;
use sha2::{Digest, Sha256};

const MAX_REMEMBERED: usize = 64;

/// Remembers what the browser was shown. A change sends back only the revision, and the
/// full text is still here to compare with the current one.
pub struct Snapshots<T> {
    remembered: Mutex<VecDeque<(String, T)>>,
}

impl<T: Clone> Snapshots<T> {
    pub fn new() -> Self {
        Self {
            remembered: Mutex::new(VecDeque::new()),
        }
    }

    /// `place` keeps two files with the same contents apart.
    pub fn remember(&self, place: &str, contents: &[u8], snapshot: T) -> String {
        let mut hash = Sha256::new();
        hash.update(place);
        hash.update([0]);
        hash.update(contents);
        let revision: String = hash
            .finalize()
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();

        let mut remembered = self
            .remembered
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        remembered.retain(|(known, _)| *known != revision);
        remembered.push_front((revision.clone(), snapshot));
        remembered.truncate(MAX_REMEMBERED);

        revision
    }

    pub fn find(&self, revision: &str) -> Result<T, AgentError> {
        let remembered = self
            .remembered
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let found = remembered.iter().find(|(known, _)| known == revision);

        found
            .map(|(_, snapshot)| snapshot.clone())
            .ok_or_else(|| AgentError::InvalidInput("This page is too old. Reload it.".to_owned()))
    }
}

impl<T: Clone> Default for Snapshots<T> {
    fn default() -> Self {
        Self::new()
    }
}
