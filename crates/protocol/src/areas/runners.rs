use serde::{Deserialize, Serialize};

/// The page only shows the runners, so there is nothing to ask for besides the stream.
#[derive(Debug, Deserialize, Serialize)]
#[serde(tag = "type", content = "value", rename_all = "snake_case")]
pub enum Request {}

#[derive(Debug, Deserialize, Serialize)]
#[serde(tag = "type", content = "value", rename_all = "snake_case")]
pub enum Response {}

#[derive(Debug, Deserialize, Serialize)]
#[serde(tag = "type", content = "value", rename_all = "snake_case")]
pub enum StreamRequest {
    /// A `State` every two seconds.
    Live,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct State {
    /// The server's clock, for the time a job has been running.
    pub now: i64,
    pub processor_threads: usize,
    pub runners: Vec<Runner>,
    /// The newest first.
    pub jobs: Vec<Job>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct Runner {
    pub unit: String,
    pub name: String,
    pub status: RunnerStatus,
    /// The running job, or otherwise the last one.
    pub job: Option<Job>,
    /// Memory and processor do not include containers that a job starts in Docker.
    pub memory_bytes: Option<u64>,
    /// Since the service started.
    pub memory_peak_bytes: Option<u64>,
    pub memory_limit_bytes: Option<u64>,
    /// How many processor threads are busy, for example 1.5.
    pub busy_threads: Option<f64>,
    /// Programs that were ended at the memory limit since the service started.
    pub memory_kills: u64,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum RunnerStatus {
    /// The service does not run.
    Stopped,
    /// The service runs, but has lost its connection to GitHub.
    Offline,
    Idle,
    Busy,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct Job {
    pub name: String,
    pub runner: String,
    pub started_at: i64,
    /// Missing while it runs, and when nobody knows when it stopped.
    pub finished_at: Option<i64>,
    pub result: JobResult,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum JobResult {
    Running,
    Succeeded,
    Failed,
    Canceled,
    /// The runner stopped before the job was finished.
    Interrupted,
    /// A result that homepanel does not know.
    Other,
}
