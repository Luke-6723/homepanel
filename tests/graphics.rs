#![allow(clippy::unwrap_used)]

use std::{
    fs,
    sync::{Arc, Mutex},
    time::Duration,
};

use homepanel_agent::{
    areas::{
        Areas, Dependencies,
        graphics::{
            self,
            card::{Card, CardError, Finder, Process},
            controller::Controller,
            fan, history, programs,
        },
        metrics,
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
        graphics::{
            Control, CurvePoint, HistoryRange, Plan, Reading, Request, Response, State,
            StreamRequest, Work,
        },
    },
    read_frame,
};
use tempfile::TempDir;
use tokio::{net::UnixStream, time};

const SECOND: Duration = Duration::from_secs(1);

#[derive(Clone)]
struct Simulation {
    celsius: f64,
    /// The speed that is set. None while the card decides.
    fixed_percent: Option<u8>,
    lowest_percent: Option<u8>,
    is_blocked: bool,
    is_lost: bool,
    refuses_release: bool,
}

/// A card whose state outlives the agent, like that of a real one.
#[derive(Clone)]
struct FakeCard(Arc<Mutex<Simulation>>);

impl FakeCard {
    fn new(celsius: f64) -> Self {
        Self(Arc::new(Mutex::new(Simulation {
            celsius,
            fixed_percent: None,
            lowest_percent: Some(0),
            is_blocked: false,
            is_lost: false,
            refuses_release: false,
        })))
    }

    fn change(&self, change: impl FnOnce(&mut Simulation)) {
        change(&mut self.0.lock().unwrap());
    }

    fn now(&self) -> Simulation {
        self.0.lock().unwrap().clone()
    }

    fn finder(&self) -> Finder {
        let card = self.clone();

        Arc::new(move || {
            if card.now().is_lost {
                return Err(CardError::DriverUpdated);
            }
            Ok(Some(Box::new(card.clone())))
        })
    }
}

impl Card for FakeCard {
    fn name(&self) -> &str {
        "Example card"
    }

    fn read(&self) -> Result<Reading, CardError> {
        let now = self.now();
        if now.is_lost {
            return Err(CardError::Missing);
        }
        let mut fan_percent = u32::from(now.fixed_percent.unwrap_or(0));
        if now.is_blocked {
            fan_percent = 0;
        }

        Ok(Reading {
            celsius: now.celsius,
            memory_used_bytes: 1000,
            memory_total_bytes: 4000,
            load_percent: Some(20),
            encoder_percent: None,
            decoder_percent: None,
            fan_percent: Some(fan_percent),
        })
    }

    fn processes(&self) -> Vec<Process> {
        Vec::new()
    }

    fn lowest_percent(&self) -> Option<u8> {
        self.now().lowest_percent
    }

    fn has_fixed_speed(&self) -> Result<bool, CardError> {
        Ok(self.now().fixed_percent.is_some())
    }

    fn set_fan(&self, percent: u8) -> Result<(), CardError> {
        self.change(|card| card.fixed_percent = Some(percent));

        Ok(())
    }

    fn release_fan(&self) -> Result<(), CardError> {
        let now = self.now();
        if now.is_lost || now.refuses_release {
            return Err(CardError::Refused);
        }
        self.change(|card| card.fixed_percent = None);

        Ok(())
    }
}

fn curve_plan() -> Plan {
    Plan {
        control: Control::Curve,
        curve: fan::default_curve(),
        stops_when_cool: true,
    }
}

fn card_plan() -> Plan {
    Plan {
        control: Control::Card,
        ..curve_plan()
    }
}

fn controller(card: &FakeCard, folder: &TempDir, plan: Plan) -> Controller {
    Controller::new(
        card.finder(),
        "/proc".into(),
        folder.path().to_owned(),
        plan,
    )
}

fn run(controller: &mut Controller, seconds: u32) {
    for _ in 0..seconds {
        controller.tick(SECOND);
    }
}

fn areas(card: &FakeCard, folder: &TempDir) -> Areas {
    let database = Database::open(&folder.path().join("test.db")).unwrap();
    let mut dependencies = Dependencies::new(Arc::new(database), folder.path());
    dependencies.find_graphics_card = card.finder();
    dependencies.sources.sys = folder.path().join("sys");

    Areas::new(dependencies)
}

fn alices_session() -> Session {
    Session {
        id: 1,
        username: "alice".to_owned(),
    }
}

