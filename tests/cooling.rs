#![allow(clippy::unwrap_used)]

use std::{
    fs,
    os::unix::fs::symlink,
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};

use homepanel_agent::{
    areas::{
        Areas, Dependencies,
        cooling::{
            controller::{Controller, Sample},
            curve::{self, Smoother},
            hardware, history,
        },
        metrics::readings::Sources,
    },
    audit::{self, Actor},
    database::Database,
    service::unix_time,
    sessions::Session,
    stream::StreamChannel,
};
use homepanel_protocol::{
    AgentError, StreamMessage,
    areas::{
        AreaRequest, AreaResponse, AreaStreamRequest,
        cooling::{
            Control, CurvePoint, HistoryRange, Plan, Request, Response, State, StreamRequest,
        },
        metrics,
    },
    read_frame,
};
use tempfile::TempDir;
use tokio::{net::UnixStream, time};

const SECOND: Duration = Duration::from_secs(1);
const FAN: &str = "chip.656/pwm1";
const FIRMWARE_MODE: &str = "5";

/// A processor sensor, a mainboard chip with fans and a graphics card, made of files.
struct FakeServer {
    folder: TempDir,
}

impl FakeServer {
    fn new() -> Self {
        let server = Self {
            folder: TempDir::new().unwrap(),
        };
        fs::create_dir(server.state()).unwrap();
        server.add_chip("hwmon0", "pci0000:00/0000:00:18.3", "k10temp");
        server.add_chip("hwmon1", "pci0000:00/0000:01:00.0", "nouveau");
        server.add_chip("hwmon3", "platform/chip.656", "it8655");
        server.add_fan("hwmon1", 1, 1500);
        server.add_fan("hwmon3", 1, 1200);
        server.add_fan("hwmon3", 2, 0);
        server.heat(40);

        server
    }

    fn state(&self) -> PathBuf {
        self.folder.path().join("state")
    }

    fn sys(&self) -> PathBuf {
        self.folder.path().join("sys")
    }

    fn sources(&self) -> Sources {
        Sources {
            sys: self.sys(),
            ..Sources::default()
        }
    }

    fn add_chip(&self, hwmon: &str, device: &str, driver: &str) {
        let real = self.sys().join(format!("devices/{device}/hwmon/{hwmon}"));
        fs::create_dir_all(&real).unwrap();
        fs::write(real.join("name"), format!("{driver}\n")).unwrap();
        fs::create_dir_all(self.sys().join("class/hwmon")).unwrap();
        symlink(&real, self.sys().join("class/hwmon").join(hwmon)).unwrap();
    }

    fn add_fan(&self, hwmon: &str, number: u32, rpm: u32) {
        self.write(&format!("{hwmon}/pwm{number}"), "51");
        self.write(&format!("{hwmon}/pwm{number}_enable"), FIRMWARE_MODE);
        self.write(&format!("{hwmon}/fan{number}_input"), &rpm.to_string());
    }

    fn write(&self, file: &str, content: &str) {
        fs::write(self.sys().join("class/hwmon").join(file), content).unwrap();
    }

    fn read(&self, file: &str) -> String {
        fs::read_to_string(self.sys().join("class/hwmon").join(file)).unwrap()
    }

    fn mode(&self) -> String {
        self.read("hwmon3/pwm1_enable")
    }

    fn duty(&self) -> u32 {
        self.read("hwmon3/pwm1").parse().unwrap()
    }

    fn heat(&self, celsius: u32) {
        self.write("hwmon0/temp1_input", &format!("{}\n", celsius * 1000));
    }

    fn controller(&self, plan: Plan) -> Controller {
        Controller::new(self.sources(), self.state(), plan)
    }

    fn areas(&self) -> Areas {
        let database = Database::open(&self.state().join("test.db")).unwrap();
        let mut dependencies = Dependencies::new(Arc::new(database), &self.state());
        dependencies.sources = self.sources();

        Areas::new(dependencies)
    }
}

fn curve_plan() -> Plan {
    Plan {
        control: Control::Curve,
        curve: curve::default_curve(),
        fan_id: Some(FAN.to_owned()),
    }
}

fn firmware_plan() -> Plan {
    Plan {
        control: Control::Firmware,
        ..curve_plan()
    }
}

fn points(points: &[(u8, u8)]) -> Vec<CurvePoint> {
    points
        .iter()
        .map(|&(celsius, percent)| CurvePoint { celsius, percent })
        .collect()
}

fn ask(areas: &Areas, request: Request) -> Result<Response, AgentError> {
    let alice = Actor {
        username: Some("alice".to_owned()),
        client_address: "192.0.2.1".to_owned(),
    };

    match areas.handle(&alice, &alices_session(), AreaRequest::Cooling(request))? {
        AreaResponse::Cooling(response) => Ok(response),
        other => panic!("unexpected answer {other:?}"),
    }
}

