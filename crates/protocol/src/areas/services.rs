use serde::{Deserialize, Serialize};

#[derive(Debug, Deserialize, Serialize)]
#[serde(tag = "type", content = "value", rename_all = "snake_case")]
pub enum Request {
    Change(UnitChange),
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(tag = "type", content = "value", rename_all = "snake_case")]
pub enum Response {
    Changed(ChangeOutcome),
}

/// Requests whose answer keeps coming until one side stops.
#[derive(Debug, Deserialize, Serialize)]
#[serde(tag = "type", content = "value", rename_all = "snake_case")]
pub enum StreamRequest {
    /// The full list of `Unit`, at once and after every change.
    Units,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct UnitChange {
    pub unit: String,
    pub action: UnitAction,
    /// The user has read that this can cut off access to the server.
    pub is_access_risk_accepted: bool,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum UnitAction {
    Start,
    Stop,
    Restart,
    Enable,
    Disable,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ChangeOutcome {
    Done,
    /// The change interrupts the panel itself, so it starts just after this answer.
    Scheduled,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct Unit {
    pub name: String,
    pub kind: UnitKind,
    pub description: String,
    pub state: UnitState,
    /// The service manager's more exact word, for example `running` or `exited`.
    pub detail: String,
    pub startup: Startup,
    /// What the user may lose by stopping it.
    pub access: Option<AccessRole>,
    pub next_run: Option<i64>,
    pub last_run: Option<i64>,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum UnitKind {
    Service,
    Timer,
    Socket,
    /// Only listed when it has failed, and cannot be changed here.
    Other,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum UnitState {
    Active,
    Inactive,
    Failed,
    Changing,
}

/// Whether the unit starts with the server.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Startup {
    Enabled,
    Disabled,
    Masked,
    /// Other units decide, so it cannot be switched on or off.
    Fixed,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AccessRole {
    Homepanel,
    ReverseProxy,
    Ssh,
    Network,
}
