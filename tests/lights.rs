#![allow(clippy::unwrap_used)]

use std::{
    collections::HashMap,
    io,
    sync::{Arc, Mutex},
};

use homepanel_agent::{
    areas::{
        Areas, Dependencies,
        lights::controller::{Controller, Device, Finder},
    },
    audit::{self, Actor},
    database::Database,
    service::unix_time,
    sessions::Session,
};
use homepanel_protocol::{
    AgentError,
    areas::{
        AreaRequest, AreaResponse,
        lights::{Choice, Effect, Request, Response, State},
    },
};
use tempfile::TempDir;

const NAME: &str = "AUMA0-E8K4-0101";
const COLORS: u16 = 0x8010;
const MODE: u16 = 0x8021;
const APPLY: u16 = 0x80a0;

struct Chip {
    registers: HashMap<u16, u8>,
    selected: u16,
    has_signature: bool,
    is_broken: bool,
    ignores_writes: bool,
    write_count: u32,
}

/// A controller that keeps its registers when the agent restarts, like a real one.
#[derive(Clone)]
struct FakeChip(Arc<Mutex<Chip>>);

impl FakeChip {
    fn new(name: &str, light_count: u8) -> Self {
        let mut registers = HashMap::from([(0x1c02, light_count), (MODE, 4)]);
        for (register, byte) in (0x1000..).zip(name.bytes()) {
            registers.insert(register, byte);
        }

        Self(Arc::new(Mutex::new(Chip {
            registers,
            selected: 0,
            has_signature: true,
            is_broken: false,
            ignores_writes: false,
            write_count: 0,
        })))
    }

    fn change(&self, change: impl FnOnce(&mut Chip)) {
        change(&mut self.0.lock().unwrap());
    }

    fn register(&self, register: u16) -> u8 {
        let chip = self.0.lock().unwrap();

        chip.registers.get(&register).copied().unwrap_or(0)
    }

    fn color(&self, light: u16) -> [u8; 3] {
        [0, 1, 2].map(|part| self.register(COLORS + light * 3 + part))
    }

    fn write_count(&self) -> u32 {
        self.0.lock().unwrap().write_count
    }

    fn finder(&self) -> Finder {
        let chip = self.clone();

        Arc::new(move || vec![Box::new(Nothing), Box::new(chip.clone())])
    }
}

impl Device for FakeChip {
    fn read_byte(&mut self, command: u8) -> io::Result<u8> {
        let chip = self.0.lock().unwrap();
        if chip.is_broken {
            return Err(io::ErrorKind::TimedOut.into());
        }

        match command {
            0xa0..=0xaf if chip.has_signature => Ok(command - 0xa0),
            0x81 => Ok(chip.registers.get(&chip.selected).copied().unwrap_or(0)),
            _ => Ok(0xff),
        }
    }

    fn write_byte(&mut self, command: u8, value: u8) -> io::Result<()> {
        assert_eq!(command, 0x01);
        let mut chip = self.0.lock().unwrap();
        chip.write_count += 1;
        let register = chip.selected;
        if !chip.ignores_writes {
            chip.registers.insert(register, value);
        }

        Ok(())
    }

    fn write_word(&mut self, command: u8, value: u16) -> io::Result<()> {
        assert_eq!(command, 0x00);
        let mut chip = self.0.lock().unwrap();
        assert!(chip.has_signature, "something unknown was written to");
        if chip.is_broken {
            return Err(io::ErrorKind::TimedOut.into());
        }
        chip.selected = value.swap_bytes();

        Ok(())
    }
}

/// An address where nothing answers.
struct Nothing;

impl Device for Nothing {
    fn read_byte(&mut self, _command: u8) -> io::Result<u8> {
        Err(io::ErrorKind::NotFound.into())
    }

    fn write_byte(&mut self, _command: u8, _value: u8) -> io::Result<()> {
        panic!("nothing is here");
    }

    fn write_word(&mut self, _command: u8, _value: u16) -> io::Result<()> {
        panic!("nothing is here");
    }
}

fn open(finder: Finder, folder: &TempDir) -> Areas {
    let database = Database::open(&folder.path().join("test.db")).unwrap();
    let mut dependencies = Dependencies::new(Arc::new(database), folder.path());
    dependencies.find_lights = finder;
    let areas = Areas::new(dependencies);
    areas.lights().prepare();

    areas
}

fn ask(areas: &Areas, request: Request) -> Result<Response, AgentError> {
    let alice = Actor {
        username: Some("alice".to_owned()),
        client_address: "192.0.2.1".to_owned(),
    };
    let session = Session {
        id: 1,
        username: "alice".to_owned(),
    };

    match areas.handle(&alice, &session, AreaRequest::Lights(request))? {
        AreaResponse::Lights(response) => Ok(response),
        other => panic!("unexpected answer {other:?}"),
    }
}

fn state(areas: &Areas) -> State {
    match ask(areas, Request::State).unwrap() {
        Response::State(state) => state,
        other => panic!("unexpected answer {other:?}"),
    }
}

fn choice() -> Choice {
    Choice {
        is_on: true,
        effect: Effect::Steady,
        color: "#ff5a00".to_owned(),
        brightness_percent: 100,
    }
}

#[test]
fn the_lights_are_left_alone_until_the_user_chooses() {
    let folder = TempDir::new().unwrap();
    let chip = FakeChip::new(NAME, 1);
    let areas = open(chip.finder(), &folder);

    assert!(areas.has_lights());
    assert_eq!(state(&areas).choice, None);
    assert_eq!(chip.write_count(), 0);
}

