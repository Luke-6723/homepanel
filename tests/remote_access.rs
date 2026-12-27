#![allow(clippy::unwrap_used)]

use std::{fs, net::UdpSocket, thread};

use homepanel_agent::{
    areas::remote_access::{
        config::{self, DeviceOptions},
        dns,
        keys::KeyPair,
        network::{Ipv4Network, Usage},
        proxy,
        store::{self, Setup, Stored, StoredDevice},
    },
    database::Database,
};
use homepanel_protocol::{
    SecretText,
    areas::remote_access::{ProxyAccess, PublicEndpoint},
};
use tempfile::TempDir;

/// The first key pair of RFC 7748, section 6.1.
const PRIVATE_KEY: &str = "dwdtCnMYpX08FsFyUbJmRd9ML4frwJkqsXf7pR25LCo=";
const PUBLIC_KEY: &str = "hSDwCYkwp1R0i33ctD73Wg2/Og0mOBr066SpjqqbTmo=";

fn endpoint(host: &str, port: u16) -> PublicEndpoint {
    PublicEndpoint {
        host: host.to_owned(),
        port,
    }
}

fn device(name: &str, number: u8, public_key: &str) -> StoredDevice {
    StoredDevice {
        id: i64::from(number),
        name: name.to_owned(),
        public_key: public_key.to_owned(),
        number,
        endpoint: endpoint("vpn.example.com", 51820),
        created_at: 1_000,
        last_contact: None,
    }
}

fn stored(devices: Vec<StoredDevice>) -> Stored {
    Stored {
        setup: Setup {
            interface: "hpvpn0".to_owned(),
            endpoint: endpoint("vpn.example.com", 51820),
            ipv4_network: "10.77.0.0".parse().unwrap(),
            ipv6_network: Some("fd00:1:2::".parse().unwrap()),
            private_key: SecretText::new(PRIVATE_KEY.to_owned()),
            is_enabled: true,
        },
        devices,
    }
}

#[test]
fn the_panel_address_comes_from_the_web_settings() {
    let settings = "# written by the installer\nHOMEPANEL_ORIGIN=https://panel.example.com\n";

    assert_eq!(
        proxy::panel_origin(settings),
        Some("https://panel.example.com")
    );
    assert_eq!(proxy::panel_origin("HOMEPANEL_ORIGIN=--help"), None);
    assert_eq!(proxy::panel_origin(""), None);
}

#[test]
fn only_a_clear_answer_says_whether_the_proxy_lets_devices_in() {
    assert_eq!(proxy::access_from_status("200"), ProxyAccess::Open);
    assert_eq!(proxy::access_from_status("403"), ProxyAccess::Refused);
    for status in ["", "000", "404", "502"] {
        assert_eq!(proxy::access_from_status(status), ProxyAccess::Unknown);
    }
}

#[test]
fn a_public_key_belongs_to_its_private_key() {
    let known = KeyPair::from_private_key(&SecretText::new(PRIVATE_KEY.to_owned())).unwrap();
    let first = KeyPair::generate().unwrap();
    let second = KeyPair::generate().unwrap();

    assert_eq!(known.public_key, PUBLIC_KEY);
    assert_ne!(first.private_key.expose(), second.private_key.expose());
    assert_eq!(
        KeyPair::from_private_key(&first.private_key)
            .unwrap()
            .public_key,
        first.public_key
    );
    assert!(KeyPair::from_private_key(&SecretText::new("short".to_owned())).is_none());
}

#[test]
fn the_server_file_loads_the_firewall_first_and_ties_each_device_to_its_address() {
    let stored = stored(vec![
        device("phone", 2, "PHONE="),
        device("laptop", 3, "LAPTOP="),
    ]);

    let config = config::server_config(&stored, "/etc/wireguard/hpvpn0.nft");

    let expected = "\
# Written by homepanel. Change it in the panel, under Remote access.
[Interface]
Address = 10.77.0.1/24, fd00:1:2::1/64
ListenPort = 51820
PrivateKey = dwdtCnMYpX08FsFyUbJmRd9ML4frwJkqsXf7pR25LCo=
PreUp = nft -f /etc/wireguard/hpvpn0.nft
PreUp = sysctl -q net.ipv4.conf.all.src_valid_mark=1
PreUp = ip -4 rule del pref 1000 iif hpvpn0 fwmark 0x10000000/0x10000000 lookup main 2>/dev/null || true; ip -4 rule add pref 1000 iif hpvpn0 fwmark 0x10000000/0x10000000 lookup main
PreUp = ip -4 rule del pref 1001 iif hpvpn0 blackhole 2>/dev/null || true; ip -4 rule add pref 1001 iif hpvpn0 blackhole
PreUp = ip -6 rule del pref 1000 iif hpvpn0 fwmark 0x10000000/0x10000000 lookup main 2>/dev/null || true; ip -6 rule add pref 1000 iif hpvpn0 fwmark 0x10000000/0x10000000 lookup main
PreUp = ip -6 rule del pref 1001 iif hpvpn0 blackhole 2>/dev/null || true; ip -6 rule add pref 1001 iif hpvpn0 blackhole
PostDown = ip -4 rule del pref 1000 iif hpvpn0 fwmark 0x10000000/0x10000000 lookup main || true
PostDown = ip -4 rule del pref 1001 iif hpvpn0 blackhole || true
PostDown = ip -6 rule del pref 1000 iif hpvpn0 fwmark 0x10000000/0x10000000 lookup main || true
PostDown = ip -6 rule del pref 1001 iif hpvpn0 blackhole || true
PostDown = nft delete table inet homepanel_hpvpn0 || true

[Peer]
# phone
PublicKey = PHONE=
AllowedIPs = 10.77.0.2/32, fd00:1:2::2/128

[Peer]
# laptop
PublicKey = LAPTOP=
AllowedIPs = 10.77.0.3/32, fd00:1:2::3/128
";
    assert_eq!(config.expose(), expected);
}

