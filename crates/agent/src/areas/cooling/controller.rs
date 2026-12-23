//! Decides once a second who controls the fan, and how fast it turns.

use std::{path::PathBuf, time::Duration};

use homepanel_protocol::areas::cooling::{Control, Fan, Plan, State};

use super::{
    curve::{self, Smoother},
    hardware::{self, Channel, FanError},
};
use crate::areas::metrics::readings::{self, Sources};

/// A driver can be loaded or removed at any time.
const SEARCH_INTERVAL: Duration = Duration::from_secs(10);
/// How many readings in a row may be missing, or say that the fan stands still.
const MAX_FAILED_READINGS: u32 = 3;
const MAX_STILL_READINGS: u32 = 8;
const RETRY_AFTER: Duration = Duration::from_secs(300);

pub struct Sample {
    pub celsius: Option<f64>,
    pub average_celsius: Option<f64>,
    pub rpm: Option<u32>,
}

struct Fault {
    message: String,
    retry_in: Duration,
}

pub struct Controller {
    sources: Sources,
    state_directory: PathBuf,
    plan: Plan,
    channels: Vec<Channel>,
    since_search: Duration,
    smoother: Option<Smoother>,
    celsius: Option<f64>,
    missing_readings: u32,
    still_readings: u32,
    is_taken: bool,
    fault: Option<Fault>,
}

impl Controller {
    /// Starts by giving back a fan that an earlier run left behind.
    pub fn new(sources: Sources, state_directory: PathBuf, plan: Plan) -> Self {
        let channels = hardware::find(&sources.sys);
        let mut controller = Self {
            sources,
            state_directory,
            plan,
            channels,
            since_search: Duration::ZERO,
            smoother: None,
            celsius: None,
            missing_readings: 0,
            still_readings: 0,
            is_taken: true,
            fault: None,
        };
        controller.release();

        controller
    }

    pub fn change_plan(&mut self, plan: Plan) {
        if plan == self.plan {
            return;
        }
        if plan.fan_id != self.plan.fan_id {
            self.release();
        }
        self.plan = plan;
        self.fault = None;
    }

    pub fn tick(&mut self, elapsed: Duration) -> Sample {
        self.search(elapsed);
        self.read_temperature(elapsed);
        self.control(elapsed);

        Sample {
            celsius: self.celsius,
            average_celsius: self.average_celsius(),
            rpm: self.channel().and_then(Channel::rpm),
        }
    }

    fn search(&mut self, elapsed: Duration) {
        self.since_search += elapsed;
        if self.since_search >= SEARCH_INTERVAL {
            self.since_search = Duration::ZERO;
            self.channels = hardware::find(&self.sources.sys);
        }
    }

    fn read_temperature(&mut self, elapsed: Duration) {
        self.celsius = readings::read_processor_celsius(&self.sources);
        let Some(celsius) = self.celsius else {
            self.missing_readings += 1;
            if self.missing_readings >= MAX_FAILED_READINGS {
                self.smoother = None;
            }
            return;
        };

        self.missing_readings = 0;
        match &mut self.smoother {
            Some(smoother) => smoother.update(celsius, elapsed, &self.plan.curve),
            None => self.smoother = Some(Smoother::new(celsius, &self.plan.curve)),
        }
    }

    fn control(&mut self, elapsed: Duration) {
        if self.plan.control == Control::Firmware || self.is_waiting(elapsed) {
            self.release();
            return;
        }
        let Some(percent) = self.smoother.as_ref().map(Smoother::percent) else {
            self.release();
            return;
        };

        if let Err(error) = self.drive(percent) {
            self.fail(error.to_string());
        } else if self.stands_still() {
            self.fail("The fan stopped turning.".to_owned());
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

    fn drive(&mut self, percent: f64) -> Result<(), FanError> {
        let channel = self.channel().ok_or(FanError::Missing)?;
        if self.is_taken {
            return channel.set(percent);
        }

        let result = channel.take(percent, &self.state_directory);
        // Also after an error: the mode may have changed before it.
        self.is_taken = true;
        self.still_readings = 0;
        if result.is_ok() {
            tracing::info!("homepanel controls the processor fan");
        }

        result
    }

    fn stands_still(&mut self) -> bool {
        if self.channel().and_then(Channel::rpm).unwrap_or(0) > 0 {
            self.still_readings = 0;
            return false;
        }
        self.still_readings += 1;

        self.still_readings >= MAX_STILL_READINGS
    }

    fn fail(&mut self, message: String) {
        tracing::error!("the firmware gets the fan back: {message}");
        self.fault = Some(Fault {
            message,
            retry_in: RETRY_AFTER,
        });
        self.release();
    }

    /// Tried again every second until it works.
    fn release(&mut self) {
        if !self.is_taken {
            return;
        }

        match hardware::release(&self.sources.sys, &self.state_directory) {
            Ok(was_taken) => {
                self.is_taken = false;
                if was_taken {
                    tracing::info!("the firmware controls the processor fan");
                }
            }
            // The chip went with its driver. The note stays for when it comes back.
            Err(FanError::Missing) => {}
            Err(error) => tracing::error!("could not give the fan back: {error}"),
        }
    }

    fn channel(&self) -> Option<&Channel> {
        let Some(id) = &self.plan.fan_id else {
            return only_turning(&self.channels);
        };

        self.channels.iter().find(|channel| channel.id == *id)
    }

    fn average_celsius(&self) -> Option<f64> {
        self.smoother.as_ref().map(Smoother::average_celsius)
    }

    pub fn state(&self) -> State {
        let is_controlling = self.is_taken && self.fault.is_none() && self.smoother.is_some();
        let mut percent = None;
        if is_controlling {
            percent = self.smoother.as_ref().map(Smoother::percent);
        }

        State {
            plan: self.plan.clone(),
            default_curve: curve::default_curve(),
            firmware_curve: self.channel().and_then(Channel::firmware_curve),
            limits: curve::limits(),
            fans: self
                .channels
                .iter()
                .map(|channel| Fan {
                    id: channel.id.clone(),
                    name: channel.name.clone(),
                    rpm: channel.rpm(),
                })
                .collect(),
            fan_id: self.channel().map(|channel| channel.id.clone()),
            is_controlling,
            fault: self.reason(),
            celsius: self.celsius,
            average_celsius: self.average_celsius(),
            percent,
        }
    }

    fn reason(&self) -> Option<String> {
        if self.plan.control == Control::Firmware {
            return None;
        }
        if self.smoother.is_none() {
            return Some("The processor's temperature cannot be read.".to_owned());
        }

        self.fault.as_ref().map(|fault| fault.message.clone())
    }
}

/// With several fans, only the user knows which one cools the processor.
pub fn only_turning(channels: &[Channel]) -> Option<&Channel> {
    let mut turning = channels
        .iter()
        .filter(|channel| channel.rpm().is_some_and(|rpm| rpm > 0));
    let first = turning.next()?;
    if turning.next().is_some() {
        return None;
    }

    Some(first)
}
