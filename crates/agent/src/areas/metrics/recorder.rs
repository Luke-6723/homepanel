use std::{io, sync::Arc};

use homepanel_protocol::areas::metrics::{Averages, HistoryPoint};

use super::{
    history,
    readings::{self, Counters, Sources},
    temperature::TemperatureWatch,
};
use crate::{
    database::{Database, DatabaseError},
    problems::ProblemBoard,
    thresholds,
};

const SECONDS_PER_MINUTE: i64 = 60;
const AREA: &str = "metrics";

#[derive(Debug, thiserror::Error)]
pub enum RecordError {
    #[error("{0}")]
    Reading(#[from] io::Error),
    #[error("{0}")]
    Database(#[from] DatabaseError),
}

/// Turns readings into one-minute averages, and checks the processor's temperature
/// with them. Works all the time, so it must stay cheap: the counters already hold
/// everything that happened in the minute, and only memory and temperature are read
/// more often.
pub struct Recorder {
    database: Arc<Database>,
    problems: Arc<ProblemBoard>,
    sources: Sources,
    temperature: TemperatureWatch,
    current: Option<Minute>,
}

struct Minute {
    number: i64,
    counters: Counters,
    memory_percent: Average,
    processor_celsius: Average,
}

#[derive(Default)]
struct Average {
    sum: f64,
    count: u32,
}

impl Average {
    fn add(&mut self, value: f64) {
        self.sum += value;
        self.count += 1;
    }

    fn value(&self) -> Option<f64> {
        if self.count == 0 {
            return None;
        }

        Some(self.sum / f64::from(self.count))
    }
}

impl Minute {
    fn start(number: i64, counters: Counters) -> Self {
        Self {
            number,
            counters,
            memory_percent: Average::default(),
            processor_celsius: Average::default(),
        }
    }

    fn finish(&self, counters: &Counters) -> HistoryPoint {
        let activity = counters.activity_since(&self.counters);

        HistoryPoint {
            at: self.number * SECONDS_PER_MINUTE,
            averages: Averages {
                processor_percent: activity.processor_percent,
                memory_percent: self.memory_percent.value().unwrap_or(0.0),
                network_received: activity.network_received,
                network_sent: activity.network_sent,
                disk_read: activity.disk_read,
                disk_written: activity.disk_written,
                processor_celsius: self.processor_celsius.value(),
            },
        }
    }
}

impl Recorder {
    pub fn new(database: Arc<Database>, problems: Arc<ProblemBoard>, sources: Sources) -> Self {
        Self {
            database,
            problems,
            sources,
            temperature: TemperatureWatch::default(),
            current: None,
        }
    }

    /// Call this a few times a minute with the current time.
    pub fn tick(&mut self, now: i64) -> Result<(), RecordError> {
        let number = now / SECONDS_PER_MINUTE;
        let is_current = self
            .current
            .as_ref()
            .is_some_and(|minute| minute.number == number);

        if !is_current {
            let counters = Counters::read(&self.sources)?;
            let finished = self.current.as_ref().map(|minute| minute.finish(&counters));
            self.current = Some(Minute::start(number, counters));
            if let Some(point) = finished {
                self.save(&point, now)?;
            }
        }

        self.sample()
    }

    fn sample(&mut self) -> Result<(), RecordError> {
        let Some(minute) = &mut self.current else {
            return Ok(());
        };
        let memory = readings::read_memory(&self.sources)?;
        let temperatures = readings::read_temperatures(&self.sources);

        minute.memory_percent.add(memory.used_percent());
        if let Some(celsius) = readings::processor_celsius(&temperatures) {
            minute.processor_celsius.add(celsius);
        }

        Ok(())
    }

    fn save(&mut self, point: &HistoryPoint, now: i64) -> Result<(), RecordError> {
        let limit = {
            let mut connection = self.database.lock();
            history::add(&mut connection, point, now)?;
            thresholds::load(&connection)?.processor_celsius
        };
        // Without a reading the last answer stands: unknown is not the same as cool.
        let Some(celsius) = point.averages.processor_celsius else {
            return Ok(());
        };
        let problem = self.temperature.check(celsius, limit);
        self.problems.publish(AREA, problem.into_iter().collect());

        Ok(())
    }
}
