use std::time::Duration;

use homepanel_protocol::areas::{
    logs::LogEntry,
    runners::{Job, JobResult},
};

use super::units::runner_name;
use crate::{areas::logs::entry, command};

const TIMEOUT: Duration = Duration::from_secs(20);
const SINCE: &str = "--since=-7d";

/// What a runner wrote about its work in its own log. GitHub is not asked, so this needs
/// no token.
pub struct RunnerLog {
    pub is_connected: bool,
    /// The oldest first. Only the last one can still be running.
    pub jobs: Vec<Job>,
}

impl RunnerLog {
    /// Ends a job of which the runner did not say that it finished.
    pub fn interrupt(&mut self, at: Option<i64>) {
        self.finish(JobResult::Interrupted, at);
    }

    fn finish(&mut self, result: JobResult, at: Option<i64>) {
        if let Some(job) = self.jobs.last_mut()
            && job.result == JobResult::Running
        {
            job.result = result;
            job.finished_at = at;
        }
    }
}

pub fn read(units: &[String]) -> Result<Vec<RunnerLog>, String> {
    if units.is_empty() {
        return Ok(Vec::new());
    }
    // `--unit` with a pattern would take seconds, and this milliseconds.
    let matches: Vec<_> = units
        .iter()
        .map(|unit| format!("_SYSTEMD_UNIT={unit}"))
        .collect();
    let fields = format!("--output-fields={}", entry::FIELDS);
    let mut arguments = vec![
        "--output=json",
        "--all",
        "--quiet",
        "--no-pager",
        SINCE,
        &fields,
    ];
    arguments.extend(matches.iter().map(String::as_str));
    let printed = command::run("journalctl", &arguments, TIMEOUT)?;

    let entries: Vec<LogEntry> = printed
        .lines()
        .filter_map(|line| entry::parse(line.as_bytes()))
        .map(|parsed| parsed.entry)
        .collect();

    Ok(units.iter().map(|unit| to_log(unit, &entries)).collect())
}

/// `entries` may hold those of other units.
pub fn to_log(unit: &str, entries: &[LogEntry]) -> RunnerLog {
    let mut log = RunnerLog {
        is_connected: true,
        jobs: Vec::new(),
    };

    for entry in entries {
        if entry.unit.as_deref() == Some(unit) {
            add_entry(&mut log, runner_name(unit), entry);
        }
    }

    log
}

fn add_entry(log: &mut RunnerLog, runner: &str, entry: &LogEntry) {
    if entry.message.starts_with("Starting Runner listener") {
        log.interrupt(Some(entry.at));
        log.is_connected = true;
        return;
    }
    // Everything else begins with a time, as in "2026-01-31 12:00:00Z: Running job: test".
    let Some((_, event)) = entry.message.split_once("Z: ") else {
        return;
    };

    if event.starts_with("Runner connect error") {
        log.is_connected = false;
    } else if event.starts_with("Runner reconnected") || event == "Listening for Jobs" {
        log.is_connected = true;
    } else if let Some(name) = event.strip_prefix("Running job: ") {
        log.interrupt(Some(entry.at));
        log.is_connected = true;
        log.jobs.push(Job {
            name: name.to_owned(),
            runner: runner.to_owned(),
            started_at: entry.at,
            finished_at: None,
            result: JobResult::Running,
        });
    } else if let Some((_, result)) = event.rsplit_once(" completed with result: ") {
        log.finish(to_result(result), Some(entry.at));
    }
}

fn to_result(word: &str) -> JobResult {
    match word {
        "Succeeded" => JobResult::Succeeded,
        "Failed" => JobResult::Failed,
        "Canceled" => JobResult::Canceled,
        "Abandoned" => JobResult::Interrupted,
        _ => JobResult::Other,
    }
}
