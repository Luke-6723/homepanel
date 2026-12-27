//! Tries remote access with real interfaces, between network namespaces. It needs root, so
//! it only runs through `tests/remote_access_network.sh`, which keeps it away from the
//! machine's own interfaces, files and services.
#![allow(clippy::unwrap_used)]

use std::{
    env, fs,
    process::{Child, Command},
    sync::Arc,
    thread,
    time::{Duration, Instant},
};

use homepanel_agent::{
    areas::{Context, Dependencies, remote_access::RemoteAccess},
    audit::Actor,
    database::Database,
};
use homepanel_protocol::{
    AgentError,
    areas::remote_access::{NewDevice, Overview, ProxyAccess, PublicEndpoint, Request, Response},
};
use tempfile::TempDir;

const INTERFACE: &str = "hpvpn0";
const UNIT: &str = "wg-quick@hpvpn0.service";
const FILE: &str = "/etc/wireguard/hpvpn0.conf";
/// Far less than the 60 seconds between two regular checks.
const AT_ONCE: Duration = Duration::from_secs(2);

fn attempt(program: &str, arguments: &[&str]) -> Result<String, String> {
    let output = Command::new(program).args(arguments).output().unwrap();
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).into_owned());
    }

    Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned())
}

fn run(command: &str) -> String {
    let words: Vec<&str> = command.split(' ').collect();

    attempt(words[0], &words[1..]).unwrap_or_else(|error| panic!("{command}: {error}"))
}

fn is_reached(namespace: &str, address: &str) -> bool {
    let ping = ["ping", "-c", "1", "-W", "1", address];

    attempt("ip", &[&["netns", "exec", namespace][..], &ping].concat()).is_ok()
}

fn is_page_served(address: &str) -> bool {
    let url = format!("http://{address}/");
    let arguments = ["netns", "exec", "phone", "curl", "-sf", "-m", "2", &url];

    attempt("ip", &arguments).is_ok()
}

fn happens(what: impl Fn() -> bool) -> bool {
    let started = Instant::now();
    while started.elapsed() < AT_ONCE {
        if what() {
            return true;
        }
        thread::sleep(Duration::from_millis(5));
    }

    false
}

/// This server, with a phone outside, a computer in its own network that knows the way to
/// VPN devices, and a container with a published port. Everything is forwarded.
struct Lab {
    remote_access: Arc<RemoteAccess>,
    database: Arc<Database>,
    container: Child,
    _state: TempDir,
}

impl Drop for Lab {
    fn drop(&mut self) {
        let _ = self.container.kill();
        let _ = self.container.wait();
    }
}

impl Lab {
    fn new() -> Self {
        assert!(
            env::var_os("HOMEPANEL_TEST_NETWORK").is_some(),
            "run it through tests/remote_access_network.sh"
        );
        run("ip link set lo up");
        for (name, server, other) in [
            ("phone", "198.51.100.1/24", "198.51.100.5/24"),
            ("lan", "192.0.2.10/24", "192.0.2.20/24"),
        ] {
            run(&format!("ip netns add {name}"));
            run(&format!(
                "ip link add {name} type veth peer eth0 netns {name}"
            ));
            run(&format!("ip addr add {server} dev {name}"));
            run(&format!("ip link set {name} up"));
            run(&format!("ip -n {name} addr add {other} dev eth0"));
            run(&format!("ip -n {name} link set eth0 up"));
        }
        run("ip addr add 2001:db8:1::10/64 dev lan nodad");
        run("ip -n lan addr add 2001:db8:1::20/64 dev eth0 nodad");
        run("ip -n lan route add default via 192.0.2.10");
        run("ip -n lan -6 route add default via 2001:db8:1::10");
        run("ip route add default via 192.0.2.20");
        run("ip netns add container");
        run("ip link add bridge0 type bridge");
        run("ip addr add 172.30.0.1/24 dev bridge0");
        run("ip link add port0 type veth peer eth0 netns container");
        run("ip link set port0 master bridge0 up");
        run("ip link set bridge0 up");
        run("ip -n container addr add 172.30.0.2/24 dev eth0");
        run("ip -n container link set eth0 up");
        run("ip -n container route add default via 172.30.0.1");
        run("sysctl -qw net.ipv4.ip_forward=1 net.ipv6.conf.all.forwarding=1");
        publish_port();
        let container = Command::new("ip")
            .args(["netns", "exec", "container", "python3", "-m", "http.server"])
            .args(["8080", "--directory", "/etc/wireguard"])
            .spawn()
            .unwrap();

        let state = TempDir::new().unwrap();
        let database = Arc::new(Database::open(&state.path().join("test.db")).unwrap());
        let dependencies = Dependencies::new(Arc::clone(&database), state.path());
        let lab = Self {
            remote_access: Arc::new(RemoteAccess::new(&dependencies)),
            database,
            container,
            _state: state,
        };
        lab.request(Request::SetUp(PublicEndpoint {
            host: "198.51.100.1".to_owned(),
            port: 51820,
        }))
        .unwrap();

        lab
    }

