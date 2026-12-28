//! Reads the card once a second and decides who controls its fan.

use std::{
    fs, io,
    path::{Path, PathBuf},
    time::Duration,
};

use homepanel_protocol::areas::graphics::{self as protocol, Control, Plan, Reading, State};

use super::{
    card::{Card, CardError, Finder, Found},
    fan::{self, Stop},
    programs,
};
use crate::areas::cooling::curve::Smoother;

/// Says that homepanel has the fan. It is written before the fan is taken, so that
/// `release` can give the fan back after any kind of crash: the card does not do that.
const TAKEN_FILE: &str = "graphics-fan-taken";

const SEARCH_INTERVAL: Duration = Duration::from_secs(60);
const RETRY_AFTER: Duration = Duration::from_secs(300);
/// How many readings in a row may be missing, or say that the fan stands still.
const MAX_FAILED_READINGS: u32 = 3;
const MAX_STILL_READINGS: u32 = 10;

struct Fault {
    message: String,
    retry_in: Duration,
}

pub struct Controller {
    find: Finder,
    proc: PathBuf,
    state_directory: PathBuf,
    plan: Plan,
    card: Option<Box<dyn Card>>,
    problem: Option<CardError>,
    next_search: Duration,
    reading: Option<Reading>,
    failed_readings: u32,
    still_readings: u32,
    smoother: Option<Smoother>,
    stop: Stop,
    percent: Option<f64>,
    set_percent: Option<u8>,
    is_taken: bool,
    release_error: Option<CardError>,
    fault: Option<Fault>,
}

/// Gives the fan back to the card if homepanel has it. Safe to call at any time.
pub fn release(find: &dyn Fn() -> Found, state_directory: &Path) -> Result<bool, CardError> {
    if !is_noted(state_directory) {
        return Ok(false);
    }
    let card = find()?.ok_or(CardError::Missing)?;
    give_back(card.as_ref(), state_directory)?;

    Ok(true)
}

fn is_noted(state_directory: &Path) -> bool {
    state_directory.join(TAKEN_FILE).exists()
}

fn note_taken(state_directory: &Path) -> io::Result<()> {
    fs::File::create(state_directory.join(TAKEN_FILE))?.sync_all()?;

    // The file's name is only safe once its folder is.
    fs::File::open(state_directory)?.sync_all()
}

fn give_back(card: &dyn Card, state_directory: &Path) -> Result<(), CardError> {
    card.release_fan()?;

    match fs::remove_file(state_directory.join(TAKEN_FILE)) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(note_error(&error)),
        _ => Ok(()),
    }
}

fn note_error(error: &io::Error) -> CardError {
    CardError::Note(format!(
        "The note that homepanel has the fan could not be changed: {error}"
    ))
}

impl Controller {
    pub fn new(find: Finder, proc: PathBuf, state_directory: PathBuf, plan: Plan) -> Self {
        Self {
            // An earlier run may have left the fan behind.
            is_taken: is_noted(&state_directory),
            find,
            proc,
            state_directory,
            plan,
            card: None,
            problem: None,
            next_search: Duration::ZERO,
            reading: None,
            failed_readings: 0,
            still_readings: 0,
            smoother: None,
            stop: Stop::default(),
            percent: None,
            set_percent: None,
            release_error: None,
            fault: None,
        }
    }

    pub fn change_plan(&mut self, plan: Plan) {
        if plan == self.plan {
            return;
        }
        self.plan = plan;
        self.fault = None;
    }

    pub fn tick(&mut self, elapsed: Duration) -> Option<&Reading> {
        self.search(elapsed);
        self.read(elapsed);
        self.control(elapsed);

        self.reading.as_ref()
    }

    /// Also true for a card that is there but cannot be read.
    pub fn has_card(&self) -> bool {
        self.card.is_some() || self.problem.is_some()
    }

    fn search(&mut self, elapsed: Duration) {
        if self.card.is_some() {
            return;
        }
        self.next_search = self.next_search.saturating_sub(elapsed);
        if !self.next_search.is_zero() {
            return;
        }

        self.next_search = SEARCH_INTERVAL;
        match (self.find)() {
            Ok(card) => {
                if let Some(card) = &card {
                    tracing::info!("found the graphics card {}", card.name());
                }
                self.card = card;
                self.problem = None;
            }
            Err(error) => {
                tracing::warn!("could not use the graphics card: {error}");
                self.problem = Some(error);
            }
        }
    }

    fn read(&mut self, elapsed: Duration) {
        let Some(card) = &self.card else {
            return;
        };
        let reading = match card.read() {
            Ok(reading) => reading,
            Err(error) => {
                self.failed_readings += 1;
                if self.failed_readings >= MAX_FAILED_READINGS {
                    self.lose_card(error);
                }
                return;
            }
        };

        self.failed_readings = 0;
        match &mut self.smoother {
            Some(smoother) => smoother.update(reading.celsius, elapsed, &self.plan.curve),
            None => self.smoother = Some(Smoother::new(reading.celsius, &self.plan.curve)),
        }
        self.reading = Some(reading);
    }

