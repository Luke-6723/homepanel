//! Mainboard fans in the kernel's `hwmon` folders, and the way back to the firmware.

use std::{
    collections::BTreeSet,
    fs, io,
    io::Write,
    path::{Path, PathBuf},
};

use homepanel_protocol::areas::cooling::CurvePoint;
use serde::{Deserialize, Serialize};

/// Names the fan that homepanel took and the firmware's mode. It is written before the
/// fan is taken, so that `release` can give the fan back after any kind of crash.
const TAKEN_FILE: &str = "fan-taken.json";

const FULL_SPEED: u32 = 0;
const MANUAL: u32 = 1;
/// Every mode from here on is one of the chip's automatic modes.
const FIRST_AUTOMATIC: u32 = 2;
const HIGHEST_DUTY: f64 = 255.0;
const RELEASE_ATTEMPTS: u32 = 3;

#[derive(Debug, thiserror::Error)]
pub enum FanError {
    #[error("{path}: {error}")]
    File { path: String, error: io::Error },
    #[error("The fan's driver is not loaded.")]
    Missing,
    #[error("The mainboard does not control this fan now, so there is nothing to go back to.")]
    NotAutomatic,
    #[error("The fan controller did not accept the change.")]
    Refused,
}

/// One speed output and the speed sensor with the same number.
#[derive(Clone, Debug, PartialEq)]
pub struct Channel {
    pub id: String,
    pub name: String,
    folder: PathBuf,
    number: u32,
}

#[derive(Deserialize, Serialize)]
struct Taken {
    fan_id: String,
    mode: u32,
}

/// Graphics cards have fans too. They are PCI devices, and only platform devices are
/// taken, which is where the drivers of mainboard chips are.
pub fn find(sys: &Path) -> Vec<Channel> {
    let Ok(platform) = fs::canonicalize(sys.join("devices/platform")) else {
        return Vec::new();
    };
    let Ok(entries) = fs::read_dir(sys.join("class/hwmon")) else {
        return Vec::new();
    };

    let mut channels: Vec<_> = entries
        .filter_map(|entry| fs::canonicalize(entry.ok()?.path()).ok())
        .filter_map(|folder| {
            let device = folder.strip_prefix(&platform).ok()?.iter().next()?;
            Some((device.to_str()?.to_owned(), folder.clone()))
        })
        .flat_map(|(device, folder)| channels_in(&device, &folder))
        .collect();
    channels.sort_by(|first, second| first.id.cmp(&second.id));

    channels
}

fn channels_in(device: &str, folder: &Path) -> Vec<Channel> {
    let chip = fs::read_to_string(folder.join("name")).unwrap_or_default();
    let files: BTreeSet<_> = fs::read_dir(folder)
        .into_iter()
        .flatten()
        .filter_map(|file| file.ok()?.file_name().into_string().ok())
        .collect();

    files
        .iter()
        .filter_map(|file| file.strip_prefix("pwm")?.parse().ok())
        .filter(|number: &u32| {
            files.contains(&format!("pwm{number}_enable"))
                && files.contains(&format!("fan{number}_input"))
        })
        .map(|number| Channel {
            id: format!("{device}/pwm{number}"),
            name: format!("Fan {number} ({})", chip.trim()),
            folder: folder.to_owned(),
            number,
        })
        .collect()
}

impl Channel {
    fn path(&self, suffix: &str) -> PathBuf {
        self.folder.join(format!("pwm{}{suffix}", self.number))
    }

    fn read(&self, suffix: &str) -> Result<u32, FanError> {
        read_number(&self.path(suffix))
    }

    fn write(&self, suffix: &str, value: u32) -> Result<(), FanError> {
        let path = self.path(suffix);

        fs::write(&path, value.to_string()).map_err(|error| file_error(&path, error))
    }

    pub fn rpm(&self) -> Option<u32> {
        read_number(&self.folder.join(format!("fan{}_input", self.number))).ok()
    }