fn alices_session() -> Session {
    Session {
        id: 1,
        username: "alice".to_owned(),
    }
}

#[test]
fn the_default_curve_is_allowed_and_has_no_cliff() {
    let curve = curve::default_curve();

    assert!(curve::validate(&curve).is_ok());
    for celsius in 20..100 {
        let step = curve::percent_at(&curve, f64::from(celsius + 1))
            - curve::percent_at(&curve, f64::from(celsius));
        assert!((0.0..=5.0).contains(&step), "{step} at {celsius}");
    }
}

#[test]
fn curves_that_could_cook_the_processor_are_refused() {
    let refused: &[&[(u8, u8)]] = &[
        &[],
        &[(80, 100)],
        &[(40, 30), (80, 90)],
        &[(40, 30), (86, 100)],
        &[(40, 19), (80, 100)],
        &[(40, 50), (60, 40), (80, 100)],
        &[(60, 40), (60, 50), (80, 100)],
        &[(60, 40), (50, 50), (80, 100)],
        &[(19, 40), (80, 100)],
    ];

    for curve in refused {
        assert!(curve::validate(&points(curve)).is_err(), "{curve:?}");
    }
}

#[test]
fn a_short_burst_hardly_moves_the_fan() {
    let curve = curve::default_curve();
    let mut smoother = Smoother::new(42.0, &curve);
    let before = smoother.percent();

    for _ in 0..3 {
        smoother.update(65.0, SECOND, &curve);
    }

    assert!(smoother.percent() - before < 3.0, "{}", smoother.percent());
}

#[test]
fn a_long_load_speeds_the_fan_up_gradually_and_it_slows_down_slower() {
    let curve = curve::default_curve();
    let mut smoother = Smoother::new(40.0, &curve);
    let mut previous = smoother.percent();

    for _ in 0..180 {
        smoother.update(75.0, SECOND, &curve);
        assert!((0.0..=4.001).contains(&(smoother.percent() - previous)));
        previous = smoother.percent();
    }
    assert!((previous - 79.0).abs() < 1.0, "{previous}");

    for _ in 0..180 {
        smoother.update(40.0, SECOND, &curve);
        assert!((0.0..=1.001).contains(&(previous - smoother.percent())));
        previous = smoother.percent();
    }
    assert!((previous - 30.0).abs() < 1.0, "{previous}");
}

#[test]
fn small_changes_do_not_move_the_fan() {
    let curve = curve::default_curve();
    let mut smoother = Smoother::new(60.0, &curve);
    for _ in 0..60 {
        smoother.update(60.0, SECOND, &curve);
    }
    let before = smoother.percent();

    for _ in 0..120 {
        smoother.update(58.0, SECOND, &curve);
    }

    assert!((smoother.percent() - before).abs() < 0.01);
}

#[test]
fn a_high_reading_means_full_speed_at_once_until_it_is_clearly_lower() {
    let curve = curve::default_curve();
    let mut smoother = Smoother::new(40.0, &curve);

    smoother.update(88.0, SECOND, &curve);
    assert!((smoother.percent() - 100.0).abs() < f64::EPSILON);
    smoother.update(81.0, SECOND, &curve);
    assert!((smoother.percent() - 100.0).abs() < f64::EPSILON);
    smoother.update(79.0, SECOND, &curve);
    assert!(smoother.percent() < 100.0);
}

#[test]
fn only_mainboard_fans_are_found() {
    let server = FakeServer::new();

    let ids: Vec<_> = hardware::find(&server.sys())
        .into_iter()
        .map(|channel| channel.id)
        .collect();

    assert_eq!(ids, [FAN, "chip.656/pwm2"]);
}

#[test]
fn the_firmware_curve_is_read_from_chips_that_tell_it() {
    let server = FakeServer::new();
    assert_eq!(hardware::find(&server.sys())[0].firmware_curve(), None);
    server.write("hwmon3/pwm1_auto_start", "51");
    server.write("hwmon3/pwm1_auto_slope", "22");
    server.write("hwmon3/pwm1_auto_point2_temp", "20000");
    server.write("hwmon3/pwm1_auto_point3_temp", "70000");

    let curve = hardware::find(&server.sys())[0].firmware_curve();

    assert_eq!(curve, Some(points(&[(20, 20), (70, 74), (70, 100)])));
}

