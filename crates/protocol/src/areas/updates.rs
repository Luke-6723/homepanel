use serde::{Deserialize, Serialize};

#[derive(Debug, Deserialize, Serialize)]
#[serde(tag = "type", content = "value", rename_all = "snake_case")]
pub enum Request {
    Overview,
    /// Downloads the package lists again.
    Refresh,
    Install(Scope),
    InstallSoftware(Software),
    Reboot,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(tag = "type", content = "value", rename_all = "snake_case")]
pub enum Response {
    Overview(Overview),
    Done,
}

/// Requests whose answer keeps coming until one side stops.
#[derive(Debug, Deserialize, Serialize)]
#[serde(tag = "type", content = "value", rename_all = "snake_case")]
pub enum StreamRequest {
    /// The latest installation as a `RunUpdate`, at once and after every change.
    Run,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Scope {
    All,
    Security,
}

/// The optional software that homepanel offers to install.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Software {
    Samba,
    NfsServer,
    Docker,
    Mergerfs,
    Wireguard,
    Smartmontools,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct Overview {
    /// When the package lists were last downloaded.
    pub checked_at: Option<i64>,
    pub packages: Vec<Package>,
    /// Packages with a newer version that will not be installed now, because they are
    /// held, or because Ubuntu releases the version step by step.
    pub held_back: Vec<String>,
    pub reboot: Option<Reboot>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct Package {
    pub name: String,
    /// Empty for a new package that another one needs.
    pub installed: Option<String>,
    pub available: String,
    pub is_security: bool,
}

/// The server must restart to finish an update.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct Reboot {
    /// The packages that asked for it. Can be empty.
    pub packages: Vec<String>,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "type", content = "value", rename_all = "snake_case")]
pub enum Work {
    Updates(Scope),
    Software(Software),
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum RunState {
    Running,
    Succeeded,
    Failed,
    /// It stopped without a result, for example because the server lost power.
    Interrupted,
}

/// One installation, running or finished.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct Run {
    pub work: Work,
    pub state: RunState,
    pub started_at: i64,
    pub finished_at: Option<i64>,
    /// New versions of settings files that were put beside the server's own ones.
    pub kept_files: Vec<String>,
    pub output: String,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct RunUpdate {
    /// Empty until something was installed for the first time.
    pub run: Option<Run>,
}
