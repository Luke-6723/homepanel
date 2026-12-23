//! Reads the kernel's own files. Nothing here may ask a disk for anything, because
//! that could wake it.

use std::{
    collections::BTreeMap,
    fs, io,
    path::{Path, PathBuf},
    time::Instant,
};

use homepanel_protocol::areas::metrics::{Part, Temperature};

const BYTES_PER_SECTOR: u64 = 512;
const BYTES_PER_KIB: u64 = 1024;
const MILLIDEGREES: f64 = 1000.0;

/// The sensors to show, by driver. Mainboard chips are left out, because their inputs
/// often have nothing connected and give nonsense. Disks (`drivetemp` and `nvme`) must
/// stay out: reading those sends the disk a command.
const SENSOR_DRIVERS: &[(&str, Part)] = &[
    ("k10temp", Part::Processor),
    ("zenpower", Part::Processor),
    ("coretemp", Part::Processor),
    ("cpu_thermal", Part::Processor),
    ("amdgpu", Part::Graphics),
    ("radeon", Part::Graphics),
    ("nouveau", Part::Graphics),
    ("i915", Part::Graphics),
    ("xe", Part::Graphics),
    ("jc42", Part::Memory),
    ("spd5118", Part::Memory),
    ("acpitz", Part::Mainboard),
];

/// Where to read from. Tests use their own folders.
#[derive(Clone)]
pub struct Sources {
    pub proc: PathBuf,
    pub sys: PathBuf,
}

impl Default for Sources {
    fn default() -> Self {
        Self {
            proc: PathBuf::from("/proc"),
            sys: PathBuf::from("/sys"),
        }
    }
}

/// Bytes in and out since the start, by device.
type Traffic = BTreeMap<String, (u64, u64)>;

/// Numbers that only grow. Two of them give the averages for the time between.
pub struct Counters {
    taken_at: Instant,
    processor: ProcessorTime,
    network: Traffic,
    disks: Traffic,
}

struct ProcessorTime {
    busy: u64,
    total: u64,
}

pub struct Activity {
    pub processor_percent: f64,
    pub network_received: f64,
    pub network_sent: f64,
    pub disk_read: f64,
    pub disk_written: f64,
}

pub struct Memory {
    pub used_bytes: u64,
    pub total_bytes: u64,
}

impl Memory {
    pub fn used_percent(&self) -> f64 {
        percent(self.used_bytes, self.total_bytes)
    }
}

impl Counters {
    pub fn read(sources: &Sources) -> io::Result<Self> {
        Ok(Self {
            taken_at: Instant::now(),
            processor: read_processor_time(sources)?,
            network: read_network(sources)?,
            disks: read_disks(sources)?,
        })
    }

    pub fn activity_since(&self, earlier: &Self) -> Activity {
        let seconds = self
            .taken_at
            .duration_since(earlier.taken_at)
            .as_secs_f64()
            .max(0.001);
        let (network_received, network_sent) = growth(&earlier.network, &self.network);
        let (disk_read, disk_written) = growth(&earlier.disks, &self.disks);
        let busy = self.processor.busy.saturating_sub(earlier.processor.busy);
        let total = self.processor.total.saturating_sub(earlier.processor.total);

        Activity {
            processor_percent: percent(busy, total),
            network_received: network_received as f64 / seconds,
            network_sent: network_sent as f64 / seconds,
            disk_read: disk_read as f64 / seconds,
            disk_written: disk_written as f64 / seconds,
        }
    }
}

fn percent(part: u64, whole: u64) -> f64 {
    if whole == 0 {
        return 0.0;
    }

    (part as f64 / whole as f64 * 100.0).min(100.0)
}

/// Devices that came or went in between are left out, and one that started again from
/// zero counts as quiet.
fn growth(earlier: &Traffic, later: &Traffic) -> (u64, u64) {
    let mut sum = (0, 0);
    for (device, now) in later {
        let Some(before) = earlier.get(device) else {
            continue;
        };
        sum.0 += now.0.saturating_sub(before.0);
        sum.1 += now.1.saturating_sub(before.1);
    }

    sum
}

fn read_processor_time(sources: &Sources) -> io::Result<ProcessorTime> {
    let text = fs::read_to_string(sources.proc.join("stat"))?;
    let line = text.lines().next().unwrap_or_default();
    // user, nice, system, idle, iowait, irq, softirq, steal. The two guest columns
    // after these are already part of user and nice.
    let times: Vec<_> = line
        .split_whitespace()
        .skip(1)
        .take(8)
        .map(to_number)
        .collect();
    let total: u64 = times.iter().sum();
    let idle: u64 = times.iter().skip(3).take(2).sum();

    Ok(ProcessorTime {
        busy: total - idle,
        total,
    })
}

/// Physical ports only, so that traffic of containers and VPNs is not counted twice.
fn read_network(sources: &Sources) -> io::Result<Traffic> {
    let text = fs::read_to_string(sources.proc.join("net/dev"))?;
    let ports = sources.sys.join("class/net");

    Ok(text
        .lines()
        .filter_map(|line| line.split_once(':'))
        .map(|(name, columns)| (name.trim(), columns))
        .filter(|(name, _)| is_physical(&ports, name))
        .map(|(name, columns)| {
            let columns: Vec<_> = columns.split_whitespace().collect();
            (
                name.to_owned(),
                (number_at(&columns, 0), number_at(&columns, 8)),
            )
        })
        .collect())
}