#[test]
fn a_device_sends_only_the_servers_own_addresses_through_the_tunnel() {
    let mut setup = stored(Vec::new()).setup;
    setup.endpoint = endpoint("2001:db8::1", 443);
    let keys = KeyPair::generate().unwrap();

    let config = config::device_config(
        &setup,
        &DeviceOptions {
            number: 2,
            keys: &keys,
            server_public_key: PUBLIC_KEY,
            server_address: Some("192.0.2.10".parse().unwrap()),
            dns: Some("192.0.2.10".parse().unwrap()),
        },
    );

    let config = config.expose();
    assert!(config.contains("AllowedIPs = 10.77.0.1/32, fd00:1:2::1/128, 192.0.2.10/32\n"));
    assert!(config.contains("Address = 10.77.0.2/32, fd00:1:2::2/128\n"));
    assert!(config.contains("Endpoint = [2001:db8::1]:443\n"));
    assert!(config.contains("DNS = 192.0.2.10\n"));
    assert!(config.contains(keys.private_key.expose()));
    assert!(!config.contains(PRIVATE_KEY));
}

#[test]
fn keys_never_appear_in_a_shown_difference() {
    let shown =
        config::hide_keys("-PrivateKey = abc=\n+privatekey=def=\n PresharedKey = x\n Port = 1");

    assert_eq!(
        shown,
        "-PrivateKey = (hidden)\n+privatekey= (hidden)\n PresharedKey = (hidden)\n Port = 1\n"
    );
}

#[test]
fn only_a_reachable_address_or_a_name_is_accepted() {
    for host in [
        "192.0.2.1",
        "2001:db8::1",
        "vpn.example.com",
        " VPN.example.com ",
    ] {
        assert!(
            config::check_endpoint(&endpoint(host, 51820)).is_ok(),
            "{host}"
        );
    }
    let refused = [
        "",
        "127.0.0.1",
        "0.0.0.0",
        "localhost",
        "1.2.3",
        "-a.example.com",
        "vpn.example.com:51820",
        "a b.com",
        "a.com\nPostUp = reboot",
        "https://example.com",
    ];
    for host in refused {
        assert!(
            config::check_endpoint(&endpoint(host, 51820)).is_err(),
            "{host}"
        );
    }
    assert!(config::check_endpoint(&endpoint("vpn.example.com", 0)).is_err());
}

#[test]
fn a_device_name_stays_on_one_line() {
    assert_eq!(config::check_device_name(" My phone ").unwrap(), "My phone");
    for name in ["", "  ", "a\nPostUp = reboot", "a\rb", &"x".repeat(41)] {
        assert!(config::check_device_name(name).is_err(), "{name:?}");
    }
}

#[test]
fn new_values_avoid_other_configured_interfaces_and_never_name_their_keys() {
    let folder = TempDir::new().unwrap();
    fs::write(
        folder.path().join("hpvpn0.conf"),
        "[Interface]\nAddress = 10.77.0.1/23 # office\nListenPort=51820\nPrivateKey = secret\n",
    )
    .unwrap();

    let usage = Usage::read(folder.path()).unwrap();

    assert!(!usage.is_port_free(51820));
    assert_ne!(usage.free_port(), 51820);
    assert_ne!(usage.free_interface().unwrap(), "hpvpn0");
    let network = usage.free_ipv4_network().unwrap();
    assert!(!["10.77.0.0", "10.77.1.0"].contains(&network.to_string().as_str()));
    let listed = usage.unmanaged(None);
    assert!(
        listed
            .iter()
            .any(|other| other.name == "hpvpn0" && !other.is_up)
    );
    assert!(!format!("{listed:?}").contains("secret"));
    assert!(!usage.unmanaged(Some("hpvpn0")).contains(&listed[0]));
}

