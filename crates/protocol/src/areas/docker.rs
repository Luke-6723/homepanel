use serde::{Deserialize, Serialize};

use crate::SecretText;

#[derive(Debug, Deserialize, Serialize)]
#[serde(tag = "type", content = "value", rename_all = "snake_case")]
pub enum Request {
    ChangeContainer {
        name: String,
        change: ContainerChange,
    },
    RemoveContainer {
        name: String,
        typed: String,
    },
    RemoveImage {
        id: String,
    },
    RemoveVolume {
        name: String,
        typed: String,
    },
    RemoveNetwork {
        name: String,
    },
    /// A stack without any value that may be secret.
    Stack {
        name: String,
    },
    /// The contents of a stack's files, for editing.
    StackFiles {
        name: String,
    },
    CreateStack {
        name: String,
        text: SecretText,
        variables: Vec<Variable>,
    },
    ImportStack {
        path: String,
    },
    SaveCompose {
        name: String,
        /// What the browser started from.
        original: SecretText,
        text: SecretText,
    },
    SaveVariables {
        name: String,
        /// The whole `.env` file the browser started from, if there was one.
        original: Option<SecretText>,
        variables: Vec<Variable>,
    },
    RunStack {
        name: String,
        action: StackAction,
    },
    RemoveStack {
        name: String,
        /// The volumes to delete too. They must be all that the stack has, or none.
        volumes: Vec<String>,
        typed: String,
    },
    /// Stops managing it. Its containers and files stay as they are.
    ForgetStack {
        name: String,
    },
    SetStacksFolder {
        path: String,
    },
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(tag = "type", content = "value", rename_all = "snake_case")]
pub enum Response {
    Done,
    /// The work goes on after the answer. `StreamRequest::Job` follows it.
    JobStarted(JobStarted),
    StackSaved(StackSaved),
    Stack(StackDetail),
    StackFiles(StackFiles),
}

/// Requests whose answer keeps coming until one side stops.
#[derive(Debug, Deserialize, Serialize)]
#[serde(tag = "type", content = "value", rename_all = "snake_case")]
pub enum StreamRequest {
    /// The full `Overview`, at once and after every change.
    Overview,
    /// The last lines of a container's log and every new one, as `LogMessage`.
    Logs { container: String },
    /// The full `Job`, at once and after every change.
    Job { id: u64 },
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ContainerChange {
    Start,
    Stop,
    Restart,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum StackAction {
    Start,
    /// Gets newer images, then starts what changed.
    Update,
    Stop,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Variable {
    pub name: String,
    pub value: SecretText,
}

#[derive(Debug, Deserialize, Serialize)]
pub struct JobStarted {
    pub job: u64,
}

#[derive(Debug, Deserialize, Serialize)]
pub struct StackSaved {
    pub name: String,
}

#[derive(Debug, Deserialize, Serialize)]
pub struct StackDetail {
    pub name: String,
    pub path: String,
    /// The compose file with every value that may be secret left out.
    pub text: String,
    pub has_hidden_values: bool,
    pub variable_names: Vec<String>,
    /// What is lost if the stack is removed with its volumes.
    pub volumes: Vec<String>,
}

#[derive(Debug, Deserialize, Serialize)]
pub struct StackFiles {
    pub text: SecretText,
    pub variables_text: Option<SecretText>,
    pub variables: Vec<Variable>,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Engine {
    Ready,
    Stopped,
    Missing,
}

#[derive(Debug, Deserialize, Serialize)]
pub struct Overview {
    pub engine: Engine,
    pub has_compose: bool,
    pub stacks_folder: String,
    pub containers: Vec<Container>,
    pub images: Vec<Image>,
    pub volumes: Vec<Volume>,
    pub networks: Vec<Network>,
    pub stacks: Vec<Stack>,
    pub jobs: Vec<JobSummary>,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ContainerStatus {
    Created,
    Running,
    Paused,
    Restarting,
    Removing,
    Exited,
    Dead,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct Container {
    pub id: String,
    pub name: String,
    pub image: String,
    pub stack: Option<String>,
    pub status: ContainerStatus,
    pub is_unhealthy: bool,
    pub exit_code: i64,
    /// Why Docker could not start it.
    pub error: String,
    /// ISO 8601, missing if it never ran.
    pub started_at: Option<String>,
    pub finished_at: Option<String>,
    pub ports: Vec<String>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct Image {
    pub id: String,
    pub tags: Vec<String>,
    pub size: i64,
    pub created_at: i64,
    pub used_by: Vec<String>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct Volume {
    pub name: String,
    pub stack: Option<String>,
    pub used_by: Vec<String>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct Network {
    pub name: String,
    pub driver: String,
    pub subnets: Vec<String>,
    /// Made by Docker itself, so it cannot be removed.
    pub is_built_in: bool,
    pub used_by: Vec<String>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct Stack {
    pub name: String,
    /// The compose file, if Docker or homepanel knows it.
    pub path: Option<String>,
    /// Whether homepanel manages it. Others can be imported.
    pub is_managed: bool,
    /// Why the compose file cannot be used.
    pub file_error: Option<String>,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum JobStatus {
    Running,
    Succeeded,
    Failed,
    /// homepanel stopped while it was running, so part of it may be done.
    Interrupted,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct JobSummary {
    pub id: u64,
    /// For example "start media".
    pub title: String,
    pub stack: Option<String>,
    pub status: JobStatus,
    pub started_at: i64,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct Job {
    #[serde(flatten)]
    pub summary: JobSummary,
    /// The end of what the tools printed.
    pub output: String,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(tag = "type", content = "value", rename_all = "snake_case")]
pub enum LogMessage {
    Lines(Vec<String>),
    Failed(String),
}
