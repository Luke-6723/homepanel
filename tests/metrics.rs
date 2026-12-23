#![allow(clippy::unwrap_used)]

use std::{fs, path::Path, sync::Arc, time::Duration};

use homepanel_agent::{
    areas::{
        Areas, Dependencies,
        metrics::{
            history,
            readings::{self, Counters, Sources},
            recorder::Recorder,
            temperature::TemperatureWatch,
        },
    },
    audit::{self, Actor},
    database::Database,
    problems::ProblemBoard,
    service::unix_time,
    sessions::Session,
    stream::StreamChannel,
};
use homepanel_protocol::{
    AgentError, ProblemKind, StreamMessage,
    areas::{
        AreaRequest, AreaResponse, AreaStreamRequest,
        metrics::{
            Averages, HistoryPoint, HistoryRange, LiveReadings, Part, Request, Response, Retention,
            StreamRequest,
        },
    },
    read_frame,
};
use tempfile::TempDir;
use tokio::{net::UnixStream, time};

const DAY: i64 = 24 * 60 * 60;

/// A server with one network port, one disk and a processor sensor, all made of files.
struct FakeServer {
    folder: TempDir,
    sources: Sources,
}

impl FakeServer {
    fn new() -> Self {
        let folder = TempDir::new().unwrap();
        let sources = Sources {
            proc: folder.path().join("proc"),
            sys: folder.path().join("sys"),
        };
        let server = Self { folder, sources };
        server.write("sys/class/net/eth0/device/vendor", "");
        server.write("sys/block/sda/device/model", "");
        server.write("proc/uptime", "3600.52 1000.00\n");
        server.write("proc/meminfo", "MemTotal: 1000 kB\nMemAvailable: 750 kB\n");
        server.set_counters(0);
        server.set_sensor("hwmon0", "k10temp", "temp1", "Tctl", 60_000);

        server
    }

    fn write(&self, path: &str, content: &str) {
        let path = self.folder.path().join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }

    fn set_sensor(&self, chip: &str, driver: &str, input: &str, label: &str, millidegrees: i64) {
        let folder = format!("sys/class/hwmon/{chip}");
        self.write(&format!("{folder}/name"), &format!("{driver}\n"));
        self.write(&format!("{folder}/{input}_label"), &format!("{label}\n"));
        self.write(
            &format!("{folder}/{input}_input"),
            &format!("{millidegrees}\n"),
        );
    }

    /// Each step adds 25 busy and 75 idle units, and 1000 bytes or sectors.
    fn set_counters(&self, step: u64) {
        let (busy, idle, count) = (step * 25, step * 75, step * 1000);
        self.write("proc/stat", &format!("cpu {busy} 0 0 {idle} 0 0 0 0 0 0\n"));
        let ports = format!(
            "Inter-| Receive\n face |bytes\n  eth0: {count} 0 0 0 0 0 0 0 {count} 0 0 0 0 0 0 0\n docker0: {count} 0 0 0 0 0 0 0 {count} 0 0 0 0 0 0 0\n"
        );
        self.write("proc/net/dev", &ports);
        let disks = format!(
            "8 0 sda 0 0 {count} 0 0 0 {count} 0 0 0 0\n8 1 sda1 0 0 {count} 0 0 0 {count} 0 0 0 0\n"
        );
        self.write("proc/diskstats", &disks);
    }
}

fn open_database(folder: &Path) -> Arc<Database> {
    let database = Database::open(&folder.join("test.db")).unwrap();
    database
        .migrate_area("metrics", history::MIGRATIONS)
        .unwrap();

    Arc::new(database)
}

fn point(at: i64, percent: f64) -> HistoryPoint {
    HistoryPoint {
        at,
        averages: Averages {
            processor_percent: percent,
            memory_percent: percent,
            network_received: 0.0,
            network_sent: 0.0,
            disk_read: 0.0,
            disk_written: 0.0,
            processor_celsius: None,
        },
    }
}

fn alice() -> Actor {
    Actor {
        username: Some("alice".to_owned()),
        client_address: "192.0.2.1".to_owned(),
    }
}

fn alices_session() -> Session {
    Session {
        id: 1,
        username: "alice".to_owned(),
    }
}

#[test]
fn activity_counts_physical_devices_once() {
    let server = FakeServer::new();
    let earlier = Counters::read(&server.sources).unwrap();
    server.set_counters(1);
    std::thread::sleep(Duration::from_millis(5));

    let activity = Counters::read(&server.sources)
        .unwrap()
        .activity_since(&earlier);

    assert!((activity.processor_percent - 25.0).abs() < 0.001);
    assert!((activity.disk_read / activity.network_received - 512.0).abs() < 0.001);
    assert!((activity.disk_written / activity.network_sent - 512.0).abs() < 0.001);
}

