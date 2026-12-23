//! One module per area of the panel, so that each owns its own messages.

pub mod alerts;
pub mod cooling;
pub mod docker;
pub mod logs;
pub mod metrics;
pub mod remote_access;
pub mod services;
pub mod shares;
pub mod storage;
pub mod terminal;
pub mod updates;

use serde::{Deserialize, Serialize};

#[derive(Debug, Deserialize, Serialize)]
#[serde(tag = "area", content = "message", rename_all = "snake_case")]
pub enum AreaRequest {
    Metrics(metrics::Request),
    Services(services::Request),
    Logs(logs::Request),
    Terminal(terminal::Request),
    Storage(storage::Request),
    Cooling(cooling::Request),
    Docker(docker::Request),
    Shares(shares::Request),
    Updates(updates::Request),
    Alerts(alerts::Request),
    RemoteAccess(remote_access::Request),
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(tag = "area", content = "message", rename_all = "snake_case")]
pub enum AreaResponse {
    Metrics(metrics::Response),
    Services(services::Response),
    Logs(logs::Response),
    Terminal(terminal::Response),
    Storage(storage::Response),
    Cooling(cooling::Response),
    Docker(docker::Response),
    Shares(shares::Response),
    Updates(updates::Response),
    Alerts(alerts::Response),
    RemoteAccess(remote_access::Response),
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(tag = "area", content = "message", rename_all = "snake_case")]
pub enum AreaStreamRequest {
    Metrics(metrics::StreamRequest),
    Services(services::StreamRequest),
    Logs(logs::StreamRequest),
    Terminal(terminal::StreamRequest),
    Storage(storage::StreamRequest),
    Cooling(cooling::StreamRequest),
    Docker(docker::StreamRequest),
    Shares(shares::StreamRequest),
    Updates(updates::StreamRequest),
    Alerts(alerts::StreamRequest),
    RemoteAccess(remote_access::StreamRequest),
}
