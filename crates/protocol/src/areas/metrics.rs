use serde::{Deserialize, Serialize};

use crate::Problem;

#[derive(Debug, Deserialize, Serialize)]
#[serde(tag = "type", content = "value", rename_all = "snake_case")]
pub enum Request {
    Problems,
    History {
        range: HistoryRange,
    },
    Retention,
    /// A shorter period deletes history, so it needs `confirmation`: the new period in
    /// words, for example "7 days".
    ChangeRetention {
        days: u32,
        confirmation: Option<String>,
    },
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(tag = "type", content = "value", rename_all = "snake_case")]
pub enum Response {
    Problems(Vec<Problem>),
    History(History),
    Retention(Retention),
}

/// Requests whose answer keeps coming until one side stops.
#[derive(Debug, Deserialize, Serialize)]
#[serde(tag = "type", content = "value", rename_all = "snake_case")]
pub enum StreamRequest {
    /// The full list, at once and after every change.
    Problems,
    /// A `LiveReadings` every 2 seconds.
    Live,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct LiveReadings {
    pub uptime_seconds: u64,
    pub processor_threads: u32,
    pub processor_percent: f64,
    pub memory_used_bytes: u64,
    pub memory_total_bytes: u64,
    /// Bytes per second over all physical network ports.
    pub network_received: f64,
    pub network_sent: f64,
    /// Bytes per second over all physical disks.
    pub disk_read: f64,
    pub disk_written: f64,
    pub temperatures: Vec<Temperature>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct Temperature {
    pub part: Part,
    pub celsius: f64,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Part {
    Processor,
    Graphics,
    Memory,
    Mainboard,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum HistoryRange {
    Hour,
    Day,
    Week,
    Month,
    Year,
}

/// Averages over one period. Rates are in bytes per second.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct Averages {
    pub processor_percent: f64,
    pub memory_percent: f64,
    pub network_received: f64,
    pub network_sent: f64,
    pub disk_read: f64,
    pub disk_written: f64,
    /// Missing on a server without a processor sensor.
    pub processor_celsius: Option<f64>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct HistoryPoint {
    /// When the period starts. A period without readings has no point.
    pub at: i64,
    #[serde(flatten)]
    pub averages: Averages,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct HistorySummary {
    pub average: Averages,
    /// The highest one-minute average of each reading.
    pub highest: Averages,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct History {
    pub from: i64,
    pub to: i64,
    pub seconds_per_point: i64,
    pub points: Vec<HistoryPoint>,
    /// Missing when there are no points.
    pub summary: Option<HistorySummary>,
    pub retention_days: u32,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct Retention {
    pub days: u32,
}