    /// The driver may have lost it. A new search starts from the beginning.
    fn lose_card(&mut self, error: CardError) {
        tracing::error!("the graphics card cannot be read any more: {error}");
        self.release();
        self.card = None;
        self.problem = Some(error);
        self.next_search = SEARCH_INTERVAL;
        self.failed_readings = 0;
        self.reading = None;
        self.smoother = None;
    }

    fn control(&mut self, elapsed: Duration) {
        if self.plan.control == Control::Card || self.is_waiting(elapsed) {
            self.release();
            return;
        }
        let Some(smoother) = &self.smoother else {
            self.release();
            return;
        };

        let percent = self.stop.percent(smoother, &self.plan);
        if let Err(error) = self.drive(percent) {
            self.fail(error.to_string());
        } else if self.stands_still(percent) {
            self.fail("The fan does not turn.".to_owned());
        }
    }

    /// Whether the last fault is too fresh to try again.
    fn is_waiting(&mut self, elapsed: Duration) -> bool {
        let Some(fault) = &mut self.fault else {
            return false;
        };
        fault.retry_in = fault.retry_in.saturating_sub(elapsed);
        if fault.retry_in.is_zero() {
            self.fault = None;
            return false;
        }

        true
    }

    fn drive(&mut self, percent: f64) -> Result<(), CardError> {
        let card = self.card.as_ref().ok_or(CardError::Missing)?;
        if card.lowest_percent().is_none() {
            return Err(CardError::Refused);
        }
        if !self.is_taken {
            note_taken(&self.state_directory).map_err(|error| note_error(&error))?;
            // Also when the next step fails: the speed may have changed before it did.
            self.is_taken = true;
            self.still_readings = 0;
            tracing::info!("homepanel controls the graphics card's fan");
        }

        let wanted = percent.clamp(0.0, 100.0).round() as u8;
        // Something else, such as nvidia-settings, may have given the fan back.
        if self.set_percent != Some(wanted) || !card.has_fixed_speed()? {
            card.set_fan(wanted)?;
            self.set_percent = Some(wanted);
        }
        self.percent = Some(percent);
        self.release_error = None;

        Ok(())
    }

    fn stands_still(&mut self, percent: f64) -> bool {
        let speed = self
            .reading
            .as_ref()
            .and_then(|reading| reading.fan_percent);
        if percent == 0.0 || speed != Some(0) {
            self.still_readings = 0;
            return false;
        }
        self.still_readings += 1;

        self.still_readings >= MAX_STILL_READINGS
    }

    fn fail(&mut self, message: String) {
        tracing::error!("the graphics card gets its fan back: {message}");
        self.fault = Some(Fault {
            message,
            retry_in: RETRY_AFTER,
        });
        self.release();
    }

    /// Tried again every second until it works.
    pub fn release(&mut self) {
        self.percent = None;
        self.set_percent = None;
        if !self.is_taken {
            return;
        }
        // A card that went away gets its fan back when it returns.
        let Some(card) = &self.card else {
            return;
        };

        match give_back(card.as_ref(), &self.state_directory) {
            Ok(()) => {
                self.is_taken = false;
                self.release_error = None;
                tracing::info!("the graphics card controls its fan");
            }
            Err(error) => {
                if self.release_error.is_none() {
                    tracing::error!("could not give the graphics card its fan back: {error}");
                }
                self.release_error = Some(error);
            }
        }
    }

    pub fn state(&self) -> State {
        let lowest_percent = self.card.as_ref().and_then(|card| card.lowest_percent());

        State {
            card: self.card.as_ref().map(|card| protocol::Card {
                name: card.name().to_owned(),
                has_fan_control: card.lowest_percent().is_some(),
            }),
            problem: self.problem.as_ref().map(ToString::to_string),
            plan: self.plan.clone(),
            default_curve: fan::default_curve(),
            limits: fan::limits(lowest_percent),
            stop_margin_celsius: fan::STOP_MARGIN_CELSIUS,
            lowest_turning_percent: fan::LOWEST_TURNING_PERCENT,
            is_controlling: self.percent.is_some(),
            fault: self.fault_text(),
            reading: self.reading.clone(),
            average_celsius: self.smoother.as_ref().map(Smoother::average_celsius),
            percent: self.percent,
            programs: self
                .card
                .as_ref()
                .map(|card| programs::group(&card.processes(), &self.proc))
                .unwrap_or_default(),
        }
    }

    fn fault_text(&self) -> Option<String> {
        if self.is_taken && self.card.is_none() {
            return Some(
                "The fan keeps its last speed until the card can be reached again.".to_owned(),
            );
        }
        if let Some(error) = &self.release_error {
            return Some(format!(
                "The card did not take its fan back, so the fan keeps its last speed. {error}"
            ));
        }

        self.fault.as_ref().map(|fault| fault.message.clone())
    }
}
