//! Compares what the NFS server offers with what its files ask for.

use std::{
    collections::HashSet,
    net::{IpAddr, ToSocketAddrs},
    path::{Path, PathBuf},
};

use super::exports::{self, Entry};

/// One folder for one client, as `exportfs` writes it, with every option spelled out.
struct Offer {
    path: String,
    host: String,
    options: String,
}

/// Whether the host is one address or name, and not everybody, a network, a pattern or
/// a group.
pub fn is_single_host(host: &str) -> bool {
    !host.is_empty() && !host.contains(['*', '?', '/', '[', '@'])
}

/// The addresses of every name in `text`, in the format of `/etc/hosts`.
pub fn hosts_of(text: &str) -> String {
    let mut hosts = "127.0.0.1 localhost\n::1 localhost\n".to_owned();
    let entries = exports::parse(text);
    let names: HashSet<_> = entries
        .iter()
        .flat_map(|entry| &entry.settings.clients)
        .map(|client| client.host.as_str())
        .filter(|host| is_single_host(host) && host.parse::<IpAddr>().is_err())
        .collect();
    for name in names {
        for address in addresses_of(name) {
            hosts.push_str(&format!("{address} {name}\n"));
        }
    }

    hosts
}

/// Both texts come from `exportfs`. Only entries for `paths` count. The error names the
/// first difference, and access that is still open comes before access that is missing.
pub fn compare(paths: &[PathBuf], wanted: &str, active: &str) -> Result<(), String> {
    let wanted = offers_for(paths, wanted);
    let active = offers_for(paths, active);

    for offer in &active {
        if wanted.iter().any(|other| is_same(offer, other)) {
            continue;
        }
        let Offer { path, host, .. } = offer;
        let is_expected = wanted
            .iter()
            .any(|other| other.path == *path && is_same_host(&other.host, host));
        if is_expected {
            return Err(format!(
                "The server still uses other options for {path} and {}.",
                name_of(host)
            ));
        }
        return Err(format!("{path} is still open to {}.", name_of(host)));
    }
    for offer in &wanted {
        if !active.iter().any(|other| is_same(offer, other)) {
            return Err(format!(
                "The server does not offer {} to {}.",
                offer.path,
                name_of(&offer.host)
            ));
        }
    }

    Ok(())
}

pub fn has_any(paths: &[PathBuf], text: &str) -> bool {
    exports::parse(text)
        .iter()
        .any(|entry| is_for(paths, entry))
}

fn is_for(paths: &[PathBuf], entry: &Entry) -> bool {
    paths
        .iter()
        .any(|path| path == Path::new(&entry.settings.path))
}

fn offers_for(paths: &[PathBuf], text: &str) -> Vec<Offer> {
    let mut offers = Vec::new();
    for entry in exports::parse(text) {
        if !is_for(paths, &entry) {
            continue;
        }
        offers.extend(entry.clients_as_written().map(|(host, options)| Offer {
            path: entry.settings.path.clone(),
            host: host.to_owned(),
            options: options.to_owned(),
        }));
    }

    offers
}

fn is_same(first: &Offer, second: &Offer) -> bool {
    first.path == second.path
        && first.options == second.options
        && is_same_host(&first.host, &second.host)
}

/// `exportfs` writes the main name of a host, which can differ from the one in the file.
fn is_same_host(first: &str, second: &str) -> bool {
    if first.eq_ignore_ascii_case(second) {
        return true;
    }
    if !is_single_host(first) || !is_single_host(second) {
        return false;
    }
    let addresses = addresses_of(first);

    addresses_of(second)
        .iter()
        .any(|address| addresses.contains(address))
}

fn addresses_of(host: &str) -> HashSet<IpAddr> {
    let addresses = (host, 0).to_socket_addrs().into_iter().flatten();

    addresses.map(|address| address.ip()).collect()
}

fn name_of(host: &str) -> &str {
    if host.is_empty() {
        return "everybody";
    }

    host
}