fn ask(areas: &Areas, request: Request) -> Result<Response, AgentError> {
    let alice = Actor {
        username: Some("alice".to_owned()),
        client_address: "192.0.2.1".to_owned(),
    };

    match areas.handle(&alice, &alices_session(), AreaRequest::Graphics(request))? {
        AreaResponse::Graphics(response) => Ok(response),
        other => panic!("unexpected answer {other:?}"),
    }
}

#[test]
fn every_speed_that_the_card_accepts_is_allowed() {
    let limits = fan::limits(Some(0));
    assert!(fan::validate(&fan::default_curve(), &limits).is_ok());

    let slow = [(50, 0), (80, 100)].map(|(celsius, percent)| CurvePoint { celsius, percent });
    assert!(fan::validate(&slow, &limits).is_ok());
    let late = [(50, 30), (86, 100)].map(|(celsius, percent)| CurvePoint { celsius, percent });
    assert!(fan::validate(&late, &limits).is_err());
    assert!(fan::validate(&fan::default_curve(), &fan::limits(Some(35))).is_err());
}

#[test]
fn the_card_keeps_its_fan_until_the_curve_is_turned_on() {
    let folder = TempDir::new().unwrap();
    let card = FakeCard::new(70.0);
    let mut controller = controller(&card, &folder, card_plan());

    run(&mut controller, 5);
    assert_eq!(card.now().fixed_percent, None);
    assert!(!controller.state().is_controlling);

    controller.change_plan(curve_plan());
    run(&mut controller, 1);
    assert!(card.now().fixed_percent.unwrap() > 45);
    assert!(controller.state().is_controlling);

    controller.change_plan(card_plan());
    run(&mut controller, 1);
    assert_eq!(card.now().fixed_percent, None);
}

#[test]
fn a_cool_card_has_a_fan_that_stands_still_without_starting_again_and_again() {
    let folder = TempDir::new().unwrap();
    let card = FakeCard::new(45.0);
    let mut controller = controller(&card, &folder, curve_plan());
    run(&mut controller, 20);
    assert_eq!(card.now().fixed_percent, Some(0));
    assert_eq!(controller.state().fault, None);

    card.change(|card| card.celsius = 53.0);
    run(&mut controller, 200);
    assert_eq!(card.now().fixed_percent, Some(0));

    card.change(|card| card.celsius = 57.0);
    run(&mut controller, 200);
    assert!(card.now().fixed_percent.unwrap() >= 30);

    card.change(|card| card.celsius = 52.0);
    run(&mut controller, 200);
    assert_eq!(card.now().fixed_percent, Some(30));

    card.change(|card| card.celsius = 47.0);
    run(&mut controller, 200);
    assert_eq!(card.now().fixed_percent, Some(0));
}

#[test]
fn the_fan_never_stops_when_the_plan_says_so() {
    let folder = TempDir::new().unwrap();
    let card = FakeCard::new(30.0);
    let plan = Plan {
        stops_when_cool: false,
        ..curve_plan()
    };

    run(&mut controller(&card, &folder, plan), 1);

    assert_eq!(card.now().fixed_percent, Some(30));
}

#[test]
fn a_speed_too_low_to_turn_the_fan_stops_it_without_a_fault() {
    let folder = TempDir::new().unwrap();
    let card = FakeCard::new(41.0);
    let plan = Plan {
        curve: [(30, 0), (80, 100)]
            .map(|(celsius, percent)| CurvePoint { celsius, percent })
            .to_vec(),
        stops_when_cool: false,
        ..curve_plan()
    };
    let mut controller = controller(&card, &folder, plan);
    // 18 degrees above the first point is 36%, and 2% for each degree.
    for (celsius, expected) in [(35.0, 0), (39.0, 0), (48.0, 36), (30.0, 0)] {
        card.change(|card| card.celsius = celsius);
        run(&mut controller, 300);
        assert_eq!(card.now().fixed_percent, Some(expected), "at {celsius}");
    }

    assert_eq!(controller.state().fault, None);
}

#[test]
fn a_very_hot_card_gets_full_speed_at_once() {
    let folder = TempDir::new().unwrap();
    let card = FakeCard::new(45.0);
    let mut controller = controller(&card, &folder, curve_plan());
    run(&mut controller, 5);

    card.change(|card| card.celsius = 88.0);
    run(&mut controller, 1);

    assert_eq!(card.now().fixed_percent, Some(100));
}

