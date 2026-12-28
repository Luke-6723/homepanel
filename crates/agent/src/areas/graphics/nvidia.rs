//! The few calls of NVIDIA's management library (NVML) that this area needs. The library
//! comes with the driver, so it is loaded at run time and may be missing.
#![allow(unsafe_code)]

use std::{
    ffi::{CStr, c_char, c_int, c_uint, c_ulonglong, c_void},
    mem, ptr,
};

use homepanel_protocol::areas::graphics::{Reading, Work};
use nix::libc;

use super::card::{Card, CardError, Found, Process};

const LIBRARY: &CStr = c"libnvidia-ml.so.1";

const SUCCESS: c_int = 0;
const NOT_FOUND: c_int = 6;
const DRIVER_NOT_LOADED: c_int = 9;
const VERSION_MISMATCH: c_int = 18;

const FIRST_CARD: c_uint = 0;
const CHIP_SENSOR: c_int = 0;
/// `NVML_FAN_POLICY_TEMPERATURE_CONTINOUS_SW`: the card decides.
const AUTOMATIC: c_uint = 0;
const NAME_BYTES: usize = 96;
const MAX_PROCESSES: usize = 128;
/// The driver does not know how much memory a process uses.
const UNKNOWN_MEMORY: c_ulonglong = c_ulonglong::MAX;

