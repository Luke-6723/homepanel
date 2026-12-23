//! What is already in use on this server, and free values for a new interface.

use std::{
    collections::BTreeSet,
    fs,
    net::{IpAddr, Ipv4Addr, Ipv6Addr},
    path::Path,
    time::Duration,
};

use homepanel_protocol::areas::remote_access::UnmanagedInterface;
use serde::Deserialize;

use crate::command;

const TIMEOUT: Duration = Duration::from_secs(10);
const DEFAULT_PORT: u16 = 51820;
pub const NAME_PREFIX: &str = "hpvpn";
const DEVICE_PREFIX_LENGTH: u8 = 24;
const IPV6_SWITCH: &str = "/proc/sys/net/ipv6/conf/all/disable_ipv6";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Ipv4Network {
    pub address: Ipv4Addr,
    pub prefix_length: u8,
}

impl Ipv4Network {
    pub fn parse(text: &str) -> Option<Self> {
        let (address, prefix_length) = text.split_once('/').unwrap_or((text, "32"));
        let network = Self {
            address: address.trim().parse().ok()?,
            prefix_length: prefix_length.trim().parse().ok()?,
        };

        (network.prefix_length <= 32).then_some(network)
    }

    fn overlaps(self, other: Self) -> bool {
        let shorter = u32::from(self.prefix_length.min(other.prefix_length));
        let mask = u32::MAX.checked_shl(32 - shorter).unwrap_or(0);

        u32::from(self.address) & mask == u32::from(other.address) & mask
    }
}

#[derive(Deserialize)]
struct Link {
    #[serde(default)]
    ifname: String,
    #[serde(default)]
    linkinfo: LinkInfo,
    #[serde(default)]
    addr_info: Vec<Address>,
}

#[derive(Default, Deserialize)]
struct LinkInfo {
    #[serde(default)]
    info_kind: String,
}

#[derive(Deserialize)]
struct Address {
    local: Option<IpAddr>,
    prefixlen: u8,
    scope: String,
}

#[derive(Deserialize)]
struct Route {
    dst: String,
    dev: Option<String>,
}

/// The part of another WireGuard configuration file that says what it uses.
struct OtherConfig {
    name: String,
    ports: Vec<u16>,
    networks: Vec<Ipv4Network>,
}

pub struct Usage {
    links: Vec<Link>,
    routes: Vec<Route>,
    udp_ports: BTreeSet<u16>,
    others: Vec<OtherConfig>,
}

impl Usage {
    pub fn read(config_directory: &Path) -> Result<Self, String> {
        Ok(Self {
            links: run_ip(&["-details", "-json", "address", "show"])?,
            routes: run_ip(&["-4", "-json", "route", "show", "table", "all"])?,
            udp_ports: ["/proc/self/net/udp", "/proc/self/net/udp6"]
                .into_iter()
                .filter_map(|path| fs::read_to_string(path).ok())
                .flat_map(|table| local_ports(&table))
                .collect(),
            others: read_configs(config_directory),
        })
    }

    pub fn has_wireguard_interface(&self, name: &str) -> bool {
        self.wireguard_links().any(|link| link.ifname == name)
    }

    fn wireguard_links(&self) -> impl Iterator<Item = &Link> {
        self.links
            .iter()
            .filter(|link| link.linkinfo.info_kind == "wireguard")
    }

    /// Every WireGuard interface that is up or configured, apart from `own`.
    pub fn unmanaged(&self, own: Option<&str>) -> Vec<UnmanagedInterface> {
        let up: BTreeSet<&str> = self
            .wireguard_links()
            .map(|link| link.ifname.as_str())
            .collect();
        let configured = self.others.iter().map(|other| other.name.as_str());
        let names: BTreeSet<&str> = up.iter().copied().chain(configured).collect();

        names
            .into_iter()
            .filter(|name| Some(*name) != own)
            .map(|name| UnmanagedInterface {
                name: name.to_owned(),
                is_up: up.contains(name),
            })
            .collect()
    }

    /// The address on the interface that leads to the router.
    pub fn server_address(&self) -> Option<Ipv4Addr> {
        let device = self
            .routes
            .iter()
            .find(|route| route.dst == "default")?
            .dev
            .as_ref()?;
        let link = self.links.iter().find(|link| &link.ifname == device)?;

        link.addr_info
            .iter()
            .filter(|address| address.scope == "global")
            .find_map(|address| match address.local {
                Some(IpAddr::V4(local)) => Some(local),
                _ => None,
            })
    }