#[test]
fn a_speed_that_something_else_released_is_set_again() {
    let folder = TempDir::new().unwrap();
    let card = FakeCard::new(70.0);
    let mut controller = controller(&card, &folder, curve_plan());
    run(&mut controller, 1);

    card.change(|card| card.fixed_percent = None);
    run(&mut controller, 1);

    assert!(card.now().fixed_percent.is_some());
}

#[test]
fn a_crashed_run_is_cleaned_up_by_the_release_command_or_the_next_start() {
    let folder = TempDir::new().unwrap();
    let card = FakeCard::new(70.0);
    let find = card.finder();
    // Dropping gives nothing back, like SIGKILL.
    run(&mut controller(&card, &folder, curve_plan()), 1);
    assert!(card.now().fixed_percent.is_some());

    assert!(graphics::release(&*find, folder.path()).unwrap());
    assert_eq!(card.now().fixed_percent, None);
    assert!(!graphics::release(&*find, folder.path()).unwrap());

    run(&mut controller(&card, &folder, curve_plan()), 1);
    assert!(card.now().fixed_percent.is_some());
    run(&mut controller(&card, &folder, card_plan()), 1);
    assert_eq!(card.now().fixed_percent, None);
}

#[test]
fn a_fan_that_does_not_turn_goes_back_to_the_card_and_is_tried_again_later() {
    let folder = TempDir::new().unwrap();
    let card = FakeCard::new(70.0);
    card.change(|card| card.is_blocked = true);
    let mut controller = controller(&card, &folder, curve_plan());

    run(&mut controller, 11);
    assert_eq!(card.now().fixed_percent, None);
    assert_eq!(
        controller.state().fault.as_deref(),
        Some("The fan does not turn.")
    );

    card.change(|card| card.is_blocked = false);
    controller.tick(Duration::from_secs(300));
    assert!(card.now().fixed_percent.is_some());
    assert_eq!(controller.state().fault, None);
}

#[test]
fn a_card_that_was_lost_is_found_again_and_the_page_says_what_is_wrong() {
    let folder = TempDir::new().unwrap();
    let card = FakeCard::new(70.0);
    let mut controller = controller(&card, &folder, curve_plan());
    run(&mut controller, 1);

    card.change(|card| card.is_lost = true);
    run(&mut controller, 70);
    let state = controller.state();
    assert!(controller.has_card());
    assert_eq!(state.reading, None);
    assert!(state.problem.unwrap().contains("Restart the server"));
    assert!(state.fault.unwrap().contains("last speed"));

    card.change(|card| card.is_lost = false);
    controller.change_plan(card_plan());
    run(&mut controller, 60);
    assert_eq!(card.now().fixed_percent, None);
    assert_eq!(controller.state().fault, None);
    assert!(!graphics::release(&*card.finder(), folder.path()).unwrap());
}

#[test]
fn a_card_that_keeps_the_fixed_speed_is_reported_and_asked_again() {
    let folder = TempDir::new().unwrap();
    let card = FakeCard::new(70.0);
    let mut controller = controller(&card, &folder, curve_plan());
    run(&mut controller, 1);

    card.change(|card| card.refuses_release = true);
    controller.change_plan(card_plan());
    run(&mut controller, 2);
    assert!(controller.state().fault.unwrap().contains("last speed"));

    card.change(|card| card.refuses_release = false);
    run(&mut controller, 1);
    assert_eq!(card.now().fixed_percent, None);
    assert_eq!(controller.state().fault, None);
}

#[test]
fn a_card_without_fan_control_is_only_read() {
    let folder = TempDir::new().unwrap();
    let card = FakeCard::new(70.0);
    card.change(|card| card.lowest_percent = None);
    let mut controller = controller(&card, &folder, curve_plan());

    run(&mut controller, 1);

    let state = controller.state();
    assert!(!state.card.unwrap().has_fan_control);
    assert_eq!(state.reading.unwrap().celsius, 70.0);
    assert_eq!(card.now().fixed_percent, None);
}

