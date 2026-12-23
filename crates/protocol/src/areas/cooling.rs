use serde::{Deserialize, Serialize};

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
    /// The mainboard's firmware sets the fan speed, as without homepanel.
    Firmware,
    Curve,
}

/// The fan speed for one averaged processor temperature.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct CurvePoint {
    pub celsius: u8,
    pub percent: u8,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Plan {
    pub control: Control,
    pub curve: Vec<CurvePoint>,
    /// The fan that cools the processor. It may be missing when only one fan turns.
    pub fan_id: Option<String>,
}

/// What a curve must keep to.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct Limits {
    pub min_points: usize,
    pub max_points: usize,
    pub min_celsius: u8,
    /// The curve must reach full speed at this temperature or before.
    pub max_celsius: u8,
    pub min_percent: u8,
    /// From this measured temperature the fan runs at full speed, whatever the curve says.
    pub full_speed_celsius: u8,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct Fan {
    pub id: String,
    pub name: String,
    pub rpm: Option<u32>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct State {
    pub plan: Plan,
    pub default_curve: Vec<CurvePoint>,
    /// Missing when the chip does not say what its firmware does.
    pub firmware_curve: Option<Vec<CurvePoint>>,
    pub limits: Limits,
    /// Empty without a supported fan controller.
    pub fans: Vec<Fan>,
    /// The planned fan, or the only one that turns.
    pub fan_id: Option<String>,
    /// Whether homepanel sets the speed at this moment.
    pub is_controlling: bool,
    /// Why the firmware has the fan although the plan is a curve.
    pub fault: Option<String>,
    pub celsius: Option<f64>,
    pub average_celsius: Option<f64>,
    /// The speed homepanel asks for. Missing while the firmware decides.
    pub percent: Option<f64>,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum HistoryRange {
    /// The last 10 minutes, second by second.
    Recent,
    Hour,
    Day,
    Week,
    Month,
    Year,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct HistoryPoint {
    pub at: i64,
    pub average_celsius: Option<f64>,
    /// The highest reading in the period. In the recent history this is the reading itself.
    pub highest_celsius: Option<f64>,
    pub rpm: Option<f64>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct History {
    pub from: i64,
    pub to: i64,
    pub seconds_per_point: i64,
    pub points: Vec<HistoryPoint>,
    pub retention_days: u32,
}
