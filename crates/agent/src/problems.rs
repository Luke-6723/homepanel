use std::collections::BTreeMap;

use homepanel_protocol::Problem;
use tokio::sync::watch;

/// An area is missing until it has published for the first time.
pub type ByArea = BTreeMap<&'static str, Vec<Problem>>;

/// The current problems. Each area publishes its own list whenever it checks, and
/// reading them all never has to wait for a slow check.
#[derive(Default)]
pub struct ProblemBoard {
    by_area: watch::Sender<ByArea>,
}

pub struct ProblemUpdates(watch::Receiver<ByArea>);

impl ProblemBoard {
    /// Replaces everything `area` published before.
    pub fn publish(&self, area: &'static str, problems: Vec<Problem>) {
        self.by_area.send_if_modified(|by_area| {
            if by_area.get(area) == Some(&problems) {
                return false;
            }
            by_area.insert(area, problems);
            true
        });
    }

    /// Every current problem, the most severe first.
    pub fn all(&self) -> Vec<Problem> {
        sorted(&self.by_area.borrow())
    }

    pub fn by_area(&self) -> ByArea {
        self.by_area.borrow().clone()
    }

    pub fn updates(&self) -> ProblemUpdates {
        ProblemUpdates(self.by_area.subscribe())
    }
}

impl ProblemUpdates {
    /// Waits for a change and returns the new list, or `None` when the agent stops.
    pub async fn next(&mut self) -> Option<Vec<Problem>> {
        self.0.changed().await.ok()?;

        Some(sorted(&self.0.borrow_and_update()))
    }
}

fn sorted(by_area: &ByArea) -> Vec<Problem> {
    let mut problems: Vec<_> = by_area.values().flatten().cloned().collect();
    problems.sort_by_key(|problem| problem.severity);

    problems
}
