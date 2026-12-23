use serde::{Deserialize, Serialize};

/// Something that needs attention. Overview lists problems and alerts report them.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct Problem {
    pub kind: ProblemKind,
    /// What has the problem, for example a unit or a disk. With `kind` it says
    /// whether two problems are the same one, so it must not change while it lasts.
    pub subject: String,
    pub severity: Severity,
    pub title: String,
    pub detail: String,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ProblemKind {
    DiskHealth,
    DiskSpace,
    Temperature,
    FailedUnit,
    StoppedContainer,
    SecurityUpdates,
    RebootNeeded,
    NoRedundancy,
    StorageMissing,
    NoAlertChannel,
    AlertDelivery,
    RemoteAccess,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    Failed,
    Warning,
}
