//! Finds the units that the user reaches this server through.

use std::{
    collections::{HashMap, HashSet},
    fs,
    path::Path,
};

use homepanel_protocol::areas::services::AccessRole;

const HTTPS_PORT: u16 = 443;
const HOMEPANEL_UNITS: &[&str] = &["homepanel-agent.service", "homepanel-web.service"];
const SSH_UNITS: &[&str] = &["ssh.service", "ssh.socket", "sshd.service", "sshd.socket"];
const NETWORK_UNITS: &[&str] = &[
    "NetworkManager.service",
    "dbus.service",
    "dbus.socket",
    "networking.service",
    "systemd-networkd.service",
    "systemd-networkd.socket",
];
/// A reverse proxy in a container stops with these.
const CONTAINER_UNITS: &[&str] = &["containerd.service", "docker.service"];

pub struct Roles {
    own_unit: Option<String>,
    reverse_proxies: HashSet<String>,
}

impl Roles {
    pub fn detect() -> Self {
        Self {
            own_unit: own_unit(),
            reverse_proxies: find_reverse_proxies(),
        }
    }

    pub fn of(&self, unit: &str) -> Option<AccessRole> {
        if HOMEPANEL_UNITS.contains(&unit) || self.own_unit.as_deref() == Some(unit) {
            return Some(AccessRole::Homepanel);
        }
        if SSH_UNITS.contains(&unit) {
            return Some(AccessRole::Ssh);
        }
        if self.reverse_proxies.contains(unit) {
            return Some(AccessRole::ReverseProxy);
        }

        NETWORK_UNITS.contains(&unit).then_some(AccessRole::Network)
    }
}

/// The unit that this agent runs in. It differs from the installed name in a
/// development copy.
pub fn own_unit() -> Option<String> {
    let cgroup = fs::read_to_string("/proc/self/cgroup").ok()?;

    service_in_cgroup(&cgroup)
}

struct TcpSocket {
    local_port: u16,
    remote_port: u16,
    is_listening: bool,
    inode: u64,
}

/// A proxy either accepts HTTPS or has a connection to homepanel's own port.
fn find_reverse_proxies() -> HashSet<String> {
    let sockets: Vec<_> = ["/proc/net/tcp", "/proc/net/tcp6"]
        .iter()
        .filter_map(|path| fs::read_to_string(path).ok())
        .flat_map(|table| parse_sockets(&table))
        .collect();
    let owners = find_owners(&sockets.iter().map(|socket| socket.inode).collect());
    let web_ports: HashSet<_> = sockets
        .iter()
        .filter(|socket| socket.is_listening)
        .filter(|socket| owners.get(&socket.inode).is_some_and(|pid| is_web(*pid)))
        .map(|socket| socket.local_port)
        .collect();

    sockets
        .iter()
        .filter(|socket| {
            let accepts_https = socket.is_listening && socket.local_port == HTTPS_PORT;
            let uses_homepanel = !socket.is_listening && web_ports.contains(&socket.remote_port);
            accepts_https || uses_homepanel
        })
        .filter_map(|socket| owners.get(&socket.inode))
        .filter_map(|pid| fs::read_to_string(format!("/proc/{pid}/cgroup")).ok())
        .flat_map(|cgroup| units_in_cgroup(&cgroup))
        .collect()
}

fn parse_sockets(table: &str) -> Vec<TcpSocket> {
    table.lines().skip(1).filter_map(parse_socket).collect()
}

/// The columns are number, local address, remote address, state, and later the inode.
fn parse_socket(line: &str) -> Option<TcpSocket> {
    const LISTENING: &str = "0A";
    let columns: Vec<_> = line.split_whitespace().collect();

    Some(TcpSocket {
        local_port: parse_port(columns.get(1)?)?,
        remote_port: parse_port(columns.get(2)?)?,
        is_listening: *columns.get(3)? == LISTENING,
        inode: columns.get(9)?.parse().ok()?,
    })
}

fn parse_port(address: &str) -> Option<u16> {
    let (_, port) = address.rsplit_once(':')?;

    u16::from_str_radix(port, 16).ok()
}

fn find_owners(inodes: &HashSet<u64>) -> HashMap<u64, u32> {
    let mut owners = HashMap::new();
    let Ok(processes) = fs::read_dir("/proc") else {
        return owners;
    };

    for process in processes.flatten() {
        let Some(pid) = process
            .file_name()
            .to_str()
            .and_then(|name| name.parse().ok())
        else {
            continue;
        };
        for inode in open_sockets(&process.path()) {
            if inodes.contains(&inode) {
                owners.insert(inode, pid);
            }
        }
    }

    owners
}

/// A process can end at any moment, so whatever cannot be read is left out.
fn open_sockets(process: &Path) -> Vec<u64> {
    let Ok(files) = fs::read_dir(process.join("fd")) else {
        return Vec::new();
    };

    files
        .flatten()
        .filter_map(|file| fs::read_link(file.path()).ok())
        .filter_map(|target| {
            target
                .to_str()?
                .strip_prefix("socket:[")?
                .strip_suffix(']')?
                .parse()
                .ok()
        })
        .collect()
}

fn is_web(pid: u32) -> bool {
    let Ok(command) = fs::read(format!("/proc/{pid}/cmdline")) else {
        return false;
    };
    let mut arguments = command.split(|byte| *byte == 0);
    let is_homepanel = arguments
        .next()
        .is_some_and(|program| program.ends_with(b"homepanel"));

    is_homepanel && arguments.next() == Some(b"web")
}

pub fn units_in_cgroup(cgroup: &str) -> Vec<String> {
    let is_container = ["/docker-", "/docker/", "/libpod-"]
        .iter()
        .any(|marker| cgroup.contains(marker));
    if is_container {
        return CONTAINER_UNITS.iter().map(|&unit| unit.into()).collect();
    }

    service_in_cgroup(cgroup).into_iter().collect()
}

fn service_in_cgroup(cgroup: &str) -> Option<String> {
    let service = cgroup
        .trim()
        .split('/')
        .find(|part| part.ends_with(".service"))?;
    // Programs of a signed-in user are not the server's own.
    if service.starts_with("user@") {
        return None;
    }

    Some(service.to_owned())
}
