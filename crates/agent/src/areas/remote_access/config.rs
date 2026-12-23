//! The files behind the interface, and the file that a device gets.

use std::{
    fmt::Write,
    net::{IpAddr, Ipv4Addr, Ipv6Addr},
};

use homepanel_protocol::{AgentError, SecretText, areas::remote_access::PublicEndpoint};

use super::{
    keys::KeyPair,
    store::{SERVER_NUMBER, Setup, Stored},
};

const MAX_HOST_LENGTH: usize = 253;
const MAX_LABEL_LENGTH: usize = 63;
const MAX_NAME_LENGTH: usize = 40;
/// Keeps the way through the device's own router open and proves that it is connected.
const KEEPALIVE_SECONDS: u8 = 25;
/// Large enough that the text never moves in memory, which would leave copies of a key.
const CONFIG_CAPACITY: usize = 2048;
/// Set on packets to and from a port that Docker published, in a bit that nothing common uses.
const PUBLISHED_MARK: &str = "0x10000000";
/// Behind the kernel's table of the server's own addresses and before every other table.
const PUBLISHED_PRIORITY: u16 = 1000;
const BARRIER_PRIORITY: u16 = 1001;

pub fn firewall_table(interface: &str) -> String {
    format!("homepanel_{interface}")
}

/// Lets devices reach this server and nothing behind it. A container's published port
/// is part of this server: Docker rewrites its address and sends it to a bridge.
/// It runs before Docker's own chains, and a drop here is final whatever they say.
pub fn firewall_rules(setup: &Setup) -> String {
    let Setup {
        interface,
        ipv4_network,
        ..
    } = setup;
    let table = firewall_table(interface);

    format!(
        r#"# Written by homepanel. Devices on {interface} can reach this server only.
table inet {table}
delete table inet {table}
table inet {table} {{
	chain mark_published {{
		type filter hook prerouting priority dstnat + 10; policy accept;
		iifname "{interface}" ct status dnat meta mark set meta mark | {PUBLISHED_MARK}
		ip daddr {ipv4_network}/24 ct direction reply ct status dnat meta mark set meta mark | {PUBLISHED_MARK}
	}}
	chain forward {{
		type filter hook forward priority filter - 10; policy accept;
		iifname "{interface}" meta oifkind "bridge" ct status dnat accept
		iifname "{interface}" drop
		oifname "{interface}" ct status dnat ct state established,related accept
		oifname "{interface}" drop
	}}
}}
"#
    )
}

pub struct RoutingRule {
    /// Chooses IPv4 or IPv6 for `ip`.
    pub family: &'static str,
    pub rule: String,
}

/// A second barrier, because clearing the firewall removes the first. What a device sends
/// anywhere but to this server is thrown away, unless the firewall is there to mark it as
/// meant for a published port. Every rule names the interface, so nothing else is affected.
pub fn routing_rules(setup: &Setup) -> Vec<RoutingRule> {
    let interface = &setup.interface;
    let mut families = vec!["-4"];
    if setup.ipv6_network.is_some() {
        families.push("-6");
    }

    families
        .into_iter()
        .flat_map(|family| {
            [
                format!(
                    "pref {PUBLISHED_PRIORITY} iif {interface} \
                     fwmark {PUBLISHED_MARK}/{PUBLISHED_MARK} lookup main"
                ),
                format!("pref {BARRIER_PRIORITY} iif {interface} blackhole"),
            ]
            .map(|rule| RoutingRule { family, rule })
        })
        .collect()
}

/// `wg-quick` loads the rules before it makes the interface, and stops if that fails.
pub fn server_config(stored: &Stored, rules_path: &str) -> SecretText {
    let setup = &stored.setup;
    let table = firewall_table(&setup.interface);
    let routing_rules = routing_rules(setup);
    let addresses: Vec<String> = setup
        .addresses_of(SERVER_NUMBER)
        .into_iter()
        .map(|address| match address {
            IpAddr::V4(address) => format!("{address}/24"),
            IpAddr::V6(address) => format!("{address}/64"),
        })
        .collect();

    let peers_capacity = stored.devices.len() * CONFIG_CAPACITY;
    let mut config = String::with_capacity(CONFIG_CAPACITY + peers_capacity);
    config.push_str("# Written by homepanel. Change it in the panel, under Remote access.\n");
    config.push_str("[Interface]\n");
    push_line(&mut config, "Address", &addresses.join(", "));
    push_line(&mut config, "ListenPort", &setup.endpoint.port.to_string());
    push_line(&mut config, "PrivateKey", setup.private_key.expose());
    push_line(&mut config, "PreUp", &format!("nft -f {rules_path}"));
    // The kernel checks where an answer comes from with the same routing rules, and by default
    // it ignores the mark there, which would stop the answers from published ports.
    push_line(
        &mut config,
        "PreUp",
        "sysctl -q net.ipv4.conf.all.src_valid_mark=1",
    );
    for RoutingRule { family, rule } in &routing_rules {
        // A start that failed earlier may have left the rule behind.
        let replace =
            format!("ip {family} rule del {rule} 2>/dev/null || true; ip {family} rule add {rule}");
        push_line(&mut config, "PreUp", &replace);
    }
    for RoutingRule { family, rule } in &routing_rules {
        let remove = format!("ip {family} rule del {rule} || true");
        push_line(&mut config, "PostDown", &remove);
    }
    // The table is gone already when another program cleared the firewall.
    push_line(
        &mut config,
        "PostDown",
        &format!("nft delete table inet {table} || true"),
    );

    for device in &stored.devices {
        let _ = write!(config, "\n[Peer]\n# {}\n", device.name);
        push_line(&mut config, "PublicKey", &device.public_key);
        let addresses = setup.addresses_of(device.number);
        push_line(&mut config, "AllowedIPs", &single_addresses(&addresses));
    }

    SecretText::new(config)
}

