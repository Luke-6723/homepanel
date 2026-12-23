use homepanel_protocol::{Problem, ProblemKind, Severity};

/// The problem ends only this far below the limit, so that a processor that stays
/// close to the limit does not cause one alert after another.
const MARGIN_CELSIUS: f64 = 5.0;

/// Remembers whether the processor is too hot.
#[derive(Default)]
pub struct TemperatureWatch {
    /// The reading that started the problem. The text keeps it, because a problem
    /// should not change while it lasts.
    started_at_celsius: Option<f64>,
}

impl TemperatureWatch {
    /// Takes the average of the last minute, so that a short peak is not a problem.
    pub fn check(&mut self, celsius: f64, limit: u8) -> Option<Problem> {
        let limit_celsius = f64::from(limit);
        self.started_at_celsius = match self.started_at_celsius {
            Some(started) if celsius > limit_celsius - MARGIN_CELSIUS => Some(started),
            None if celsius >= limit_celsius => Some(celsius),
            _ => None,
        };

        self.started_at_celsius.map(|started| Problem {
            kind: ProblemKind::Temperature,
            subject: "processor".to_owned(),
            severity: Severity::Warning,
            title: "The processor is too hot".to_owned(),
            detail: format!(
                "It averaged {started:.0} °C for a minute. The limit is {limit} °C. Check the fans and the airflow."
            ),
        })
    }
}
