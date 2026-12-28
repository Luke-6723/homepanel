//! The fan curve of a graphics card. It is smoothed like the processor's, but the fan may
//! stand still while the card is cool.

use homepanel_protocol::areas::graphics::{CurvePoint, Limits, Plan};

use crate::areas::cooling::curve::{self, Smoother};

/// Fans do not turn reliably below this, so a lower speed is a fan that stands still.
pub const LOWEST_TURNING_PERCENT: u8 = 20;
/// A turning fan only stops below this, so that it does not start and stop all the time.
const STOPS_BELOW_PERCENT: f64 = 15.0;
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
        min_percent: lowest_percent.unwrap_or(0),
        ..curve::limits()
    }
}

/// Refuses every curve that could let the card get too hot.
pub fn validate(points: &[CurvePoint], limits: &Limits) -> Result<(), String> {
    curve::validate_shape(points)?;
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
    is_cool: bool,
    is_turning: bool,
}

impl Stop {
    /// The speed to set. 0 is a fan that stands still.
    pub fn percent(&mut self, smoother: &Smoother, plan: &Plan) -> f64 {
        self.check_cool(smoother, plan);
        let mut wanted = smoother.percent();
        if self.is_cool {
            wanted = 0.0;
        }

        let lowest = f64::from(LOWEST_TURNING_PERCENT);
        if wanted >= lowest {
            self.is_turning = true;
        } else if wanted < STOPS_BELOW_PERCENT {
            self.is_turning = false;
        }
        if !self.is_turning {
            return 0.0;
        }

        wanted.max(lowest)
    }

    fn check_cool(&mut self, smoother: &Smoother, plan: &Plan) {
        let Some(first) = plan.curve.first().filter(|_| plan.stops_when_cool) else {
            self.is_cool = false;
            return;
        };
        let start = f64::from(first.celsius);
        let average = smoother.average_celsius();
        if average >= start || smoother.percent() > f64::from(first.percent) {
            self.is_cool = false;
        } else if average <= start - f64::from(STOP_MARGIN_CELSIUS) {
            self.is_cool = true;
        }
    }
}
