//! Turns temperatures into a fan speed that does not follow every short burst.

use std::time::Duration;

use homepanel_protocol::areas::cooling::{CurvePoint, Limits};

pub const FULL_SPEED_CELSIUS: u8 = 88;
/// Full speed ends only this far below, so that it does not switch on and off.
const FULL_SPEED_ENDS_CELSIUS: f64 = 80.0;
const FULL_PERCENT: f64 = 100.0;

const AVERAGE_SECONDS: f64 = 20.0;
/// The average must fall this far before the fan slows down.
const HYSTERESIS_CELSIUS: f64 = 3.0;
const RISE_PERCENT_PER_SECOND: f64 = 4.0;
const FALL_PERCENT_PER_SECOND: f64 = 1.0;
/// After a longer pause, such as a suspend, the old average says nothing.
const LONGEST_STEP: Duration = Duration::from_secs(10);

const MIN_POINTS: usize = 2;
const MAX_POINTS: usize = 8;
const MIN_CELSIUS: u8 = 20;
const MAX_CELSIUS: u8 = 85;
const MIN_PERCENT: u8 = 20;

pub fn default_curve() -> Vec<CurvePoint> {
    [(45, 30), (60, 45), (72, 70), (82, 100)]
        .map(|(celsius, percent)| CurvePoint { celsius, percent })
        .to_vec()
}

pub fn limits() -> Limits {
    Limits {
        min_points: MIN_POINTS,
        max_points: MAX_POINTS,
        min_celsius: MIN_CELSIUS,
        max_celsius: MAX_CELSIUS,
        min_percent: MIN_PERCENT,
        full_speed_celsius: FULL_SPEED_CELSIUS,
    }
}

/// Refuses every curve that could let the processor get too hot.
pub fn validate(curve: &[CurvePoint]) -> Result<(), String> {
    if curve.iter().any(|point| point.percent < MIN_PERCENT) {
        return Err(format!(
            "Choose fan speeds between {MIN_PERCENT} and 100%, so that the fan never stops."
        ));
    }

    validate_shape(curve)
}

/// The rules for every fan, also for one that may stand still.
pub fn validate_shape(curve: &[CurvePoint]) -> Result<(), String> {
    if !(MIN_POINTS..=MAX_POINTS).contains(&curve.len()) {
        return Err(format!(
            "A curve has between {MIN_POINTS} and {MAX_POINTS} points."
        ));
    }
    for point in curve {
        if !(MIN_CELSIUS..=MAX_CELSIUS).contains(&point.celsius) {
            return Err(format!(
                "Choose temperatures between {MIN_CELSIUS} and {MAX_CELSIUS} °C."
            ));
        }
        if point.percent > 100 {
            return Err("Choose fan speeds of 100% or less.".to_owned());
        }
    }
    for pair in curve.windows(2) {
        if pair[1].celsius <= pair[0].celsius {
            return Err("Each temperature must be higher than the one before it.".to_owned());
        }
        if pair[1].percent < pair[0].percent {
            return Err("The fan must not slow down when it gets hotter.".to_owned());
        }
    }
    if curve.last().is_none_or(|point| point.percent != 100) {
        return Err(format!(
            "The last point must be 100%, at {MAX_CELSIUS} °C or less."
        ));
    }

    Ok(())
}

/// The speed on the straight line between the two nearest points.
pub fn percent_at(curve: &[CurvePoint], celsius: f64) -> f64 {
    let mut below: Option<&CurvePoint> = None;
    for point in curve {
        if celsius <= f64::from(point.celsius) {
            return between(below, point, celsius);
        }
        below = Some(point);
    }

    below.map_or(FULL_PERCENT, |point| f64::from(point.percent))
}

fn between(below: Option<&CurvePoint>, above: &CurvePoint, celsius: f64) -> f64 {
    let above_percent = f64::from(above.percent);
    let Some(below) = below else {
        return above_percent;
    };
    let below_percent = f64::from(below.percent);
    let width = f64::from(above.celsius) - f64::from(below.celsius);
    let share = (celsius - f64::from(below.celsius)) / width;

    below_percent + (above_percent - below_percent) * share
}

pub struct Smoother {
    average_celsius: f64,
    /// Follows the average up at once, and down only after `HYSTERESIS_CELSIUS`.
    held_celsius: f64,
    percent: f64,
    is_full_speed: bool,
}

impl Smoother {
    pub fn new(celsius: f64, curve: &[CurvePoint]) -> Self {
        let mut smoother = Self {
            average_celsius: celsius,
            held_celsius: celsius,
            percent: percent_at(curve, celsius),
            is_full_speed: false,
        };
        smoother.check_full_speed(celsius);

        smoother
    }

    pub fn update(&mut self, celsius: f64, elapsed: Duration, curve: &[CurvePoint]) {
        if elapsed > LONGEST_STEP {
            *self = Self::new(celsius, curve);
            return;
        }

        let seconds = elapsed.as_secs_f64();
        let weight = 1.0 - (-seconds / AVERAGE_SECONDS).exp();
        self.average_celsius += (celsius - self.average_celsius) * weight;
        self.held_celsius = self.held_celsius.clamp(
            self.average_celsius,
            self.average_celsius + HYSTERESIS_CELSIUS,
        );

        let change = percent_at(curve, self.held_celsius) - self.percent;
        self.percent += change.clamp(
            -FALL_PERCENT_PER_SECOND * seconds,
            RISE_PERCENT_PER_SECOND * seconds,
        );
        self.check_full_speed(celsius);
    }

    /// Takes the reading itself, because an average would come too late.
    fn check_full_speed(&mut self, celsius: f64) {
        if celsius >= f64::from(FULL_SPEED_CELSIUS) {
            self.is_full_speed = true;
        } else if celsius < FULL_SPEED_ENDS_CELSIUS {
            self.is_full_speed = false;
        }
        if self.is_full_speed {
            self.percent = FULL_PERCENT;
        }
    }

    pub fn average_celsius(&self) -> f64 {
        self.average_celsius
    }

    pub fn percent(&self) -> f64 {
        self.percent
    }
}