/// Whole physical disks only, so that partitions, pools and mappings are not counted
/// twice.
fn read_disks(sources: &Sources) -> io::Result<Traffic> {
    let text = fs::read_to_string(sources.proc.join("diskstats"))?;
    let disks = sources.sys.join("block");

    Ok(text
        .lines()
        .map(|line| line.split_whitespace().collect::<Vec<_>>())
        .filter_map(|columns| Some(((*columns.get(2)?).to_owned(), columns)))
        .filter(|(name, _)| is_physical(&disks, name))
        .map(|(name, columns)| {
            let read = number_at(&columns, 5) * BYTES_PER_SECTOR;
            let written = number_at(&columns, 9) * BYTES_PER_SECTOR;
            (name, (read, written))
        })
        .collect())
}

fn is_physical(class: &Path, name: &str) -> bool {
    class.join(name).join("device").exists()
}

pub fn read_memory(sources: &Sources) -> io::Result<Memory> {
    let text = fs::read_to_string(sources.proc.join("meminfo"))?;
    let bytes_of = |wanted: &str| {
        text.lines()
            .filter_map(|line| line.split_once(':'))
            .find(|(name, _)| *name == wanted)
            .and_then(|(_, value)| value.split_whitespace().next())
            .map_or(0, to_number)
            * BYTES_PER_KIB
    };
    let total_bytes = bytes_of("MemTotal");

    Ok(Memory {
        used_bytes: total_bytes.saturating_sub(bytes_of("MemAvailable")),
        total_bytes,
    })
}

pub fn read_uptime_seconds(sources: &Sources) -> io::Result<u64> {
    let text = fs::read_to_string(sources.proc.join("uptime"))?;

    Ok(text.split('.').next().map_or(0, to_number))
}

/// One reading for each part, the highest one its sensors give.
pub fn read_temperatures(sources: &Sources) -> Vec<Temperature> {
    let mut by_part: BTreeMap<Part, f64> = BTreeMap::new();
    for (part, folder) in sensors(sources) {
        let Some(celsius) = highest_input(&folder) else {
            continue;
        };
        let highest = by_part.entry(part).or_insert(celsius);
        *highest = highest.max(celsius);
    }

    by_part
        .into_iter()
        .map(|(part, celsius)| Temperature { part, celsius })
        .collect()
}

pub fn processor_celsius(temperatures: &[Temperature]) -> Option<f64> {
    temperatures
        .iter()
        .find(|temperature| temperature.part == Part::Processor)
        .map(|temperature| temperature.celsius)
}

/// Reads the processor's sensors only, for work that cannot wait for the others.
pub fn read_processor_celsius(sources: &Sources) -> Option<f64> {
    sensors(sources)
        .into_iter()
        .filter(|(part, _)| *part == Part::Processor)
        .filter_map(|(_, folder)| highest_input(&folder))
        .reduce(f64::max)
}

fn sensors(sources: &Sources) -> Vec<(Part, PathBuf)> {
    let Ok(folders) = fs::read_dir(sources.sys.join("class/hwmon")) else {
        return Vec::new();
    };

    folders
        .filter_map(|folder| {
            let folder = folder.ok()?.path();
            let driver = fs::read_to_string(folder.join("name")).ok()?;
            let (_, part) = SENSOR_DRIVERS
                .iter()
                .find(|(name, _)| *name == driver.trim())?;
            Some((*part, folder))
        })
        .collect()
}

/// `Tdie` wins where it exists: some AMD processors add an offset to the others.
fn highest_input(folder: &Path) -> Option<f64> {
    let mut highest: Option<f64> = None;
    for file in fs::read_dir(folder).ok()? {
        let file = file.ok()?.file_name();
        let Some(input) = file.to_str().and_then(|name| name.strip_suffix("_input")) else {
            continue;
        };
        if !input.starts_with("temp") {
            continue;
        }
        let Some(celsius) = read_celsius(&folder.join(&file)) else {
            continue;
        };
        let label = fs::read_to_string(folder.join(format!("{input}_label")));
        if label.is_ok_and(|label| label.trim() == "Tdie") {
            return Some(celsius);
        }
        highest = Some(highest.map_or(celsius, |current| current.max(celsius)));
    }

    highest
}

/// A sensor that is switched off fails or says zero.
fn read_celsius(path: &Path) -> Option<f64> {
    let millidegrees: f64 = fs::read_to_string(path).ok()?.trim().parse().ok()?;
    if millidegrees <= 0.0 {
        return None;
    }

    Some(millidegrees / MILLIDEGREES)
}

fn number_at(columns: &[&str], index: usize) -> u64 {
    columns.get(index).copied().map_or(0, to_number)
}

fn to_number(text: &str) -> u64 {
    text.parse().unwrap_or(0)
}
