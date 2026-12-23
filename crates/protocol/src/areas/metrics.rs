use serde::{Deserialize, Serialize};

use crate::Problem;

#[derive(Debug, Deserialize, Serialize)]
#[serde(tag = "type", content = "value", rename_all = "snake_case")]
pub enum Request {
    Problems,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(tag = "type", content = "value", rename_all = "snake_case")]
pub enum Response {
    Problems(Vec<Problem>),
}

/// Requests whose answer keeps coming until one side stops.
#[derive(Debug, Deserialize, Serialize)]
#[serde(tag = "type", content = "value", rename_all = "snake_case")]
pub enum StreamRequest {
    /// The full list, at once and after every change.
    Problems,
}