#[test]
fn the_curve_drives_the_fan_and_the_firmware_gets_it_back() {
    let server = FakeServer::new();
    let mut controller = server.controller(curve_plan());

    controller.tick(SECOND);
    assert_eq!(server.mode(), "1");
    assert_eq!(server.duty(), 77);
    assert!(controller.state().is_controlling);

    controller.change_plan(firmware_plan());
    controller.tick(SECOND);
    assert_eq!(server.mode(), FIRMWARE_MODE);
    assert!(!controller.state().is_controlling);
    assert_eq!(controller.state().percent, None);
    assert_eq!(server.read("hwmon1/pwm1_enable"), FIRMWARE_MODE);
}

#[test]
fn a_plan_for_the_firmware_never_touches_the_fan() {
    let server = FakeServer::new();
    let mut controller = server.controller(firmware_plan());

    for _ in 0..5 {
        controller.tick(SECOND);
    }

    assert_eq!(server.mode(), FIRMWARE_MODE);
    assert_eq!(server.duty(), 51);
}

#[test]
fn a_hot_processor_gets_full_speed_in_the_same_second() {
    let server = FakeServer::new();
    let mut controller = server.controller(curve_plan());
    controller.tick(SECOND);

    server.heat(90);
    controller.tick(SECOND);

    assert_eq!(server.duty(), 255);
}

#[test]
fn the_firmware_takes_over_while_the_sensor_cannot_be_read() {
    let server = FakeServer::new();
    let mut controller = server.controller(curve_plan());
    controller.tick(SECOND);

    server.write("hwmon0/temp1_input", "");
    for _ in 0..3 {
        controller.tick(SECOND);
    }
    assert_eq!(server.mode(), FIRMWARE_MODE);
    assert!(controller.state().fault.unwrap().contains("temperature"));

    server.heat(50);
    controller.tick(SECOND);
    assert_eq!(server.mode(), "1");
    assert_eq!(controller.state().fault, None);
}

#[test]
fn a_fan_that_stands_still_goes_back_to_the_firmware_and_is_tried_again_later() {
    let server = FakeServer::new();
    let mut controller = server.controller(curve_plan());
    controller.tick(SECOND);

    server.write("hwmon3/fan1_input", "0");
    for _ in 0..8 {
        controller.tick(SECOND);
    }
    assert_eq!(server.mode(), FIRMWARE_MODE);
    assert_eq!(
        controller.state().fault.as_deref(),
        Some("The fan stopped turning.")
    );

    server.write("hwmon3/fan1_input", "1200");
    controller.tick(Duration::from_secs(300));
    assert_eq!(server.mode(), "1");
}

#[test]
fn a_mode_that_something_else_changed_is_set_again() {
    let server = FakeServer::new();
    let mut controller = server.controller(curve_plan());
    controller.tick(SECOND);

    server.write("hwmon3/pwm1_enable", "2");
    controller.tick(SECOND);

    assert_eq!(server.mode(), "1");
}

#[test]
fn a_fan_that_is_already_in_manual_mode_is_left_alone() {
    let server = FakeServer::new();
    server.write("hwmon3/pwm1_enable", "1");
    let mut controller = server.controller(curve_plan());

    controller.tick(SECOND);

    assert_eq!(server.duty(), 51);
    assert!(controller.state().fault.is_some());
}

#[test]
fn a_crashed_run_is_cleaned_up_by_the_release_command_or_the_next_start() {
    let server = FakeServer::new();
    let mut controller = server.controller(curve_plan());
    controller.tick(SECOND);
    // Dropping runs no clean-up, like SIGKILL.
    drop(controller);
    assert_eq!(server.mode(), "1");

    assert!(hardware::release(&server.sys(), &server.state()).unwrap());
    assert_eq!(server.mode(), FIRMWARE_MODE);
    assert!(!hardware::release(&server.sys(), &server.state()).unwrap());

    server.controller(curve_plan()).tick(SECOND);
    assert_eq!(server.mode(), "1");
    let _next = server.controller(firmware_plan());
    assert_eq!(server.mode(), FIRMWARE_MODE);
}

#[test]
fn a_fan_whose_driver_went_away_is_given_back_when_it_returns() {
    let server = FakeServer::new();
    server.controller(curve_plan()).tick(SECOND);
    let class = server.sys().join("class/hwmon/hwmon3");
    let real = fs::canonicalize(&class).unwrap();
    fs::remove_file(&class).unwrap();
    assert!(hardware::release(&server.sys(), &server.state()).is_err());

    symlink(&real, &class).unwrap();

    assert!(hardware::release(&server.sys(), &server.state()).unwrap());
    assert_eq!(server.mode(), FIRMWARE_MODE);
}

