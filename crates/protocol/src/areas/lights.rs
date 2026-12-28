use serde::{Deserialize, Serialize};

#[derive(Debug, Deserialize, Serialize)]
#[serde(tag = "type", content = "value", rename_all = "snake_case")]
pub enum Request {
    State,
    Change(Choice),
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(tag = "type", content = "value", rename_all = "snake_case")]
pub enum Response {
    State(State),
    Changed(Choice),
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(tag = "type", content = "value", rename_all = "snake_case")]
pub enum StreamRequest {}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Effect {
    Steady,
    Breathing,
    Flashing,
    /// Goes through all colors by itself, so it uses neither color nor brightness.
    ColorCycle,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Choice {
    pub is_on: bool,
    pub effect: Effect,
    /// Written as `#rrggbb`.
    pub color: String,
    pub brightness_percent: u8,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct State {
    pub has_controller: bool,
    /// Missing until the user chooses. Until then homepanel leaves the lights alone.
    pub choice: Option<Choice>,
    pub min_brightness_percent: u8,
    /// Why the lights do not follow the choice.
    pub fault: Option<String>,
}