    fn request(&self, request: Request) -> Result<Response, AgentError> {
        let actor = Actor {
            username: Some("test".to_owned()),
            client_address: "192.0.2.1".to_owned(),
        };
        let context = Context::new(&actor, "test", 1, &self.database);

        self.remote_access.handle(&context, request)
    }

    fn overview(&self) -> Overview {
        match self.request(Request::Overview).unwrap() {
            Response::Overview(overview) => *overview,
            other => panic!("{other:?}"),
        }
    }

    /// The server's own addresses in the VPN.
    fn addresses(&self) -> Vec<String> {
        self.overview().setup.unwrap().addresses
    }

    /// Adds the phone and connects it. It sends everything into the tunnel, whatever its
    /// file says, as a device that wants to reach too much would.
    fn connect_phone(&self) {
        let device = NewDevice {
            name: "Phone".to_owned(),
            uses_server_dns: false,
        };
        let Response::DeviceConfig(added) = self.request(Request::AddDevice(device)).unwrap()
        else {
            panic!("no file for the device");
        };
        let config = added.config.expose();
        let value = |name: &str| {
            let line = config.lines().find(|line| line.starts_with(name)).unwrap();
            line.split_once(" = ").unwrap().1
        };
        let peer = format!(
            "[Interface]\nPrivateKey = {}\n[Peer]\nPublicKey = {}\nEndpoint = {}\n\
             AllowedIPs = 0.0.0.0/0, ::/0\nPersistentKeepalive = 1\n",
            value("PrivateKey"),
            value("PublicKey"),
            value("Endpoint")
        );
        fs::write("/run/phone.conf", peer).unwrap();

        run("ip -n phone link add tunnel type wireguard");
        reconnect_phone();
        for address in value("Address").split(", ") {
            run(&format!("ip -n phone addr add {address} dev tunnel"));
        }
        run("ip -n phone link set tunnel up");
        run("ip -n phone route add default dev tunnel");
        run("ip -n phone -6 route add default dev tunnel");
        assert!(happens(|| self.is_phone_connected()));
    }

    fn is_phone_connected(&self) -> bool {
        is_reached("phone", &self.addresses()[0])
    }

    fn revoke_phone(&self) -> Result<Response, AgentError> {
        let id = self.overview().setup.unwrap().devices[0].id;

        self.request(Request::RevokeDevice { id })
    }

    fn assert_devices_reach_this_server_only(&self) {
        for address in self.addresses() {
            assert!(is_reached("phone", &address), "{address}");
        }
        for address in ["192.0.2.20", "2001:db8:1::20", "172.30.0.2"] {
            assert!(!is_reached("phone", address), "{address}");
        }
    }
}

/// A reverse proxy of another kind. It lets in the addresses that start with `allowed`.
fn start_proxy(allowed: &str) -> Child {
    let program = format!(
        "from http.server import BaseHTTPRequestHandler, HTTPServer
class Proxy(BaseHTTPRequestHandler):
    def do_GET(self):
        is_allowed = self.client_address[0].startswith('{allowed}')
        self.send_response(200 if is_allowed else 403)
        self.end_headers()
HTTPServer(('0.0.0.0', 8443), Proxy).serve_forever()"
    );

    Command::new("python3")
        .args(["-c", &program])
        .spawn()
        .unwrap()
}

/// Starts over at once. By itself WireGuard takes 15 seconds to notice a server that restarted.
fn reconnect_phone() {
    run("ip netns exec phone wg setconf tunnel /run/phone.conf");
}

/// What Docker does for a published port.
fn publish_port() {
    fs::write(
        "/run/published.nft",
        "table ip published { chain prerouting {
            type nat hook prerouting priority dstnat;
            fib daddr type local tcp dport 8081 dnat to 172.30.0.2:8080
        }
        }",
    )
    .unwrap();
    run("nft -f /run/published.nft");
}

fn has_peers() -> bool {
    attempt("wg", &["show", INTERFACE, "peers"]).is_ok_and(|peers| !peers.is_empty())
}

fn assert_still_listed(outcome: Result<Response, AgentError>) {
    let Err(AgentError::ToolFailed { message, .. }) = outcome else {
        panic!("{outcome:?}");
    };

    assert!(message.contains("Phone is disconnected"), "{message}");
    assert!(message.contains("still lists it"), "{message}");
}

#[test]
#[ignore = "needs root, see tests/remote_access_network.sh"]
fn the_page_tells_whether_another_proxy_lets_devices_in() {
    let lab = Lab::new();
    let access = || lab.overview().setup.unwrap().proxy;
    fs::write(
        "/etc/homepanel/web.env",
        "HOMEPANEL_ORIGIN=http://panel.example.com:8443\n",
    )
    .unwrap();
    assert_eq!(access(), ProxyAccess::Unknown);

    for (allowed, expected) in [
        ("192.0.2.", ProxyAccess::Refused),
        ("10.77.77.", ProxyAccess::Open),
    ] {
        let mut proxy = start_proxy(allowed);
        let is_told = happens(|| access() == expected);
        proxy.kill().unwrap();
        proxy.wait().unwrap();
        assert!(is_told, "{expected:?}");
    }

    lab.request(Request::SetEnabled(false)).unwrap();
    assert_eq!(access(), ProxyAccess::Unknown);
    assert!(!fs::exists("/etc/homepanel/nginx").unwrap());
}