#[test]
fn a_saved_plan_names_the_fan_and_is_recorded() {
    let server = FakeServer::new();
    let areas = server.areas();
    let plan = Plan {
        fan_id: None,
        ..curve_plan()
    };

    let response = ask(&areas, Request::ChangePlan(plan.clone())).unwrap();

    let Response::Plan(saved) = response else {
        panic!("expected the plan");
    };
    assert_eq!(saved.fan_id.as_deref(), Some(FAN));
    let database = Database::open(&server.state().join("test.db")).unwrap();
    let recorded = audit::list(&database.lock(), None, unix_time()).unwrap();
    assert_eq!(recorded.entries[0].target, "control the fan with a curve");

    server.write("hwmon3/fan2_input", "900");
    let refused = ask(&areas, Request::ChangePlan(plan)).unwrap_err();
    assert!(matches!(refused, AgentError::InvalidInput(text) if text.contains("Choose the fan")));
}

#[test]
fn a_curve_without_a_fan_controller_or_with_a_bad_point_is_refused() {
    let server = FakeServer::new();
    let areas = server.areas();
    let bad = Plan {
        curve: points(&[(40, 10), (80, 100)]),
        ..curve_plan()
    };
    assert!(ask(&areas, Request::ChangePlan(bad)).is_err());

    fs::remove_file(server.sys().join("class/hwmon/hwmon3")).unwrap();
    let refused = ask(&areas, Request::ChangePlan(curve_plan())).unwrap_err();
    assert!(matches!(refused, AgentError::InvalidInput(text) if text.contains("No supported fan")));
}

#[test]
fn history_shows_the_fan_beside_the_temperature() {
    let folder = TempDir::new().unwrap();
    let database = Database::open(&folder.path().join("test.db")).unwrap();
    database
        .migrate_area(
            "metrics",
            homepanel_agent::areas::metrics::history::MIGRATIONS,
        )
        .unwrap();
    database
        .migrate_area("cooling", history::MIGRATIONS)
        .unwrap();
    let mut connection = database.lock();
    let now = 1_700_000_040;
    let averages = metrics::Averages {
        processor_percent: 0.0,
        memory_percent: 0.0,
        network_received: 0.0,
        network_sent: 0.0,
        disk_read: 0.0,
        disk_written: 0.0,
        processor_celsius: Some(50.0),
    };
    for at in [now - 120, now - 60] {
        let point = metrics::HistoryPoint {
            at,
            averages: averages.clone(),
        };
        homepanel_agent::areas::metrics::history::add(&mut connection, &point, now).unwrap();
    }
    let mut minute = history::Minute::start(now - 60);
    for (celsius, rpm) in [(48.0, 1000), (70.0, 1400)] {
        minute.add(&Sample {
            celsius: Some(celsius),
            average_celsius: Some(50.0),
            rpm: Some(rpm),
        });
    }
    history::save(&connection, &minute).unwrap();

    let loaded = history::load(&connection, metrics::HistoryRange::Hour, now).unwrap();

    assert_eq!(loaded.points.len(), 2);
    assert_eq!(loaded.points[0].rpm, None);
    assert_eq!(loaded.points[1].average_celsius, Some(50.0));
    assert_eq!(loaded.points[1].highest_celsius, Some(70.0));
    assert_eq!(loaded.points[1].rpm, Some(1200.0));
}

#[tokio::test(flavor = "multi_thread")]
async fn the_running_area_streams_its_state_and_keeps_recent_history() {
    let server = FakeServer::new();
    let areas = Arc::new(server.areas());
    areas.start();
    let (mut browser, agent) = UnixStream::pair().unwrap();
    let streaming = Arc::clone(&areas);
    let viewer = tokio::spawn(async move {
        let request = AreaStreamRequest::Cooling(StreamRequest::Live);
        streaming
            .stream(&alices_session(), request, StreamChannel::new(agent))
            .await
    });

    let next = time::timeout(Duration::from_secs(5), read_frame(&mut browser)).await;
    let StreamMessage::Text(text) = next.unwrap().unwrap() else {
        panic!("expected text");
    };
    let state: State = serde_json::from_str(&text).unwrap();
    assert_eq!(state.fan_id.as_deref(), Some(FAN));
    assert_eq!(state.celsius, Some(40.0));
    assert!(!state.is_controlling);

    let recent = Request::History {
        range: HistoryRange::Recent,
    };
    let Response::History(history) = ask(&areas, recent).unwrap() else {
        panic!("expected history");
    };
    assert_eq!(history.points[0].rpm, Some(1200.0));

    drop(browser);
    let ended = time::timeout(Duration::from_secs(3), viewer).await;
    assert!(ended.unwrap().unwrap().is_ok());
    assert!(Path::new(&server.state()).exists());
}