    pub fn is_port_free(&self, port: u16) -> bool {
        !self.udp_ports.contains(&port)
            && !self.others.iter().any(|other| other.ports.contains(&port))
    }

    pub fn free_port(&self) -> u16 {
        (DEFAULT_PORT..=u16::MAX)
            .find(|port| self.is_port_free(*port))
            .unwrap_or(DEFAULT_PORT)
    }

    pub fn free_interface(&self) -> Option<String> {
        (0..100)
            .map(|number| format!("{NAME_PREFIX}{number}"))
            .find(|name| {
                !self.links.iter().any(|link| &link.ifname == name)
                    && !self.others.iter().any(|other| &other.name == name)
            })
    }

    /// A /24 that nothing on this server uses or routes.
    pub fn free_ipv4_network(&self) -> Option<Ipv4Addr> {
        let in_use: Vec<Ipv4Network> = self.ipv4_in_use().collect();
        let tens = (77..=255).map(|third| Ipv4Addr::new(10, 77, third, 0));
        let others = (0..=255).map(|third| Ipv4Addr::new(172, 29, third, 0));
        let last = (0..=255).map(|third| Ipv4Addr::new(192, 168, third, 0));

        tens.chain(others).chain(last).find(|address| {
            let candidate = Ipv4Network {
                address: *address,
                prefix_length: DEVICE_PREFIX_LENGTH,
            };
            !in_use.iter().any(|network| network.overlaps(candidate))
        })
    }

    fn ipv4_in_use(&self) -> impl Iterator<Item = Ipv4Network> {
        let addresses = self.links.iter().flat_map(|link| &link.addr_info);
        let addresses = addresses.filter_map(|address| match address.local {
            Some(IpAddr::V4(local)) => Some(Ipv4Network {
                address: local,
                prefix_length: address.prefixlen,
            }),
            _ => None,
        });
        let routes = self
            .routes
            .iter()
            .filter_map(|route| Ipv4Network::parse(&route.dst))
            .filter(|network| network.prefix_length > 0);
        let configured = self.others.iter().flat_map(|other| other.networks.clone());

        addresses.chain(routes).chain(configured)
    }
}

/// A random private range, or `None` when IPv6 is off on this server.
pub fn new_ipv6_network() -> Result<Option<Ipv6Addr>, getrandom::Error> {
    let switch = fs::read_to_string(IPV6_SWITCH).unwrap_or_default();
    if switch.trim() != "0" {
        return Ok(None);
    }

    let mut bytes = [0; 16];
    getrandom::fill(&mut bytes[1..6])?;
    bytes[0] = 0xfd;

    Ok(Some(Ipv6Addr::from(bytes)))
}

fn run_ip<T: for<'de> Deserialize<'de>>(arguments: &[&str]) -> Result<Vec<T>, String> {
    let printed = command::run("ip", arguments, TIMEOUT)?;
    if printed.trim().is_empty() {
        return Ok(Vec::new());
    }

    serde_json::from_str(&printed).map_err(|error| format!("ip: {error}"))
}

/// Reads the second column of `/proc/net/udp`, for example `0100007F:0035`.
fn local_ports(table: &str) -> Vec<u16> {
    table
        .lines()
        .skip(1)
        .filter_map(|line| line.split_whitespace().nth(1))
        .filter_map(|local| u16::from_str_radix(local.rsplit_once(':')?.1, 16).ok())
        .collect()
}

fn read_configs(directory: &Path) -> Vec<OtherConfig> {
    let Ok(files) = fs::read_dir(directory) else {
        return Vec::new();
    };

    files
        .flatten()
        .filter_map(|file| {
            let path = file.path();
            let name = path.file_name()?.to_str()?.strip_suffix(".conf")?;
            if name.starts_with('.') {
                return None;
            }
            let contents = fs::read_to_string(&path).ok()?;
            Some(read_config(name, &contents))
        })
        .collect()
}

fn read_config(name: &str, contents: &str) -> OtherConfig {
    let mut config = OtherConfig {
        name: name.to_owned(),
        ports: Vec::new(),
        networks: Vec::new(),
    };

    for line in contents.lines() {
        let line = line.split('#').next().unwrap_or_default();
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        match key.trim().to_ascii_lowercase().as_str() {
            "listenport" => config.ports.extend(value.trim().parse::<u16>().ok()),
            "address" | "allowedips" => config.networks.extend(
                value
                    .split(',')
                    .filter_map(|network| Ipv4Network::parse(network.trim()))
                    .filter(|network| network.prefix_length > 0),
            ),
            _ => {}
        }
    }

    config
}