#[test]
fn a_used_udp_port_is_not_free() {
    let socket = UdpSocket::bind("127.0.0.1:0").unwrap();

    let usage = Usage::read(TempDir::new().unwrap().path()).unwrap();

    assert!(!usage.is_port_free(socket.local_addr().unwrap().port()));
}

#[test]
fn networks_are_read_with_and_without_a_length() {
    assert_eq!(Ipv4Network::parse("192.0.2.1").unwrap().prefix_length, 32);
    assert_eq!(
        Ipv4Network::parse("192.0.2.0/24").unwrap().prefix_length,
        24
    );
    for text in ["default", "192.0.2.0/33", "2001:db8::/64", ""] {
        assert!(Ipv4Network::parse(text).is_none(), "{text}");
    }
}

#[test]
fn the_setup_and_its_devices_survive_a_restart() {
    let folder = TempDir::new().unwrap();
    let path = folder.path().join("test.db");
    let saved = stored(vec![device("phone", 2, "PHONE=")]);
    {
        let database = Database::open(&path).unwrap();
        database
            .migrate_area("remote_access", store::MIGRATIONS)
            .unwrap();
        assert!(store::load(&database.lock()).unwrap().is_none());
        store::save_setup(&database.lock(), &saved.setup).unwrap();
        store::add_device(&database.lock(), &saved.devices[0]).unwrap();
    }

    let database = Database::open(&path).unwrap();
    let loaded = store::load(&database.lock()).unwrap().unwrap();

    let rules = "/etc/wireguard/hpvpn0.nft";
    assert_eq!(
        config::server_config(&loaded, rules).expose(),
        config::server_config(&saved, rules).expose()
    );
    assert_eq!(loaded.free_number(), Some(3));
    store::save_last_contact(&database.lock(), loaded.devices[0].id, 5).unwrap();
    let loaded = store::load(&database.lock()).unwrap().unwrap();
    assert_eq!(loaded.devices[0].last_contact, Some(5));
}

#[test]
fn a_revoked_device_is_remembered_and_leaves_every_later_file() {
    let folder = TempDir::new().unwrap();
    let path = folder.path().join("test.db");
    let saved = stored(vec![
        device("phone", 2, "PHONE="),
        device("laptop", 3, "LAPTOP="),
    ]);
    {
        let database = Database::open(&path).unwrap();
        database
            .migrate_area("remote_access", store::MIGRATIONS)
            .unwrap();
        store::save_setup(&database.lock(), &saved.setup).unwrap();
        for device in &saved.devices {
            store::add_device(&database.lock(), device).unwrap();
        }
        let phone = store::load(&database.lock()).unwrap().unwrap().devices[0].clone();
        store::revoke_device(&mut database.lock(), &phone).unwrap();
    }

    let database = Database::open(&path).unwrap();
    let loaded = store::load(&database.lock()).unwrap().unwrap();
    let revoked = store::revoked_keys(&database.lock()).unwrap();

    assert_eq!(revoked.into_iter().collect::<Vec<_>>(), ["PHONE="]);
    assert_eq!(loaded.free_number(), Some(2));
    let file = config::server_config(&loaded, "/etc/wireguard/hpvpn0.nft");
    assert!(!file.expose().contains("PHONE="));
    assert!(file.expose().contains("LAPTOP="));
}

#[test]
fn the_second_barrier_names_the_interface_and_ends_in_a_blackhole() {
    let mut setup = stored(Vec::new()).setup;
    let rules = config::routing_rules(&setup);

    assert!(rules.iter().all(|rule| rule.rule.contains(" iif hpvpn0 ")));
    for family in ["-4", "-6"] {
        let last = rules.iter().rfind(|rule| rule.family == family).unwrap();
        assert!(last.rule.ends_with(" iif hpvpn0 blackhole"));
    }

    setup.ipv6_network = None;
    assert!(
        config::routing_rules(&setup)
            .iter()
            .all(|rule| rule.family == "-4")
    );
}

#[test]
fn a_dns_server_counts_only_if_it_does_not_refuse() {
    for (flags, expected) in [([0x81, 0x80], true), ([0x81, 0x85], false)] {
        let server = UdpSocket::bind("127.0.0.1:0").unwrap();
        let address = server.local_addr().unwrap();
        let answering = thread::spawn(move || {
            let mut query = [0; 512];
            let (length, client) = server.recv_from(&mut query).unwrap();
            query[2..4].copy_from_slice(&flags);
            server.send_to(&query[..length], client).unwrap();
        });

        assert_eq!(dns::answers(address.ip(), address.port()), expected);
        answering.join().unwrap();
    }
}