#[test]
fn a_device_that_starts_again_from_zero_counts_as_quiet() {
    let server = FakeServer::new();
    server.set_counters(5);
    let earlier = Counters::read(&server.sources).unwrap();
    server.set_counters(1);

    let activity = Counters::read(&server.sources)
        .unwrap()
        .activity_since(&earlier);

    assert!(activity.network_received.abs() < f64::EPSILON);
    assert!(activity.processor_percent.abs() < f64::EPSILON);
}

#[test]
fn temperatures_leave_out_disks_and_sensors_that_are_off() {
    let server = FakeServer::new();
    server.set_sensor("hwmon0", "k10temp", "temp3", "Tccd1", 65_000);
    server.set_sensor("hwmon1", "drivetemp", "temp1", "", 40_000);
    server.set_sensor("hwmon2", "nvme", "temp1", "Composite", 45_000);
    server.set_sensor("hwmon3", "amdgpu", "temp1", "edge", 0);

    let temperatures = readings::read_temperatures(&server.sources);

    assert_eq!(temperatures.len(), 1);
    assert_eq!(temperatures[0].part, Part::Processor);
    assert_eq!(readings::processor_celsius(&temperatures), Some(65.0));
}

#[test]
fn the_real_processor_temperature_wins_over_one_with_an_offset() {
    let server = FakeServer::new();
    server.set_sensor("hwmon0", "k10temp", "temp1", "Tctl", 77_000);
    server.set_sensor("hwmon0", "k10temp", "temp2", "Tdie", 50_000);

    let temperatures = readings::read_temperatures(&server.sources);

    assert_eq!(readings::processor_celsius(&temperatures), Some(50.0));
}

#[test]
fn a_finished_minute_is_saved_as_its_average() {
    let server = FakeServer::new();
    let database = open_database(server.folder.path());
    let problems = Arc::new(ProblemBoard::default());
    let mut recorder = Recorder::new(
        Arc::clone(&database),
        Arc::clone(&problems),
        server.sources.clone(),
    );

    recorder.tick(600).unwrap();
    server.set_sensor("hwmon0", "k10temp", "temp1", "Tctl", 120_000);
    recorder.tick(630).unwrap();
    server.set_counters(1);
    recorder.tick(660).unwrap();

    let saved = history::load(&database.lock(), HistoryRange::Hour, 660).unwrap();
    assert_eq!(saved.points.len(), 1);
    assert_eq!(saved.points[0].at, 600);
    let averages = &saved.points[0].averages;
    assert!((averages.processor_percent - 25.0).abs() < 0.001);
    assert!((averages.memory_percent - 25.0).abs() < 0.001);
    assert_eq!(averages.processor_celsius, Some(90.0));
    let published = problems.all();
    assert_eq!(published.len(), 1);
    assert_eq!(published[0].kind, ProblemKind::Temperature);

    fs::remove_dir_all(server.sources.sys.join("class/hwmon")).unwrap();
    recorder.tick(720).unwrap();
    recorder.tick(780).unwrap();
    assert_eq!(problems.all(), published);
}

#[test]
fn the_temperature_problem_does_not_flap_around_the_limit() {
    let mut watch = TemperatureWatch::default();

    assert!(watch.check(84.9, 85).is_none());
    let started = watch.check(85.0, 85);
    assert!(started.is_some());
    assert_eq!(watch.check(81.0, 85), started);
    assert_eq!(watch.check(95.0, 85), started);
    assert!(watch.check(80.0, 85).is_none());
    assert!(watch.check(84.0, 85).is_none());
}

#[test]
fn history_averages_each_step_and_keeps_the_highest_minute() {
    let folder = TempDir::new().unwrap();
    let database = open_database(folder.path());
    let now = 100 * DAY;
    let mut connection = database.lock();
    for (at, percent) in [(now - 600, 10.0), (now - 540, 30.0), (now, 80.0)] {
        history::add(&mut connection, &point(at, percent), now).unwrap();
    }

    let day = history::load(&connection, HistoryRange::Day, now).unwrap();

    let shown: Vec<_> = day
        .points
        .iter()
        .map(|point| (point.at, point.averages.processor_percent))
        .collect();
    assert_eq!(shown, [(now - 600, 20.0), (now, 80.0)]);
    let summary = day.summary.unwrap();
    assert!((summary.average.processor_percent - 40.0).abs() < 0.001);
    assert!((summary.highest.processor_percent - 80.0).abs() < 0.001);
}