type Device = *mut c_void;
type GetNumber = unsafe extern "C" fn(Device, *mut c_uint) -> c_int;
type GetFanNumber = unsafe extern "C" fn(Device, c_uint, *mut c_uint) -> c_int;
type GetTwoNumbers = unsafe extern "C" fn(Device, *mut c_uint, *mut c_uint) -> c_int;
type ListProcesses = unsafe extern "C" fn(Device, *mut c_uint, *mut ProcessInfo) -> c_int;

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct MemoryInfo {
    total: c_ulonglong,
    free: c_ulonglong,
    used: c_ulonglong,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Utilization {
    graphics: c_uint,
    memory: c_uint,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct ProcessInfo {
    id: c_uint,
    used_memory: c_ulonglong,
    graphics_instance: c_uint,
    compute_instance: c_uint,
}

/// Never unloaded, because the driver's library does not promise to survive that.
#[derive(Clone, Copy)]
struct Library(*mut c_void);

impl Library {
    fn load() -> Option<Self> {
        // SAFETY: the name is a valid C string, and the library may be loaded many times.
        let handle = unsafe { libc::dlopen(LIBRARY.as_ptr(), libc::RTLD_NOW | libc::RTLD_LOCAL) };
        if handle.is_null() {
            return None;
        }

        Some(Self(handle))
    }

    /// # Safety
    /// `F` must be the function pointer type that `nvml.h` gives for `name`.
    unsafe fn find<F: Copy>(self, name: &CStr) -> Option<F> {
        const {
            assert!(size_of::<F>() == size_of::<*mut c_void>());
        }
        // SAFETY: the handle is open and the name is a valid C string.
        let address = unsafe { libc::dlsym(self.0, name.as_ptr()) };
        if address.is_null() {
            return None;
        }

        // SAFETY: the caller vouches for the type, and both sides have the same size.
        Some(unsafe { mem::transmute_copy(&address) })
    }

    fn check(self, code: c_int) -> Result<(), CardError> {
        match code {
            SUCCESS => Ok(()),
            VERSION_MISMATCH => Err(CardError::DriverUpdated),
            _ => Err(CardError::Driver(self.explain(code))),
        }
    }

    fn explain(self, code: c_int) -> String {
        type ErrorString = unsafe extern "C" fn(c_int) -> *const c_char;
        // SAFETY: the type is the one in `nvml.h`.
        let explain = unsafe { self.find::<ErrorString>(c"nvmlErrorString") };
        let Some(explain) = explain else {
            return format!("error {code}");
        };
        // SAFETY: the library answers with text that lives as long as it does.
        let text = unsafe { explain(code) };
        if text.is_null() {
            return format!("error {code}");
        }

        // SAFETY: it is not null, and it ends with a zero.
        unsafe { CStr::from_ptr(text) }
            .to_string_lossy()
            .into_owned()
    }

    fn start(self) -> Result<c_int, CardError> {
        type Start = unsafe extern "C" fn() -> c_int;
        // SAFETY: the type is the one in `nvml.h`.
        let start = unsafe { self.find::<Start>(c"nvmlInit_v2") }.ok_or_else(too_old)?;

        // SAFETY: it takes nothing, and counts how often it was called.
        Ok(unsafe { start() })
    }

    fn stop(self) {
        type Stop = unsafe extern "C" fn() -> c_int;
        // SAFETY: the type is the one in `nvml.h`.
        if let Some(stop) = unsafe { self.find::<Stop>(c"nvmlShutdown") } {
            // SAFETY: every call belongs to one successful `nvmlInit_v2`.
            unsafe { stop() };
        }
    }

    fn first_card(self) -> Result<Option<Device>, CardError> {
        type GetDevice = unsafe extern "C" fn(c_uint, *mut Device) -> c_int;
        // SAFETY: the type is the one in `nvml.h`.
        let get = unsafe { self.find::<GetDevice>(c"nvmlDeviceGetHandleByIndex_v2") }
            .ok_or_else(too_old)?;
        let mut device = ptr::null_mut();
        // SAFETY: the library is started, and `device` can be written.
        let code = unsafe { get(FIRST_CARD, &mut device) };
        // With no card at all, the first index is not a valid argument.
        const INVALID_ARGUMENT: c_int = 2;
        if code == NOT_FOUND || code == INVALID_ARGUMENT {
            return Ok(None);
        }
        self.check(code)?;

        Ok(Some(device))
    }
}

fn too_old() -> CardError {
    CardError::Driver("this version is too old".to_owned())
}

struct NvidiaCard {
    library: Library,
    device: Device,
    name: String,
    fans: c_uint,
    lowest_percent: Option<u8>,
}

impl Drop for NvidiaCard {
    fn drop(&mut self) {
        self.library.stop();
    }
}

/// The first NVIDIA card. None without a card or its driver.
pub fn find() -> Found {
    let Some(library) = Library::load() else {
        return Ok(None);
    };
    let code = library.start()?;
    if code == DRIVER_NOT_LOADED {
        return Ok(None);
    }
    library.check(code)?;

    let device = match library.first_card() {
        Ok(Some(device)) => device,
        other => {
            library.stop();
            return other.map(|_| None);
        }
    };
    let mut card = NvidiaCard {
        library,
        device,
        name: String::new(),
        fans: 0,
        lowest_percent: None,
    };
    card.name = card.read_name();
    card.fans = card.number(c"nvmlDeviceGetNumFans").unwrap_or(0);
    card.lowest_percent = card.read_lowest_percent();

    Ok(Some(Box::new(card)))
}

impl NvidiaCard {
    fn read_name(&self) -> String {
        type GetName = unsafe extern "C" fn(Device, *mut c_char, c_uint) -> c_int;
        let mut name = [0; NAME_BYTES];
        // SAFETY: the type is the one in `nvml.h`.
        let get = unsafe { self.library.find::<GetName>(c"nvmlDeviceGetName") };
        // SAFETY: the library writes at most the given number of bytes, with a zero at
        // the end.
        let is_read = get.is_some_and(|get| unsafe {
            get(self.device, name.as_mut_ptr(), NAME_BYTES as c_uint) == SUCCESS
        });
        let bytes = name.map(|byte| byte as u8);

        CStr::from_bytes_until_nul(&bytes)
            .ok()
            .filter(|name| is_read && !name.is_empty())
            .map_or_else(
                || "NVIDIA graphics card".to_owned(),
                |name| name.to_string_lossy().into_owned(),
            )
    }

    /// None when the card does not have it or the driver is too old for it.
    fn number(&self, function: &CStr) -> Option<c_uint> {
        let mut value = 0;
        // SAFETY: only used for functions of this type in `nvml.h`.
        let get = unsafe { self.library.find::<GetNumber>(function) }?;
        // SAFETY: the device is valid while the library is started.
        let code = unsafe { get(self.device, &mut value) };

        (code == SUCCESS).then_some(value)
    }

    fn fan_number(&self, function: &CStr, fan: c_uint) -> Option<c_uint> {
        let mut value = 0;
        // SAFETY: only used for functions of this type in `nvml.h`.
        let get = unsafe { self.library.find::<GetFanNumber>(function) }?;
        // SAFETY: as in `number`.
        let code = unsafe { get(self.device, fan, &mut value) };

        (code == SUCCESS).then_some(value)
    }

    fn two_numbers(&self, function: &CStr) -> Option<(c_uint, c_uint)> {
        let (mut first, mut second) = (0, 0);
        // SAFETY: only used for functions of this type in `nvml.h`.
        let get = unsafe { self.library.find::<GetTwoNumbers>(function) }?;
        // SAFETY: as in `number`.
        let code = unsafe { get(self.device, &mut first, &mut second) };

        (code == SUCCESS).then_some((first, second))
    }

    /// Only a fan whose way back can be checked may be controlled.
    fn read_lowest_percent(&self) -> Option<u8> {
        if self.fans == 0 || self.policy(0).is_none() {
            return None;
        }
        self.set_function()?;
        self.release_function()?;
        let (lowest, _) = self.two_numbers(c"nvmlDeviceGetMinMaxFanSpeed")?;

        u8::try_from(lowest).ok()
    }

    fn policy(&self, fan: c_uint) -> Option<c_uint> {
        self.fan_number(c"nvmlDeviceGetFanControlPolicy_v2", fan)
    }

    fn set_function(&self) -> Option<unsafe extern "C" fn(Device, c_uint, c_uint) -> c_int> {
        // SAFETY: the type is the one in `nvml.h`.
        unsafe { self.library.find(c"nvmlDeviceSetFanSpeed_v2") }
    }

    fn release_function(&self) -> Option<unsafe extern "C" fn(Device, c_uint) -> c_int> {
        // SAFETY: the type is the one in `nvml.h`.
        unsafe { self.library.find(c"nvmlDeviceSetDefaultFanSpeed_v2") }
    }

    fn read_celsius(&self) -> Result<c_uint, CardError> {
        type GetTemperature = unsafe extern "C" fn(Device, c_int, *mut c_uint) -> c_int;
        let mut celsius = 0;
        // SAFETY: the type is the one in `nvml.h`.
        let get = unsafe {
            self.library
                .find::<GetTemperature>(c"nvmlDeviceGetTemperature")
        }
        .ok_or_else(too_old)?;
        // SAFETY: as in `number`.
        self.library
            .check(unsafe { get(self.device, CHIP_SENSOR, &mut celsius) })?;

        Ok(celsius)
    }

    fn read_memory(&self) -> Result<MemoryInfo, CardError> {
        type GetMemory = unsafe extern "C" fn(Device, *mut MemoryInfo) -> c_int;
        let mut memory = MemoryInfo::default();
        // SAFETY: the type is the one in `nvml.h`.
        let get = unsafe { self.library.find::<GetMemory>(c"nvmlDeviceGetMemoryInfo") }
            .ok_or_else(too_old)?;
        // SAFETY: as in `number`.
        self.library
            .check(unsafe { get(self.device, &mut memory) })?;

        Ok(memory)
    }

    fn read_load(&self) -> Option<c_uint> {
        type GetLoad = unsafe extern "C" fn(Device, *mut Utilization) -> c_int;
        let mut load = Utilization::default();
        // SAFETY: the type is the one in `nvml.h`.
        let get = unsafe {
            self.library
                .find::<GetLoad>(c"nvmlDeviceGetUtilizationRates")
        }?;
        // SAFETY: as in `number`.
        let code = unsafe { get(self.device, &mut load) };

        (code == SUCCESS).then_some(load.graphics)
    }

    /// The fastest fan, because a stopped one beside it is no reason to worry.
    fn read_fan_percent(&self) -> Option<c_uint> {
        (0..self.fans)
            .filter_map(|fan| self.fan_number(c"nvmlDeviceGetFanSpeed_v2", fan))
            .max()
    }

    fn list(&self, function: &CStr, work: Work) -> Vec<Process> {
        let mut found = [ProcessInfo::default(); MAX_PROCESSES];
        let mut count = MAX_PROCESSES as c_uint;
        // SAFETY: only used for functions of this type in `nvml.h`.
        let Some(list) = (unsafe { self.library.find::<ListProcesses>(function) }) else {
            return Vec::new();
        };
        // SAFETY: `count` says how many the array holds, and the library fills no more.
        let code = unsafe { list(self.device, &mut count, found.as_mut_ptr()) };
        if code != SUCCESS {
            return Vec::new();
        }

        found
            .iter()
            .take(count as usize)
            .map(|process| Process {
                id: process.id,
                work,
                memory_bytes: (process.used_memory != UNKNOWN_MEMORY)
                    .then_some(process.used_memory),
            })
            .collect()
    }
}

impl Card for NvidiaCard {
    fn name(&self) -> &str {
        &self.name
    }

    fn read(&self) -> Result<Reading, CardError> {
        let celsius = f64::from(self.read_celsius()?);
        let memory = self.read_memory()?;

        Ok(Reading {
            celsius,
            memory_used_bytes: memory.used,
            memory_total_bytes: memory.total,
            load_percent: self.read_load(),
            encoder_percent: self
                .two_numbers(c"nvmlDeviceGetEncoderUtilization")
                .map(|(percent, _)| percent),
            decoder_percent: self
                .two_numbers(c"nvmlDeviceGetDecoderUtilization")
                .map(|(percent, _)| percent),
            fan_percent: self.read_fan_percent(),
        })
    }

    fn processes(&self) -> Vec<Process> {
        let mut found = self.list(c"nvmlDeviceGetGraphicsRunningProcesses_v3", Work::Graphics);
        found.extend(self.list(c"nvmlDeviceGetComputeRunningProcesses_v3", Work::Compute));

        found
    }

    fn lowest_percent(&self) -> Option<u8> {
        self.lowest_percent
    }

    fn has_fixed_speed(&self) -> Result<bool, CardError> {
        let policy = self.policy(0).ok_or(CardError::Refused)?;

        Ok(policy != AUTOMATIC)
    }

    fn set_fan(&self, percent: u8) -> Result<(), CardError> {
        let set = self.set_function().ok_or_else(too_old)?;
        for fan in 0..self.fans {
            // SAFETY: the device is valid while the library is started.
            self.library
                .check(unsafe { set(self.device, fan, c_uint::from(percent)) })?;
        }

        Ok(())
    }

    fn release_fan(&self) -> Result<(), CardError> {
        let release = self.release_function().ok_or_else(too_old)?;
        let mut result = Ok(());
        for fan in 0..self.fans {
            // SAFETY: the device is valid while the library is started.
            let released = self.library.check(unsafe { release(self.device, fan) });
            result = result.and(released);
        }
        result?;
        if (0..self.fans).any(|fan| self.policy(fan) != Some(AUTOMATIC)) {
            return Err(CardError::Refused);
        }

        Ok(())
    }
}
