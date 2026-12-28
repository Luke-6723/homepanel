//! The Aura controller on ASUS mainboards. It has registers of 16 bits behind a small
//! window of 8 bits. The same kind of bus reaches the memory modules' settings, so nothing
//! is written before the controller is recognised.

use std::{io, sync::Arc};

use homepanel_protocol::areas::lights::Effect;

pub const ADDRESSES: [u8; 3] = [0x40, 0x4e, 0x4f];

const SIGNATURE_START: u8 = 0xa0;
const SIGNATURE_LENGTH: u8 = 16;
const SELECT_REGISTER: u8 = 0x00;
const WRITE_VALUE: u8 = 0x01;
const READ_VALUE: u8 = 0x81;

const NAME: u16 = 0x1000;
const NAME_LENGTH: u16 = 16;
/// Other controllers keep their colors in other registers.
const SUPPORTED_NAME: &[u8] = b"AUMA0-E8K4-0101";

const LIGHT_COUNT: u16 = 0x1c02;
const MAX_LIGHTS: u8 = 5;
const EFFECT_COLORS: u16 = 0x8010;
const DIRECT: u16 = 0x8020;
const MODE: u16 = 0x8021;
const SPEED: u16 = 0x8022;
const DIRECTION: u16 = 0x8023;
const APPLY: u16 = 0x80a0;

const MODE_OFF: u8 = 0;
const NORMAL_SPEED: u8 = 2;
const FORWARD: u8 = 0;
/// Until the power goes off. Another value would store it in the controller for good.
const APPLY_FOR_NOW: u8 = 1;

#[derive(Debug, thiserror::Error)]
pub enum LightError {
    #[error("the light controller did not answer: {0}")]
    Bus(#[from] io::Error),
    #[error("the light controller did not accept the change")]
    Refused,
}

/// One address on a bus. Tests use a simulated controller.
pub trait Device: Send {
    fn read_byte(&mut self, command: u8) -> io::Result<u8>;
    fn write_byte(&mut self, command: u8, value: u8) -> io::Result<()>;
    fn write_word(&mut self, command: u8, value: u16) -> io::Result<()>;
}

/// The places where a controller can be.
pub type Finder = Arc<dyn Fn() -> Vec<Box<dyn Device>> + Send + Sync>;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Color {
    pub red: u8,
    pub green: u8,
    pub blue: u8,
}

pub struct Controller {
    device: Box<dyn Device>,
    light_count: u8,
}

impl Controller {
    /// `None` for anything that is not a supported controller.
    pub fn recognise(mut device: Box<dyn Device>) -> Option<Self> {
        let has_signature = (0..SIGNATURE_LENGTH).all(|offset| {
            device
                .read_byte(SIGNATURE_START + offset)
                .is_ok_and(|value| value == offset)
        });
        if !has_signature {
            return None;
        }

        let mut controller = Self {
            device,
            light_count: 0,
        };
        let name = controller.name().ok()?;
        if name != SUPPORTED_NAME {
            let name = String::from_utf8_lossy(&name);
            tracing::info!("the light controller {name:?} is not supported");
            return None;
        }
        let light_count = controller.read(LIGHT_COUNT).ok()?;
        if !(1..=MAX_LIGHTS).contains(&light_count) {
            return None;
        }
        controller.light_count = light_count;

        Some(controller)
    }

    pub fn turn_off(&mut self) -> Result<(), LightError> {
        self.set_mode(MODE_OFF)
    }

    pub fn show(&mut self, effect: Effect, color: Color) -> Result<(), LightError> {
        for light in 0..u16::from(self.light_count) {
            let first = EFFECT_COLORS + light * 3;
            self.write(first, color.red)?;
            self.write(first + 1, color.blue)?;
            self.write(first + 2, color.green)?;
        }

        self.set_mode(mode_of(effect))
    }

    fn set_mode(&mut self, mode: u8) -> Result<(), LightError> {
        self.write(DIRECT, 0)?;
        self.write(MODE, mode)?;
        self.write(SPEED, NORMAL_SPEED)?;
        self.write(DIRECTION, FORWARD)?;
        self.write(APPLY, APPLY_FOR_NOW)?;
        if self.read(MODE)? != mode {
            return Err(LightError::Refused);
        }

        Ok(())
    }

    fn name(&mut self) -> io::Result<Vec<u8>> {
        let mut name = (0..NAME_LENGTH)
            .map(|offset| self.read(NAME + offset))
            .collect::<io::Result<Vec<u8>>>()?;
        if let Some(end) = name.iter().position(|byte| *byte == 0) {
            name.truncate(end);
        }

        Ok(name)
    }

    fn select(&mut self, register: u16) -> io::Result<()> {
        // The controller wants the high byte first, the bus sends the low one first.
        self.device
            .write_word(SELECT_REGISTER, register.swap_bytes())
    }

    fn read(&mut self, register: u16) -> io::Result<u8> {
        self.select(register)?;

        self.device.read_byte(READ_VALUE)
    }

    fn write(&mut self, register: u16, value: u8) -> io::Result<()> {
        self.select(register)?;

        self.device.write_byte(WRITE_VALUE, value)
    }
}

fn mode_of(effect: Effect) -> u8 {
    match effect {
        Effect::Steady => 1,
        Effect::Breathing => 2,
        Effect::Flashing => 3,
        Effect::ColorCycle => 4,
    }
}
