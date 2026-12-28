use std::sync::Arc;

use homepanel_protocol::areas::graphics::{Reading, Work};

#[derive(Clone, Debug, thiserror::Error)]
pub enum CardError {
    #[error("The graphics card was not found.")]
    Missing,
    #[error("The NVIDIA driver was updated. Restart the server to use the new one.")]
    DriverUpdated,
    #[error("The NVIDIA driver says: {0}")]
    Driver(String),
    #[error("The graphics card did not accept the change.")]
    Refused,
    #[error("{0}")]
    Note(String),
}

pub struct Process {
    pub id: u32,
    pub work: Work,
    pub memory_bytes: Option<u64>,
}

/// One graphics card. Tests use a simulated one.
pub trait Card {
    fn name(&self) -> &str;
    fn read(&self) -> Result<Reading, CardError>;
    fn processes(&self) -> Vec<Process>;
    /// The lowest speed the card accepts. Missing when its fan cannot be controlled.
    fn lowest_percent(&self) -> Option<u8>;
    /// Whether a fixed speed is set, instead of the card's own control.
    fn has_fixed_speed(&self) -> Result<bool, CardError>;
    fn set_fan(&self, percent: u8) -> Result<(), CardError>;
    /// Lets the card control its fan, and checks that it does.
    fn release_fan(&self) -> Result<(), CardError>;
}

pub type Found = Result<Option<Box<dyn Card>>, CardError>;
pub type Finder = Arc<dyn Fn() -> Found + Send + Sync>;
