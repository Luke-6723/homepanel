//! The fan curve of a graphics card. It is smoothed like the processor's, but the fan may
//! stand still while the card is cool.

use homepanel_protocol::areas::graphics::{CurvePoint, Limits, Plan};

use crate::areas::cooling::curve::{self, Smoother};

/// Many fans do not start reliably below this.
const MIN_PERCENT: u8 = 30;
/// The fan stops only this far below the first point, so that it does not start and stop
/// all the time.
pub const STOP_MARGIN_CELSIUS: u8 = 5;

pub fn default_curve() -> Vec<CurvePoint> {
    [(55, 30), (65, 45), (75, 70), (83, 100)]
        .map(|(celsius, percent)| CurvePoint { celsius, percent })
        .to_vec()
}

pub fn limits(lowest_percent: Option<u8>) -> Limits {
    Limits {
        min_percent: lowest_percent.unwrap_or(0).max(MIN_PERCENT),
        ..curve::limits()
    }
}

/// Refuses every curve that could let the card get too hot.
pub fn validate(points: &[CurvePoint], limits: &Limits) -> Result<(), String> {
    curve::validate(points)?;
    if points
        .iter()
        .any(|point| point.percent < limits.min_percent)
    {
        return Err(format!(
            "Choose fan speeds between {} and 100%.",
            limits.min_percent
        ));
    }

    Ok(())
}

/// Decides whether the fan stands still.
#[derive(Default)]
pub struct Stop {
    is_stopped: bool,
}

impl Stop {
    /// The speed to set. 0 is a fan that stands still.
    pub fn percent(&mut self, smoother: &Smoother, plan: &Plan) -> f64 {
        let Some(first) = plan.curve.first().filter(|_| plan.stops_when_cool) else {
            self.is_stopped = false;
            return smoother.percent();
        };
        let start = f64::from(first.celsius);
        let average = smoother.average_celsius();
        if average >= start || smoother.percent() > f64::from(first.percent) {
            self.is_stopped = false;
        } else if average <= start - f64::from(STOP_MARGIN_CELSIUS) {
            self.is_stopped = true;
        }
        if self.is_stopped {
            return 0.0;
        }

        smoother.percent()
    }
}
