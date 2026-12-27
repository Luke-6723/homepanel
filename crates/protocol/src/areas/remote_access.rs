use serde::{Deserialize, Serialize};

use crate::SecretText;

#[derive(Debug, Deserialize, Serialize)]
#[serde(tag = "type", content = "value", rename_all = "snake_case")]
pub enum Request {
    Overview,
    /// Asks an outside service, so only send this when the user chose to.
    FindPublicAddress,
    SetUp(PublicEndpoint),
    ChangeEndpoint(PublicEndpoint),
    SetEnabled(bool),
    /// Puts homepanel's own version of the files back and starts the interface.
    Repair,
    AddDevice(NewDevice),
    RevokeDevice {
        id: i64,
    },
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(tag = "type", content = "value", rename_all = "snake_case")]
pub enum Response {
    Overview(Box<Overview>),
    PublicAddress(String),
    DeviceConfig(DeviceConfig),
    Done,
}

/// Requests whose answer keeps coming until one side stops.
#[derive(Debug, Deserialize, Serialize)]
#[serde(tag = "type", content = "value", rename_all = "snake_case")]
pub enum StreamRequest {}

/// Where devices find the server from outside.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct PublicEndpoint {
    /// A public address, or a name that leads to it.
    pub host: String,
    pub port: u16,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct NewDevice {
    pub name: String,
    pub uses_server_dns: bool,
}

/// Given out once. homepanel does not keep the private key in it.
#[derive(Debug, Deserialize, Serialize)]
pub struct DeviceConfig {
    pub config: SecretText,
}

#[derive(Debug, Deserialize, Serialize)]
pub struct Overview {
    pub is_software_installed: bool,
    /// The server's address in its own network, which the router must forward to.
    pub server_address: Option<String>,
    pub suggested_port: u16,
    /// Other WireGuard interfaces, which homepanel never changes.
    pub unmanaged: Vec<UnmanagedInterface>,
    pub setup: Option<Setup>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct UnmanagedInterface {
    pub name: String,
    pub is_up: bool,
}

#[derive(Debug, Deserialize, Serialize)]
pub struct Setup {
    pub interface: String,
    pub endpoint: PublicEndpoint,
    /// The address ranges of the devices.
    pub networks: Vec<String>,
    /// The server's own addresses inside those ranges.
    pub addresses: Vec<String>,
    pub state: InterfaceState,
    /// Differences between homepanel's version of its files and what is there now.
    pub outside_change: Option<String>,
    pub proxy: ProxyAccess,
    /// Ubuntu's own firewall is on and may keep devices out.
    pub is_ufw_enabled: bool,
    pub devices: Vec<Device>,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum InterfaceState {
    TurnedOff,
    Starting,
    Up,
    /// It should be up, but it is not.
    Down,
}

/// Whether the reverse proxy lets devices open the panel.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ProxyAccess {
    Open,
    /// The server's own nginx does not read homepanel's list of networks.
    Closed,
    /// Another proxy refuses the networks. homepanel cannot change that one.
    Refused,
    /// Another proxy gave no clear answer, or remote access is not up.
    Unknown,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct Device {
    pub id: i64,
    pub name: String,
    pub addresses: Vec<String>,
    pub created_at: i64,
    /// The time of the last WireGuard handshake.
    pub last_contact: Option<i64>,
    pub is_connected: bool,
    /// It was added with another public address or port, so it cannot connect.
    pub has_old_endpoint: bool,
}