#[test]
fn an_empty_history_has_no_summary() {
    let folder = TempDir::new().unwrap();
    let database = open_database(folder.path());

    let empty = history::load(&database.lock(), HistoryRange::Year, 400 * DAY).unwrap();

    assert!(empty.points.is_empty());
    assert!(empty.summary.is_none());
    assert_eq!(empty.retention_days, 30);
}

#[test]
fn minutes_older_than_the_period_are_removed() {
    let folder = TempDir::new().unwrap();
    let database = open_database(folder.path());
    let mut connection = database.lock();
    history::add(&mut connection, &point(0, 1.0), 0).unwrap();
    history::add(&mut connection, &point(DAY, 2.0), 30 * DAY + 60).unwrap();

    let year = history::load(&connection, HistoryRange::Year, 30 * DAY + 60).unwrap();

    assert_eq!(year.points.len(), 1);
    assert_eq!(year.points[0].at, DAY);
}

#[test]
fn a_shorter_period_that_deletes_history_needs_confirmation() {
    let folder = TempDir::new().unwrap();
    let database = Arc::new(Database::open(&folder.path().join("test.db")).unwrap());
    let areas = Areas::new(Dependencies::new(Arc::clone(&database), folder.path()));
    let now = unix_time();
    history::add(&mut database.lock(), &point(now - 10 * DAY, 1.0), now).unwrap();
    let change = |days, confirmation: Option<&str>| {
        let request = Request::ChangeRetention {
            days,
            confirmation: confirmation.map(str::to_owned),
        };
        areas.handle(&alice(), &alices_session(), AreaRequest::Metrics(request))
    };

    assert!(matches!(change(0, None), Err(AgentError::InvalidInput(_))));
    assert!(matches!(
        change(366, None),
        Err(AgentError::InvalidInput(_))
    ));
    assert!(change(20, None).is_ok());
    assert!(matches!(change(7, None), Err(AgentError::InvalidInput(_))));
    assert!(history::loses_history(&database.lock(), 7, now).unwrap());
    let AreaResponse::Metrics(Response::Retention(saved)) = change(7, Some("7 days")).unwrap()
    else {
        panic!("expected the new period");
    };

    assert_eq!(saved, Retention { days: 7 });
    assert_eq!(history::retention_days(&database.lock()).unwrap(), 7);
    assert!(!history::loses_history(&database.lock(), 7, now).unwrap());
    let recorded = audit::list(&database.lock(), None, now).unwrap();
    assert_eq!(recorded.entries.len(), 2);
    assert_eq!(recorded.entries[0].target, "keep readings for 7 days");
}

#[tokio::test]
async fn live_readings_start_again_for_a_later_viewer() {
    let folder = TempDir::new().unwrap();
    let database = Arc::new(Database::open(&folder.path().join("test.db")).unwrap());
    let areas = Arc::new(Areas::new(Dependencies::new(database, folder.path())));
    areas.start();

    for _ in 0..2 {
        let (mut browser, agent) = UnixStream::pair().unwrap();
        let areas = Arc::clone(&areas);
        let viewer = tokio::spawn(async move {
            let request = AreaStreamRequest::Metrics(StreamRequest::Live);
            areas
                .stream(&alices_session(), request, StreamChannel::new(agent))
                .await
        });

        let next = time::timeout(Duration::from_secs(5), read_frame(&mut browser)).await;
        let StreamMessage::Text(text) = next.unwrap().unwrap() else {
            panic!("expected text");
        };
        let readings: LiveReadings = serde_json::from_str(&text).unwrap();
        assert!(readings.memory_total_bytes > 0);

        drop(browser);
        let ended = time::timeout(Duration::from_secs(5), viewer).await;
        assert!(ended.unwrap().unwrap().is_ok());
    }
}

#[tokio::test]
async fn a_quiet_problem_stream_ends_when_the_browser_leaves() {
    let folder = TempDir::new().unwrap();
    let database = Arc::new(Database::open(&folder.path().join("test.db")).unwrap());
    let areas = Areas::new(Dependencies::new(database, folder.path()));
    let (mut browser, agent) = UnixStream::pair().unwrap();
    let viewer = tokio::spawn(async move {
        let request = AreaStreamRequest::Metrics(StreamRequest::Problems);
        areas
            .stream(&alices_session(), request, StreamChannel::new(agent))
            .await
    });
    let _: StreamMessage = read_frame(&mut browser).await.unwrap();

    drop(browser);

    let ended = time::timeout(Duration::from_secs(2), viewer).await;
    assert!(ended.unwrap().unwrap().is_ok());
}
