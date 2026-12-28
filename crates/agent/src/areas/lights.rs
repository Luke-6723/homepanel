//! The lights of the mainboard. They keep their last setting by themselves until the power
//! goes off, so the choice is set again whenever the agent starts.

pub mod controller;
pub mod smbus;

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use homepanel_protocol::{
    AgentError,
    areas::lights::{Choice, Request, Response, State, StreamRequest},
};
use tokio::task;

use self::controller::{Color, Controller, Finder, LightError};
use super::{Context, Dependencies};
use crate::{
    database::{Database, DatabaseError},
    settings,
    stream::{StreamChannel, StreamError},
};

const CHOICE: &str = "lights.choice";
const MIN_BRIGHTNESS_PERCENT: u8 = 10;
const NO_CONTROLLER: &str = "This server has no supported light controller.";

pub struct Lights {
    database: Arc<Database>,
    find: Finder,
    hardware: Mutex<Hardware>,
}

#[derive(Default)]
struct Hardware {
    controller: Option<Controller>,
    fault: Option<String>,
}

impl Lights {
    pub fn new(dependencies: &Dependencies) -> Self {
        Self {
            database: Arc::clone(&dependencies.database),
            find: Arc::clone(&dependencies.find_lights),
            hardware: Mutex::default(),
        }
    }

    /// Starts background work. Called once, inside the async runtime.
    pub fn start(self: &Arc<Self>) {
        let lights = Arc::clone(self);
        task::spawn_blocking(move || lights.prepare());
    }

    /// Looks for the controller and gives it the saved choice.
    pub fn prepare(&self) {
        let mut hardware = self.lock();
        hardware.controller = (self.find)().into_iter().find_map(Controller::recognise);
        let Some(controller) = &mut hardware.controller else {
            return;
        };
        tracing::info!("found the mainboard's light controller");

        let choice = match self.load_choice() {
            Ok(Some(choice)) => choice,
            Ok(None) => return,
            Err(error) => {
                tracing::error!("could not read the choice for the lights: {error}");
                return;
            }
        };
        let result = color_of(&choice).map(|color| apply(controller, &choice, color));
        if let Some(Err(error)) = result {
            tracing::error!("could not set the lights: {error}");
            hardware.fault = Some(error.to_string());
        }
    }

    pub fn has_controller(&self) -> bool {
        self.lock().controller.is_some()
    }

    /// Runs on a thread that may block.
    pub fn handle(&self, context: &Context<'_>, request: Request) -> Result<Response, AgentError> {
        match request {
            Request::State => self.state().map(Response::State),
            Request::Change(choice) => {
                let phrase = phrase_for(&choice);
                let outcome = self.change(choice);
                context.record(phrase, &outcome);

                outcome.map(Response::Changed)
            }
        }
    }

    fn state(&self) -> Result<State, AgentError> {
        let hardware = self.lock();

        Ok(State {
            has_controller: hardware.controller.is_some(),
            choice: self.load_choice()?,
            min_brightness_percent: MIN_BRIGHTNESS_PERCENT,
            fault: hardware.fault.clone(),
        })
    }

    fn change(&self, choice: Choice) -> Result<Choice, AgentError> {
        let color = color_of(&choice)
            .ok_or_else(|| AgentError::InvalidInput("Write the color like #ff5a1f.".to_owned()))?;
        if !(MIN_BRIGHTNESS_PERCENT..=100).contains(&choice.brightness_percent) {
            return Err(AgentError::InvalidInput(format!(
                "Choose a brightness between {MIN_BRIGHTNESS_PERCENT}% and 100%."
            )));
        }

        let mut hardware = self.lock();
        let controller = hardware
            .controller
            .as_mut()
            .ok_or_else(|| AgentError::NotFound(NO_CONTROLLER.to_owned()))?;
        apply(controller, &choice, color).map_err(|error| AgentError::ToolFailed {
            message: "The lights could not be changed.".to_owned(),
            detail: error.to_string(),
        })?;
        hardware.fault = None;
        settings::write(&self.database.lock(), CHOICE, &choice)?;

        Ok(choice)
    }

    fn load_choice(&self) -> Result<Option<Choice>, DatabaseError> {
        settings::read(&self.database.lock(), CHOICE)
    }

    /// A panic elsewhere leaves at most a change half done, which the next one repairs.
    fn lock(&self) -> MutexGuard<'_, Hardware> {
        self.hardware.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub async fn stream(
        &self,
        _username: &str,
        request: StreamRequest,
        _channel: StreamChannel,
    ) -> Result<(), StreamError> {
        match request {}
    }
}

fn phrase_for(choice: &Choice) -> &'static str {
    if choice.is_on {
        return "change the lights";
    }

    "turn the lights off"
}

/// The controller has no brightness of its own, so a darker color stands in for it.
fn color_of(choice: &Choice) -> Option<Color> {
    let digits = choice.color.strip_prefix('#')?;
    if digits.len() != 6 || !digits.bytes().all(|digit| digit.is_ascii_hexdigit()) {
        return None;
    }
    let part = |start: usize| {
        let value = u32::from_str_radix(&digits[start..start + 2], 16).ok()?;

        u8::try_from(value * u32::from(choice.brightness_percent) / 100).ok()
    };

    Some(Color {
        red: part(0)?,
        green: part(2)?,
        blue: part(4)?,
    })
}

fn apply(controller: &mut Controller, choice: &Choice, color: Color) -> Result<(), LightError> {
    if !choice.is_on {
        return controller.turn_off();
    }

    controller.show(choice.effect, color)
}