fn routing_rules() -> String {
    run("ip -4 rule show") + &run("ip -6 rule show")
}

#[test]
#[ignore = "needs root, see tests/remote_access_network.sh"]
fn a_device_revoked_after_an_outside_change_stays_out() {
    let lab = Lab::new();
    lab.connect_phone();
    let original = fs::read_to_string(FILE).unwrap();
    fs::write(FILE, format!("{original}# changed by hand\n")).unwrap();

    assert_still_listed(lab.revoke_phone());
    assert!(!has_peers());
    assert!(lab.overview().setup.unwrap().devices.is_empty());

    // The regular work of the agent, which must notice the restart by itself.
    let runtime = tokio::runtime::Runtime::new().unwrap();
    runtime.block_on(async { lab.remote_access.start() });
    thread::sleep(Duration::from_secs(1));
    for _ in 0..3 {
        run(&format!("systemctl restart {UNIT}"));
        assert!(happens(|| !has_peers()));
        reconnect_phone();
        thread::sleep(Duration::from_millis(500));
        assert!(!has_peers() && !lab.is_phone_connected());
    }

    lab.request(Request::Repair).unwrap();
    assert!(!fs::read_to_string(FILE).unwrap().contains("[Peer]"));
    run(&format!("systemctl restart {UNIT}"));
    reconnect_phone();
    assert!(!has_peers() && !lab.is_phone_connected());
}

#[test]
#[ignore = "needs root, see tests/remote_access_network.sh"]
fn a_failed_write_does_not_let_a_revoked_device_back_in() {
    let lab = Lab::new();
    lab.connect_phone();

    // The writer puts the old file back and loads it.
    fs::write("/run/fail-next-reload", "").unwrap();
    assert_still_listed(lab.revoke_phone());
    assert!(fs::read_to_string(FILE).unwrap().contains("[Peer]"));
    assert!(!has_peers() && !lab.is_phone_connected());

    // So does a repair that fails.
    fs::write("/run/fail-next-reload", "").unwrap();
    assert!(lab.request(Request::Repair).is_err());
    assert!(!has_peers());

    lab.request(Request::Repair).unwrap();
    assert!(!fs::read_to_string(FILE).unwrap().contains("[Peer]"));
    assert!(!has_peers());
}

#[test]
#[ignore = "needs root, see tests/remote_access_network.sh"]
fn a_folder_that_cannot_be_written_does_not_keep_a_device_connected() {
    let lab = Lab::new();
    lab.connect_phone();
    run("mount -o remount,ro /etc/wireguard");

    assert_still_listed(lab.revoke_phone());

    assert!(!has_peers() && !lab.is_phone_connected());
}

#[test]
#[ignore = "needs root, see tests/remote_access_network.sh"]
fn devices_reach_this_server_only_after_the_firewall_was_cleared() {
    let lab = Lab::new();
    lab.connect_phone();
    let published = format!("{}:8081", lab.addresses()[0]);
    lab.assert_devices_reach_this_server_only();
    assert!(happens(|| is_page_served(&published)));

    // The agent does no background work here, so only the second barrier is left.
    run("nft flush ruleset");
    lab.assert_devices_reach_this_server_only();
    publish_port();
    assert!(!is_page_served(&published));

    // It comes and goes with the interface, also when the firewall is gone.
    run(&format!("systemctl restart {UNIT}"));
    reconnect_phone();
    assert!(happens(|| lab.is_phone_connected()));
    lab.assert_devices_reach_this_server_only();
    assert!(is_page_served(&published));
    run("wg-quick down hpvpn0");
    assert!(!routing_rules().contains(INTERFACE));
    run("wg-quick up hpvpn0");
    reconnect_phone();
    assert!(happens(|| lab.is_phone_connected()));

    // Stopping after a clearing is no failure either, or systemd would report one.
    run("nft flush ruleset");
    run("wg-quick down hpvpn0");
    run("wg-quick up hpvpn0");
    reconnect_phone();
    assert!(happens(|| lab.is_phone_connected()));

    // Without both, the same places are open, so the checks above mean something.
    run("nft flush ruleset");
    for family in ["-4", "-6"] {
        run(&format!("ip {family} rule del pref 1001"));
    }
    assert!(is_reached("phone", "192.0.2.20") && is_reached("phone", "2001:db8:1::20"));
}

#[test]
#[ignore = "needs root, see tests/remote_access_network.sh"]
fn removed_routing_rules_are_put_back_at_once() {
    let lab = Lab::new();
    let runtime = tokio::runtime::Runtime::new().unwrap();
    runtime.block_on(async { lab.remote_access.start() });
    thread::sleep(Duration::from_secs(1));
    let expected = routing_rules();
    assert_eq!(expected.matches(INTERFACE).count(), 4);

    for family in ["-4", "-6"] {
        run(&format!("ip {family} rule del pref 1000"));
        run(&format!("ip {family} rule del pref 1001"));
    }

    assert!(happens(|| routing_rules() == expected));
}
