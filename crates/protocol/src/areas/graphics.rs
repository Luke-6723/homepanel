use serde::{Deserialize, Serialize};

pub use super::{
    cooling::{CurvePoint, Limits},
    metrics::HistoryRange,
};

#[derive(Debug, Deserialize, Serialize)]
#[serde(tag = "type", content = "value", rename_all = "snake_case")]
pub enum Request {
    History { range: HistoryRange },
    ChangePlan(Plan),
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(tag = "type", content = "value", rename_all = "snake_case")]
pub enum Response {
    History(History),
    Plan(Plan),
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(tag = "type", content = "value", rename_all = "snake_case")]
pub enum StreamRequest {
    /// A `State` every second.
    Live,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Control {
    /// The card sets its own fan speed, as without homepanel.
    Card,
    Curve,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Plan {
    pub control: Control,
    pub curve: Vec<CurvePoint>,
    /// Whether the fan stands still while the card is cooler than the first point.
    pub stops_when_cool: bool,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct State {
    /// Missing without a supported card.
    pub card: Option<Card>,
    /// Why a card that is there cannot be read.
    pub problem: Option<String>,
    pub plan: Plan,
    pub default_curve: Vec<CurvePoint>,
    pub limits: Limits,
    /// How far the card must cool below the first point before the fan stops.
    pub stop_margin_celsius: u8,
    /// A lower speed in the curve is a fan that stands still.
    pub lowest_turning_percent: u8,
    /// Whether homepanel sets the fan speed at this moment.
    pub is_controlling: bool,
    /// Why the card does not follow the plan.
    pub fault: Option<String>,
    pub reading: Option<Reading>,
    pub average_celsius: Option<f64>,
    /// The fan speed homepanel asks for. Missing while the card decides.
    pub percent: Option<f64>,
    /// The programs that use the card, those with the most memory first.
    pub programs: Vec<Program>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct Card {
    pub name: String,
    pub has_fan_control: bool,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct Reading {
    pub celsius: f64,
    pub memory_used_bytes: u64,
    pub memory_total_bytes: u64,
    /// A card leaves out what it does not measure.
    pub load_percent: Option<u32>,
    pub encoder_percent: Option<u32>,
    pub decoder_percent: Option<u32>,
    /// The measured speed. A card without a fan has none.
    pub fan_percent: Option<u32>,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Work {
    Graphics,
    Compute,
}

/// All processes with the same name.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct Program {
    pub name: String,
    pub work: Vec<Work>,
    pub memory_bytes: Option<u64>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct HistoryPoint {
    pub at: i64,
    pub average_celsius: Option<f64>,
    pub highest_celsius: Option<f64>,
    pub fan_percent: Option<f64>,
    pub load_percent: Option<f64>,
    pub memory_used_bytes: Option<f64>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct History {
    pub from: i64,
    pub to: i64,
    pub seconds_per_point: i64,
    pub points: Vec<HistoryPoint>,
    pub retention_days: u32,
}