    /// The chips that the `it87` driver supports hold a start speed, a slope in eighths
    /// and a temperature for full speed. Others do not say what they do.
    pub fn firmware_curve(&self) -> Option<Vec<CurvePoint>> {
        let start_duty = f64::from(self.read("_auto_start").ok()?);
        let slope = f64::from(self.read("_auto_slope").ok()?) / 8.0;
        let start = f64::from(self.read("_auto_point2_temp").ok()?) / 1000.0;
        let full = f64::from(self.read("_auto_point3_temp").ok()?) / 1000.0;
        if full <= start || full > 120.0 {
            return None;
        }
        let duty_before_full = start_duty + slope * (full - start);

        Some(vec![
            to_point(start, start_duty),
            to_point(full, duty_before_full),
            to_point(full, HIGHEST_DUTY),
        ])
    }

    /// Takes the fan from the firmware. On failure the firmware has it again.
    pub fn take(&self, percent: f64, state_directory: &Path) -> Result<(), FanError> {
        let mode = self.read("_enable")?;
        if mode < FIRST_AUTOMATIC {
            return Err(FanError::NotAutomatic);
        }
        save_taken(
            state_directory,
            &Taken {
                fan_id: self.id.clone(),
                mode,
            },
        )?;

        self.set(percent)
    }

    /// Sets the speed, and the manual mode if something else changed it.
    pub fn set(&self, percent: f64) -> Result<(), FanError> {
        if self.read("_enable")? != MANUAL {
            self.write("_enable", MANUAL)?;
        }
        let duty = to_duty(percent);
        self.write("", duty)?;
        // Some chips keep fewer steps than 256.
        if self.read("")?.abs_diff(duty) > 4 {
            return Err(FanError::Refused);
        }

        Ok(())
    }

    fn give_back(&self, mode: u32) -> Result<(), FanError> {
        for _ in 0..RELEASE_ATTEMPTS {
            if self.write("_enable", mode).is_ok() && self.read("_enable").ok() == Some(mode) {
                return Ok(());
            }
        }

        // Loud is better than hot.
        self.write("_enable", FULL_SPEED)?;
        Err(FanError::Refused)
    }
}

/// Gives the fan back to the firmware if homepanel has it. Safe to call at any time.
pub fn release(sys: &Path, state_directory: &Path) -> Result<bool, FanError> {
    let path = state_directory.join(TAKEN_FILE);
    let text = match fs::read(&path) {
        Ok(text) => text,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(error) => return Err(file_error(&path, error)),
    };
    let taken: Taken =
        serde_json::from_slice(&text).map_err(|error| file_error(&path, error.into()))?;
    let channel = find(sys)
        .into_iter()
        .find(|channel| channel.id == taken.fan_id)
        .ok_or(FanError::Missing)?;

    channel.give_back(taken.mode)?;
    fs::remove_file(&path).map_err(|error| file_error(&path, error))?;

    Ok(true)
}

fn save_taken(state_directory: &Path, taken: &Taken) -> Result<(), FanError> {
    let path = state_directory.join(TAKEN_FILE);
    let save = || -> io::Result<()> {
        let mut file = tempfile::NamedTempFile::new_in(state_directory)?;
        file.write_all(&serde_json::to_vec(taken)?)?;
        file.as_file().sync_all()?;
        file.persist(&path)?;
        Ok(())
    };

    save().map_err(|error| file_error(&path, error))
}

fn to_duty(percent: f64) -> u32 {
    (percent.clamp(0.0, 100.0) / 100.0 * HIGHEST_DUTY).round() as u32
}

fn to_point(celsius: f64, duty: f64) -> CurvePoint {
    CurvePoint {
        celsius: celsius.round() as u8,
        percent: (duty / HIGHEST_DUTY * 100.0).min(100.0).round() as u8,
    }
}

fn read_number(path: &Path) -> Result<u32, FanError> {
    let text = fs::read_to_string(path).map_err(|error| file_error(path, error))?;

    text.trim()
        .parse()
        .map_err(|error| file_error(path, io::Error::new(io::ErrorKind::InvalidData, error)))
}

fn file_error(path: &Path, error: io::Error) -> FanError {
    FanError::File {
        path: path.display().to_string(),
        error,
    }
}