#[test]
fn a_choice_reaches_every_light_and_is_recorded() {
    let folder = TempDir::new().unwrap();
    let chip = FakeChip::new(NAME, 2);
    let areas = open(chip.finder(), &folder);

    ask(&areas, Request::Change(choice())).unwrap();
    assert_eq!(chip.register(MODE), 1);
    // The controller has blue before green.
    assert_eq!(chip.color(0), [0xff, 0x00, 0x5a]);
    assert_eq!(chip.color(1), [0xff, 0x00, 0x5a]);
    assert_eq!(chip.color(2), [0, 0, 0]);
    // 0xaa would store it for good.
    assert_eq!(chip.register(APPLY), 1);

    let half = Choice {
        effect: Effect::Breathing,
        brightness_percent: 50,
        ..choice()
    };
    ask(&areas, Request::Change(half.clone())).unwrap();
    assert_eq!(chip.register(MODE), 2);
    assert_eq!(chip.color(0), [0x7f, 0x00, 0x2d]);
    assert_eq!(state(&areas).choice, Some(half));

    let off = Choice {
        is_on: false,
        ..choice()
    };
    ask(&areas, Request::Change(off)).unwrap();
    assert_eq!(chip.register(MODE), 0);

    let database = Database::open(&folder.path().join("test.db")).unwrap();
    let recorded = audit::list(&database.lock(), None, unix_time()).unwrap();
    assert_eq!(recorded.entries[0].target, "turn the lights off");
    assert_eq!(recorded.entries[1].target, "change the lights");
}

#[test]
fn the_choice_is_set_again_at_the_next_start() {
    let folder = TempDir::new().unwrap();
    let off = Choice {
        is_on: false,
        ..choice()
    };
    let before = open(FakeChip::new(NAME, 1).finder(), &folder);
    ask(&before, Request::Change(off.clone())).unwrap();
    drop(before);

    let chip = FakeChip::new(NAME, 1);
    assert_eq!(chip.register(MODE), 4);
    let after = open(chip.finder(), &folder);

    assert_eq!(chip.register(MODE), 0);
    assert_eq!(state(&after).choice, Some(off));
    assert_eq!(state(&after).fault, None);
}

#[test]
fn a_wrong_color_or_brightness_changes_nothing() {
    let folder = TempDir::new().unwrap();
    let chip = FakeChip::new(NAME, 1);
    let areas = open(chip.finder(), &folder);

    for color in ["ff5a00", "#ff5a0", "#ff5a0g", "#+1+1+1", "#ééé", "red"] {
        let bad = Choice {
            color: color.to_owned(),
            ..choice()
        };
        let refused = ask(&areas, Request::Change(bad));
        assert!(
            matches!(refused, Err(AgentError::InvalidInput(_))),
            "{color}"
        );
    }
    for brightness_percent in [0, 9, 101] {
        let bad = Choice {
            brightness_percent,
            ..choice()
        };
        assert!(ask(&areas, Request::Change(bad)).is_err());
    }
    assert_eq!(chip.write_count(), 0);
}

#[test]
fn only_the_known_controller_is_written_to() {
    let stranger = FakeChip::new(NAME, 1);
    stranger.change(|chip| chip.has_signature = false);
    assert!(Controller::recognise(Box::new(stranger)).is_none());

    let other_model = FakeChip::new("AUMA0-E6K5-0106", 1);
    assert!(Controller::recognise(Box::new(other_model)).is_none());
    let no_lights = FakeChip::new(NAME, 0);
    assert!(Controller::recognise(Box::new(no_lights)).is_none());

    let folder = TempDir::new().unwrap();
    let areas = open(Arc::new(Vec::new), &folder);
    assert!(!areas.has_lights());
    assert!(!state(&areas).has_controller);
    let refused = ask(&areas, Request::Change(choice()));
    assert!(matches!(refused, Err(AgentError::NotFound(_))));
}

#[test]
fn a_change_that_does_not_arrive_is_an_error_and_is_not_saved() {
    let folder = TempDir::new().unwrap();
    let chip = FakeChip::new(NAME, 1);
    let areas = open(chip.finder(), &folder);

    chip.change(|chip| chip.ignores_writes = true);
    let refused = ask(&areas, Request::Change(choice()));
    assert!(matches!(refused, Err(AgentError::ToolFailed { .. })));

    chip.change(|chip| {
        chip.ignores_writes = false;
        chip.is_broken = true;
    });
    let refused = ask(&areas, Request::Change(choice()));
    assert!(matches!(refused, Err(AgentError::ToolFailed { .. })));
    assert_eq!(state(&areas).choice, None);
}

#[test]
fn a_choice_that_cannot_be_set_at_the_start_shows_why() {
    let folder = TempDir::new().unwrap();
    let chip = FakeChip::new(NAME, 1);
    ask(&open(chip.finder(), &folder), Request::Change(choice())).unwrap();

    chip.change(|chip| {
        chip.registers.insert(MODE, 4);
        chip.ignores_writes = true;
    });
    let areas = open(chip.finder(), &folder);
    assert!(state(&areas).fault.is_some());

    chip.change(|chip| chip.ignores_writes = false);
    ask(&areas, Request::Change(choice())).unwrap();
    assert_eq!(state(&areas).fault, None);
}
