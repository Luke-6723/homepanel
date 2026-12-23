use std::{io, time::Duration};

use homepanel_protocol::areas::metrics::LiveReadings;
use tokio::{
    sync::{Notify, watch},
    task,
    time::{self, MissedTickBehavior},
};

use super::readings::{self, Counters, Sources};

const INTERVAL: Duration = Duration::from_secs(2);
/// Rates need two samples. The first viewer waits this long for them.
const FIRST_INTERVAL: Duration = Duration::from_millis(500);

/// One sampler for all viewers, which rests while there are none.
#[derive(Default)]
pub struct Live {
    latest: watch::Sender<Option<LiveReadings>>,
    viewer_arrived: Notify,
}

impl Live {
    pub fn watch(&self) -> watch::Receiver<Option<LiveReadings>> {
        let receiver = self.latest.subscribe();
        self.viewer_arrived.notify_one();

        receiver
    }

    pub async fn run(&self, sources: Sources) {
        loop {
            self.viewer_arrived.notified().await;
            if let Err(error) = self.sample_while_watched(&sources).await {
                tracing::error!("could not take live readings: {error}");
                time::sleep(INTERVAL).await;
            }
            self.latest.send_replace(None);
            if self.latest.receiver_count() > 0 {
                self.viewer_arrived.notify_one();
            }
        }
    }

    async fn sample_while_watched(&self, sources: &Sources) -> io::Result<()> {
        if self.latest.receiver_count() == 0 {
            return Ok(());
        }
        let mut earlier = read_counters(sources).await?;
        time::sleep(FIRST_INTERVAL).await;
        let mut ticks = time::interval(INTERVAL);
        ticks.set_missed_tick_behavior(MissedTickBehavior::Delay);

        loop {
            ticks.tick().await;
            if self.latest.receiver_count() == 0 {
                return Ok(());
            }
            let (counters, readings) = take_readings(sources, earlier).await?;
            earlier = counters;
            self.latest.send_replace(Some(readings));
        }
    }
}

async fn read_counters(sources: &Sources) -> io::Result<Counters> {
    let sources = sources.clone();

    task::spawn_blocking(move || Counters::read(&sources)).await?
}

async fn take_readings(
    sources: &Sources,
    earlier: Counters,
) -> io::Result<(Counters, LiveReadings)> {
    let sources = sources.clone();

    task::spawn_blocking(move || {
        let counters = Counters::read(&sources)?;
        let activity = counters.activity_since(&earlier);
        let memory = readings::read_memory(&sources)?;
        let readings = LiveReadings {
            uptime_seconds: readings::read_uptime_seconds(&sources)?,
            processor_threads: processor_threads(),
            processor_percent: activity.processor_percent,
            memory_used_bytes: memory.used_bytes,
            memory_total_bytes: memory.total_bytes,
            network_received: activity.network_received,
            network_sent: activity.network_sent,
            disk_read: activity.disk_read,
            disk_written: activity.disk_written,
            temperatures: readings::read_temperatures(&sources),
        };
        Ok((counters, readings))
    })
    .await?
}

fn processor_threads() -> u32 {
    let threads = std::thread::available_parallelism().map_or(1, usize::from);

    u32::try_from(threads).unwrap_or(u32::MAX)
}