#[test]
fn processes_with_one_name_are_one_program_and_nothing_is_counted_twice() {
    let folder = TempDir::new().unwrap();
    for (id, name) in [(10, "browser"), (11, "browser"), (12, "render")] {
        fs::create_dir(folder.path().join(id.to_string())).unwrap();
        fs::write(
            folder.path().join(format!("{id}/comm")),
            format!("{name}\n"),
        )
        .unwrap();
    }
    let process = |id, work, bytes| Process {
        id,
        work,
        memory_bytes: bytes,
    };

    let programs = programs::group(
        &[
            process(10, Work::Graphics, Some(100)),
            process(11, Work::Graphics, Some(50)),
            process(12, Work::Graphics, Some(300)),
            process(12, Work::Compute, Some(300)),
            process(99, Work::Compute, Some(900)),
        ],
        folder.path(),
    );

    assert_eq!(programs.len(), 2);
    assert_eq!(programs[0].name, "render");
    assert_eq!(programs[0].memory_bytes, Some(300));
    assert_eq!(programs[0].work, [Work::Graphics, Work::Compute]);
    assert_eq!(programs[1].memory_bytes, Some(150));
}

#[test]
fn a_saved_plan_is_recorded_and_a_bad_curve_is_refused() {
    let folder = TempDir::new().unwrap();
    let areas = areas(&FakeCard::new(50.0), &folder);

    let response = ask(&areas, Request::ChangePlan(curve_plan())).unwrap();

    assert!(matches!(response, Response::Plan(plan) if plan == curve_plan()));
    let database = Database::open(&folder.path().join("test.db")).unwrap();
    let recorded = audit::list(&database.lock(), None, unix_time()).unwrap();
    assert_eq!(
        recorded.entries[0].target,
        "control the graphics card's fan with a curve"
    );

    let bad = Plan {
        curve: vec![CurvePoint {
            celsius: 50,
            percent: 100,
        }],
        ..curve_plan()
    };
    assert!(ask(&areas, Request::ChangePlan(bad)).is_err());
}

#[test]
fn history_holds_averages_and_the_highest_temperature() {
    let folder = TempDir::new().unwrap();
    let database = Database::open(&folder.path().join("test.db")).unwrap();
    database
        .migrate_area("metrics", metrics::history::MIGRATIONS)
        .unwrap();
    database
        .migrate_area("graphics", history::MIGRATIONS)
        .unwrap();
    let connection = database.lock();
    let now = 1_700_000_040;
    let mut minute = history::Minute::start(now - 60);
    assert!(minute.is_empty());
    for (celsius, fan_percent) in [(50.0, Some(0)), (70.0, Some(40))] {
        minute.add(&Reading {
            celsius,
            memory_used_bytes: 1000,
            memory_total_bytes: 4000,
            load_percent: None,
            encoder_percent: None,
            decoder_percent: None,
            fan_percent,
        });
    }
    history::save(&connection, &minute).unwrap();

    let loaded = history::load(&connection, HistoryRange::Hour, now).unwrap();

    assert_eq!(loaded.points.len(), 1);
    let point = &loaded.points[0];
    assert_eq!(point.average_celsius, Some(60.0));
    assert_eq!(point.highest_celsius, Some(70.0));
    assert_eq!(point.fan_percent, Some(20.0));
    assert_eq!(point.load_percent, None);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_running_area_streams_its_state_and_gives_the_fan_back_when_it_stops() {
    let folder = TempDir::new().unwrap();
    let card = FakeCard::new(70.0);
    let areas = Arc::new(areas(&card, &folder));
    ask(&areas, Request::ChangePlan(curve_plan())).unwrap();
    assert!(!areas.has_graphics_card());
    areas.start();
    let (mut browser, agent) = UnixStream::pair().unwrap();
    let streaming = Arc::clone(&areas);
    let viewer = tokio::spawn(async move {
        let request = AreaStreamRequest::Graphics(StreamRequest::Live);
        streaming
            .stream(&alices_session(), request, StreamChannel::new(agent))
            .await
    });

    let next = time::timeout(Duration::from_secs(5), read_frame(&mut browser)).await;
    let StreamMessage::Text(text) = next.unwrap().unwrap() else {
        panic!("expected text");
    };
    let state: State = serde_json::from_str(&text).unwrap();
    assert_eq!(state.card.unwrap().name, "Example card");
    assert!(state.is_controlling);
    assert!(areas.has_graphics_card());
    assert!(card.now().fixed_percent.is_some());

    drop(browser);
    let ended = time::timeout(Duration::from_secs(3), viewer).await;
    assert!(ended.unwrap().unwrap().is_ok());
    areas.stop();
    assert_eq!(card.now().fixed_percent, None);
}