pub struct DeviceOptions<'a> {
    pub number: u8,
    pub keys: &'a KeyPair,
    pub server_public_key: &'a str,
    /// The server's address in its own network, so that names which lead there work too.
    pub server_address: Option<Ipv4Addr>,
    pub dns: Option<IpAddr>,
}

pub fn device_config(setup: &Setup, options: &DeviceOptions<'_>) -> SecretText {
    let mut reachable = setup.addresses_of(SERVER_NUMBER);
    reachable.extend(options.server_address.map(IpAddr::V4));

    let mut config = String::with_capacity(CONFIG_CAPACITY);
    config.push_str("[Interface]\n");
    push_line(&mut config, "PrivateKey", options.keys.private_key.expose());
    let addresses = setup.addresses_of(options.number);
    push_line(&mut config, "Address", &single_addresses(&addresses));
    if let Some(dns) = options.dns {
        push_line(&mut config, "DNS", &dns.to_string());
    }

    config.push_str("\n[Peer]\n");
    push_line(&mut config, "PublicKey", options.server_public_key);
    push_line(&mut config, "AllowedIPs", &single_addresses(&reachable));
    push_line(&mut config, "Endpoint", &format_endpoint(&setup.endpoint));
    push_line(
        &mut config,
        "PersistentKeepalive",
        &KEEPALIVE_SECONDS.to_string(),
    );

    SecretText::new(config)
}

/// What nginx needs to let devices open the panel.
pub fn proxy_rules(setup: &Setup) -> String {
    let mut rules = String::from("# Written by homepanel. Lets VPN devices open the panel.\n");
    for network in setup.networks() {
        let _ = writeln!(rules, "allow {network};");
    }

    rules
}

fn push_line(config: &mut String, name: &str, value: &str) {
    config.push_str(name);
    config.push_str(" = ");
    config.push_str(value);
    config.push('\n');
}

fn single_addresses(addresses: &[IpAddr]) -> String {
    let networks: Vec<String> = addresses
        .iter()
        .map(|address| match address {
            IpAddr::V4(address) => format!("{address}/32"),
            IpAddr::V6(address) => format!("{address}/128"),
        })
        .collect();

    networks.join(", ")
}

fn format_endpoint(endpoint: &PublicEndpoint) -> String {
    let PublicEndpoint { host, port } = endpoint;
    if host.parse::<Ipv6Addr>().is_ok() {
        return format!("[{host}]:{port}");
    }

    format!("{host}:{port}")
}

/// Hides the value of every line that names a key, in a configuration file or in a
/// difference between two of them.
pub fn hide_keys(text: &str) -> String {
    let mut hidden = String::with_capacity(text.len());
    for line in text.lines() {
        match line.split_once('=') {
            Some((name, _)) if name.to_ascii_lowercase().contains("key") => {
                hidden.push_str(name);
                hidden.push_str("= (hidden)");
            }
            _ => hidden.push_str(line),
        }
        hidden.push('\n');
    }

    hidden
}

pub fn check_endpoint(endpoint: &PublicEndpoint) -> Result<PublicEndpoint, AgentError> {
    let host = endpoint.host.trim().to_ascii_lowercase();
    if endpoint.port == 0 {
        return Err(invalid("Choose a port from 1 to 65535."));
    }
    if !is_reachable_address(&host) && !is_host_name(&host) {
        return Err(invalid(
            "Enter the public address of your internet connection, or a name that leads to it, \
             for example vpn.example.com. Leave out the port.",
        ));
    }

    Ok(PublicEndpoint {
        host,
        port: endpoint.port,
    })
}

fn is_reachable_address(host: &str) -> bool {
    let Ok(address) = host.parse::<IpAddr>() else {
        return false;
    };

    !address.is_loopback() && !address.is_unspecified() && !address.is_multicast()
}

fn is_host_name(host: &str) -> bool {
    let last_label = host.rsplit('.').next().unwrap_or_default();
    let has_letter = last_label.bytes().any(|byte| byte.is_ascii_lowercase());

    host.len() <= MAX_HOST_LENGTH
        && host != "localhost"
        && has_letter
        && host.split('.').all(is_label)
}

fn is_label(label: &str) -> bool {
    !label.is_empty()
        && label.len() <= MAX_LABEL_LENGTH
        && !label.starts_with('-')
        && !label.ends_with('-')
        && label
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
}

/// The name goes into a comment in the configuration file, so it must stay on one line.
pub fn check_device_name(name: &str) -> Result<String, AgentError> {
    let name = name.trim();
    let is_too_long = name.chars().count() > MAX_NAME_LENGTH;
    if name.is_empty() || is_too_long || name.chars().any(char::is_control) {
        return Err(invalid(&format!(
            "Enter a name of up to {MAX_NAME_LENGTH} characters."
        )));
    }

    Ok(name.to_owned())
}

pub fn invalid(message: &str) -> AgentError {
    AgentError::InvalidInput(message.to_owned())
}
