//! The mainboard's own SMBus, through the kernel's `/dev/i2c-*`.
#![allow(unsafe_code)]

use std::{
    fs::{self, File, OpenOptions},
    io,
    os::fd::AsRawFd,
    path::Path,
};

use super::controller::{ADDRESSES, Device};

const BUSES: &str = "/sys/class/i2c-dev";
const BOARD_VENDOR: &str = "/sys/class/dmi/id/board_vendor";
const SUPPORTED_VENDOR: &str = "ASUSTeK";
/// The buses of AMD chipsets. A graphics card has buses too, which are left alone.
const SUPPORTED_BUS: &str = "SMBus PIIX4 adapter";

const READ: u8 = 1;
const WRITE: u8 = 0;
const BYTE_DATA: u32 = 2;
const WORD_DATA: u32 = 3;
/// The kernel's `union i2c_smbus_data`.
type Data = [u8; 34];

#[repr(C)]
pub struct Transfer {
    direction: u8,
    command: u8,
    size: u32,
    data: *mut Data,
}

nix::ioctl_write_int_bad!(set_address, 0x0703);
nix::ioctl_write_ptr_bad!(transfer, 0x0720, Transfer);

struct BusDevice {
    bus: File,
}

impl BusDevice {
    /// Fails when a driver of the kernel already uses the address.
    fn open(path: &Path, address: u8) -> io::Result<Self> {
        let bus = OpenOptions::new().read(true).write(true).open(path)?;
        // SAFETY: the request takes a plain number and the file stays open during the call.
        unsafe { set_address(bus.as_raw_fd(), i32::from(address)) }?;

        Ok(Self { bus })
    }

    fn transfer(&self, direction: u8, command: u8, size: u32, mut data: Data) -> io::Result<Data> {
        let request = Transfer {
            direction,
            command,
            size,
            data: &raw mut data,
        };
        // SAFETY: `Transfer` has the layout of the kernel's `i2c_smbus_ioctl_data`, and its
        // data is as large as the kernel's union and outlives the call.
        unsafe { transfer(self.bus.as_raw_fd(), &raw const request) }?;

        Ok(data)
    }
}

fn data_of(bytes: &[u8]) -> Data {
    let mut data = [0; 34];
    data[..bytes.len()].copy_from_slice(bytes);

    data
}

impl Device for BusDevice {
    fn read_byte(&mut self, command: u8) -> io::Result<u8> {
        let data = self.transfer(READ, command, BYTE_DATA, data_of(&[]))?;

        Ok(data[0])
    }

    fn write_byte(&mut self, command: u8, value: u8) -> io::Result<()> {
        self.transfer(WRITE, command, BYTE_DATA, data_of(&[value]))?;

        Ok(())
    }

    fn write_word(&mut self, command: u8, value: u16) -> io::Result<()> {
        self.transfer(WRITE, command, WORD_DATA, data_of(&value.to_ne_bytes()))?;

        Ok(())
    }
}

/// Empty on a mainboard that cannot have a supported controller.
pub fn find() -> Vec<Box<dyn Device>> {
    let vendor = fs::read_to_string(BOARD_VENDOR).unwrap_or_default();
    if !vendor.starts_with(SUPPORTED_VENDOR) {
        return Vec::new();
    }
    let Ok(entries) = fs::read_dir(BUSES) else {
        return Vec::new();
    };

    let mut devices: Vec<Box<dyn Device>> = Vec::new();
    for entry in entries.flatten() {
        let name = fs::read_to_string(entry.path().join("name")).unwrap_or_default();
        if !name.starts_with(SUPPORTED_BUS) {
            continue;
        }
        let path = Path::new("/dev").join(entry.file_name());
        for address in ADDRESSES {
            match BusDevice::open(&path, address) {
                Ok(device) => devices.push(Box::new(device)),
                Err(error) => {
                    tracing::debug!("could not look at {}: {error}", path.display());
                }
            }
        }
    }

    devices
}
