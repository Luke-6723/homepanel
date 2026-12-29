#![allow(clippy::unwrap_used)]

use std::{
    fs,
    time::{Duration, Instant},
};

use homepanel_agent::areas::runners::{
    jobs::{self, RunnerLog},
    to_state,
    units::{self, Usage},
};
use homepanel_protocol::areas::{
    logs::{LogEntry, Priority},
    runners::{JobResult, RunnerStatus},
};

const UNIT: &str = "actions.runner.example-site.io.builder.service";

fn log(messages: &[&str]) -> RunnerLog {
    let entries: Vec<_> = (100..)
        .zip(messages)
        .map(|(at, message)| LogEntry {
            cursor: String::new(),
            at,
            priority: Priority::Info,
            source: "runsvc.sh".to_owned(),
            unit: Some(UNIT.to_owned()),
            message: (*message).to_owned(),
            is_shortened: false,
        })
        .collect();

    jobs::to_log(UNIT, &entries)
}

fn usage(is_active: bool) -> Usage {
    Usage {
        unit: UNIT.to_owned(),
        is_active,
        memory_bytes: Some(1024),
        memory_peak_bytes: Some(2048),
        memory_limit_bytes: None,
        processor_nanoseconds: Some(5_000_000_000),
        memory_kills: 0,
        read_at: Instant::now(),
    }
}

fn status(is_active: bool, messages: &[&str]) -> RunnerStatus {
    let state = to_state(&[], &[usage(is_active)], vec![log(messages)], 200);

    state.runners[0].status
}

#[test]
fn only_the_services_of_runners_are_found() {
    let folder = tempfile::tempdir().unwrap();
    for name in [
        "actions.runner.example-site.two.service",
        "actions.runner.example-site.one.service",
        "actions.runner.example-site.one.service.d",
        "example.service",
    ] {
        fs::write(folder.path().join(name), "").unwrap();
    }

    let found = units::find_in(folder.path());

    assert_eq!(
        found,
        [
            "actions.runner.example-site.one.service",
            "actions.runner.example-site.two.service"
        ]
    );
    assert!(units::find_in(&folder.path().join("missing")).is_empty());
}

#[test]
fn a_runner_is_named_after_the_last_part_of_its_service() {
    assert_eq!(units::runner_name(UNIT), "builder");
}

#[test]
fn values_that_are_not_set_are_left_out() {
    let printed = "Id=a.service\nActiveState=active\nControlGroup=\nMemoryCurrent=1024\n\
                   MemoryPeak=2048\nMemoryMax=infinity\nCPUUsageNSec=7\n\n\
                   Id=b.service\nActiveState=inactive\nControlGroup=\nMemoryCurrent=[not set]\n";

    let blocks = units::parse(printed);
    let first = units::to_usage("a.service", &blocks[0], Instant::now());
    let second = units::to_usage("b.service", &blocks[1], Instant::now());

    assert_eq!(blocks.len(), 2);
    assert!(first.is_active);
    assert_eq!(first.memory_bytes, Some(1024));
    assert_eq!(first.memory_limit_bytes, None);
    assert_eq!(first.processor_nanoseconds, Some(7));
    assert!(!second.is_active);
    assert_eq!(second.memory_bytes, None);
}

#[test]
fn programs_ended_at_the_memory_limit_are_counted() {
    let events = "low 0\nhigh 0\nmax 12\noom 3\noom_kill 2\noom_group_kill 0\n";

    assert_eq!(units::memory_kills(events), 2);
    assert_eq!(units::memory_kills(""), 0);
}

#[test]
fn processor_use_is_the_difference_between_two_readings() {
    let before = usage(true);
    let mut after = usage(true);
    after.read_at = before.read_at + Duration::from_secs(2);
    after.processor_nanoseconds = Some(8_000_000_000);

    let threads = after.busy_threads_since(&before).unwrap();
    assert!((threads - 1.5).abs() < 0.001);

    after.processor_nanoseconds = Some(1);
    assert_eq!(after.busy_threads_since(&before), None);
}

#[test]
fn jobs_are_read_from_the_log() {
    let log = log(&[
        "Starting Runner listener with startup type: service",
        "2026-01-31 12:00:00Z: Listening for Jobs",
        "2026-01-31 12:00:01Z: Running job: test / Z: linux",
        "2026-01-31 12:00:02Z: Job test / Z: linux completed with result: Succeeded",
        "2026-01-31 12:00:03Z: Running job: build",
        "2026-01-31 12:00:04Z: Job build completed with result: Failed",
        "2026-01-31 12:00:05Z: Running job: deploy",
    ]);

    let [test, build, deploy] = &log.jobs[..] else {
        panic!("expected three jobs, not {}", log.jobs.len());
    };
    assert_eq!(test.name, "test / Z: linux");
    assert_eq!(test.runner, "builder");
    assert_eq!(test.result, JobResult::Succeeded);
    assert_eq!((test.started_at, test.finished_at), (102, Some(103)));
    assert_eq!(build.result, JobResult::Failed);
    assert_eq!(deploy.result, JobResult::Running);
    assert_eq!(deploy.finished_at, None);
}

#[test]
fn the_log_of_another_runner_is_not_used() {
    let entries = [LogEntry {
        cursor: String::new(),
        at: 1,
        priority: Priority::Info,
        source: "runsvc.sh".to_owned(),
        unit: Some("actions.runner.example-site.io.other.service".to_owned()),
        message: "2026-01-31 12:00:00Z: Running job: test".to_owned(),
        is_shortened: false,
    }];

    assert!(jobs::to_log(UNIT, &entries).jobs.is_empty());
}

#[test]
fn a_job_is_interrupted_when_its_runner_starts_again() {
    let log = log(&[
        "2026-01-31 12:00:00Z: Running job: test",
        "Starting Runner listener with startup type: service",
        "2026-01-31 12:00:02Z: Listening for Jobs",
    ]);

    assert_eq!(log.jobs[0].result, JobResult::Interrupted);
    assert_eq!(log.jobs[0].finished_at, Some(101));
}

#[test]
fn the_status_says_what_a_runner_does() {
    let running = "2026-01-31 12:00:00Z: Running job: test";
    let lost = "2026-01-31 12:00:01Z: Runner connect error: no route. Retrying until reconnected.";
    let back = "2026-01-31 12:00:02Z: Runner reconnected.";

    assert_eq!(status(true, &[]), RunnerStatus::Idle);
    assert_eq!(status(true, &[running]), RunnerStatus::Busy);
    assert_eq!(status(true, &[lost]), RunnerStatus::Offline);
    assert_eq!(status(true, &[lost, back]), RunnerStatus::Idle);
    assert_eq!(status(false, &[running]), RunnerStatus::Stopped);
}

#[test]
fn a_stopped_runner_has_no_running_job() {
    let logs = vec![log(&["2026-01-31 12:00:00Z: Running job: test"])];

    let state = to_state(&[], &[usage(false)], logs, 200);

    assert_eq!(state.jobs[0].result, JobResult::Interrupted);
    assert_eq!(state.jobs[0].finished_at, None);
}

#[test]
fn the_newest_jobs_come_first_and_old_ones_are_left_out() {
    let messages: Vec<_> = (0..40)
        .map(|number| format!("2026-01-31 12:00:00Z: Running job: job {number}"))
        .collect();
    let messages: Vec<_> = messages.iter().map(String::as_str).collect();

    let state = to_state(&[], &[usage(true)], vec![log(&messages)], 200);

    assert_eq!(state.jobs.len(), 25);
    assert_eq!(state.jobs[0].name, "job 39");
}
