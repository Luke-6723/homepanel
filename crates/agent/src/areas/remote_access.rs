//! One WireGuard interface that belongs to homepanel. Other interfaces are only listed.

pub mod config;
pub mod dns;
mod events;
pub mod keys;
pub mod network;
pub mod proxy;
pub mod store;
mod targets;

use std::{
    collections::HashMap,
    fs,
    net::{IpAddr, Ipv4Addr},
    path::{Path, PathBuf},
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    time::Duration,
};

use homepanel_protocol::{
    AgentError, ChangeStep, Problem, ProblemKind, Severity,
    areas::remote_access::{
        Device, DeviceConfig, InterfaceState, NewDevice, Overview, ProxyAccess, PublicEndpoint,
        Request, Response, Setup as SetupView, StreamRequest,
    },
};
use tokio::time;

use self::{
    config::{DeviceOptions, RoutingRule, invalid},
    keys::KeyPair,
    network::Usage,
    store::{SERVER_NUMBER, Setup, Stored, StoredDevice},
    targets::{FirewallTarget, InterfaceTarget, ProxyTarget, unit_state},
};
use super::{Context, Dependencies};
use crate::{
    command,
    config_writer::{ConfigTarget, ConfigWriter, FileSnapshot, difference},
    database::Database,
    problems::ProblemBoard,
    service::unix_time,
    stream::{StreamChannel, StreamError},
};

const AREA: &str = "remote_access";
const CONFIG_DIRECTORY: &str = "/etc/wireguard";
const PROXY_FILE: &str = "/etc/homepanel/nginx/remote-access.conf";
const UFW_SETTINGS: &str = "/etc/ufw/ufw.conf";
const SOFTWARE: [&str; 3] = ["/usr/bin/wg", "/usr/bin/wg-quick", "/usr/sbin/nft"];
const CHECK_INTERVAL: Duration = Duration::from_secs(60);
/// WireGuard renews a connection that is in use every two minutes.
const CONNECTED_SECONDS: i64 = 180;
const ADDRESS_SERVICE: &str = "https://api.ipify.org";
const ADDRESS_TIMEOUT: Duration = Duration::from_secs(20);

pub struct RemoteAccess {
    database: Arc<Database>,
    config_writer: Arc<ConfigWriter>,
    problems: Arc<ProblemBoard>,
    changing: Mutex<()>,
}

impl RemoteAccess {
    pub fn new(dependencies: &Dependencies) -> Self {
        if let Err(error) = dependencies.database.migrate_area(AREA, store::MIGRATIONS) {
            tracing::error!("could not prepare the remote access tables: {error}");
        }

        Self {
            database: Arc::clone(&dependencies.database),
            config_writer: Arc::clone(&dependencies.config_writer),
            problems: Arc::clone(&dependencies.problems),
            changing: Mutex::new(()),
        }
    }

    /// Starts background work. Called once, inside the async runtime.
    pub fn start(self: &Arc<Self>) {
        let remote_access = Arc::clone(self);

        tokio::spawn(async move {
            let changed = events::watch().unwrap_or_else(|error| {
                tracing::error!("changes to the remote access interface go unseen: {error}");
                Arc::default()
            });
            let mut interval = time::interval(CHECK_INTERVAL);
            interval.set_missed_tick_behavior(time::MissedTickBehavior::Delay);
            loop {
                let work = tokio::select! {
                    biased;
                    () = changed.notified() => Self::guard,
                    _ = interval.tick() => Self::check,
                };
                let remote_access = Arc::clone(&remote_access);
                let check = tokio::task::spawn_blocking(move || work(&remote_access));
                match check.await {
                    Ok(Ok(())) => {}
                    Ok(Err(error)) => tracing::error!("remote access check failed: {error:?}"),
                    Err(error) => tracing::error!("remote access check stopped: {error}"),
                }
            }
        });
    }

    /// Runs on a thread that may block.
    pub fn handle(&self, context: &Context<'_>, request: Request) -> Result<Response, AgentError> {
        let done = |()| Response::Done;

        match request {
            Request::Overview => self
                .overview()
                .map(|overview| Response::Overview(Box::new(overview))),
            Request::FindPublicAddress => find_public_address().map(Response::PublicAddress),
            Request::SetUp(endpoint) => {
                let outcome = self.set_up(context, &endpoint);
                context.record("set up remote access", &outcome);
                outcome.map(done)
            }
            Request::ChangeEndpoint(endpoint) => {
                let outcome = self.change_endpoint(context, &endpoint);
                context.record("change the address or port of remote access", &outcome);
                outcome.map(done)
            }
            Request::SetEnabled(is_enabled) => {
                let outcome = self.set_enabled(is_enabled);
                let mut phrase = "turn off remote access";
                if is_enabled {
                    phrase = "turn on remote access";
                }
                context.record(phrase, &outcome);
                outcome.map(done)
            }
            Request::Repair => {
                let outcome = self.repair(context);
                context.record("put remote access back", &outcome);
                outcome.map(done)
            }
            Request::AddDevice(device) => {
                let name = config::check_device_name(&device.name)?;
                let outcome = self.add_device(context, &name, &device);
                context.record(&format!("add the device {name}"), &outcome);
                outcome.map(Response::DeviceConfig)
            }
            Request::RevokeDevice { id } => {
                let _guard = self.lock_changes();
                let stored = self.load_set_up()?;
                let device = find_device(&stored, id)?;
                self.revoke_device(context, &stored, device).map(done)
            }
        }
    }

    /// Dropped as soon as the browser leaves or the session ends.
    pub async fn stream(
        &self,
        _username: &str,
        request: StreamRequest,
        _channel: StreamChannel,
    ) -> Result<(), StreamError> {
        match request {}
    }

    fn lock_changes(&self) -> MutexGuard<'_, ()> {
        self.changing.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn load(&self) -> Result<Option<Stored>, AgentError> {
        Ok(store::load(&self.database.lock())?)
    }

    fn load_set_up(&self) -> Result<Stored, AgentError> {
        self.load()?
            .ok_or_else(|| AgentError::NotFound("Remote access is not set up yet.".to_owned()))
    }

    fn overview(&self) -> Result<Overview, AgentError> {
        let usage = read_usage()?;
        let stored = self.load()?;
        let own = stored.as_ref().map(|stored| stored.setup.interface.clone());
        let mut setup = None;
        if let Some(stored) = stored {
            setup = Some(self.view_setup(stored, &usage)?);
        }

        Ok(Overview {
            is_software_installed: is_software_installed(),
            server_address: usage.server_address().map(|address| address.to_string()),
            suggested_port: usage.free_port(),
            unmanaged: usage.unmanaged(own.as_deref()),
            setup,
        })
    }

    fn view_setup(&self, mut stored: Stored, usage: &Usage) -> Result<SetupView, AgentError> {
        self.update_last_contacts(&mut stored)?;
        let state = interface_state(&stored.setup, usage)?;
        let now = unix_time();
        let setup = &stored.setup;
        let devices = stored
            .devices
            .iter()
            .map(|device| Device {
                id: device.id,
                name: device.name.clone(),
                addresses: to_texts(&setup.addresses_of(device.number)),
                created_at: device.created_at,
                last_contact: device.last_contact,
                is_connected: state == InterfaceState::Up
                    && device
                        .last_contact
                        .is_some_and(|at| now - at < CONNECTED_SECONDS),
                has_old_endpoint: device.endpoint != setup.endpoint,
            })
            .collect();

        Ok(SetupView {
            interface: setup.interface.clone(),
            endpoint: setup.endpoint.clone(),
            networks: setup.networks(),
            addresses: to_texts(&setup.addresses_of(SERVER_NUMBER)),
            state,
            outside_change: outside_change(&stored)?.map(|(_, difference)| difference),
            proxy: proxy_access(setup, state, usage),
            is_ufw_enabled: is_ufw_enabled(),
            devices,
        })
    }

    /// WireGuard forgets the last contact when the interface stops, so it is kept here.
    fn update_last_contacts(&self, stored: &mut Stored) -> Result<(), AgentError> {
        let handshakes = latest_handshakes(&stored.setup.interface);

        for device in &mut stored.devices {
            let Some(at) = handshakes.get(&device.public_key).copied() else {
                continue;
            };
            if Some(at) > device.last_contact {
                store::save_last_contact(&self.database.lock(), device.id, at)?;
                device.last_contact = Some(at);
            }
        }

        Ok(())
    }

    fn set_up(&self, context: &Context<'_>, endpoint: &PublicEndpoint) -> Result<(), AgentError> {
        let endpoint = config::check_endpoint(endpoint)?;
        let _guard = self.lock_changes();
        if !is_software_installed() {
            return Err(invalid("WireGuard is not installed yet."));
        }
        if self.load()?.is_some() {
            return Err(invalid("Remote access is already set up."));
        }
        let usage = read_usage()?;
        check_port(&usage, endpoint.port)?;

        let no_room = || invalid("No free name or address range is left for a new interface.");
        let keys = KeyPair::generate().map_err(random_failed)?;
        let stored = Stored {
            setup: Setup {
                interface: usage.free_interface().ok_or_else(no_room)?,
                endpoint,
                ipv4_network: usage.free_ipv4_network().ok_or_else(no_room)?,
                ipv6_network: network::new_ipv6_network().map_err(random_failed)?,
                private_key: keys.private_key,
                is_enabled: true,
            },
            devices: Vec::new(),
        };

        if let Err(error) = self.write_files(context, &stored) {
            remove_rules(&stored.setup);
            return Err(error);
        }
        store::save_setup(&self.database.lock(), &stored.setup)?;
        self.open_proxy(context, &stored.setup);
        self.publish_state(&stored.setup)
    }

    fn change_endpoint(
        &self,
        context: &Context<'_>,
        endpoint: &PublicEndpoint,
    ) -> Result<(), AgentError> {
        let endpoint = config::check_endpoint(endpoint)?;
        let _guard = self.lock_changes();
        let mut stored = self.load_set_up()?;
        refuse_outside_change(&stored)?;
        if endpoint.port != stored.setup.endpoint.port {
            check_port(&read_usage()?, endpoint.port)?;
        }

        stored.setup.endpoint = endpoint;
        self.write_files(context, &stored)?;

        Ok(store::save_setup(&self.database.lock(), &stored.setup)?)
    }

    fn set_enabled(&self, is_enabled: bool) -> Result<(), AgentError> {
        let _guard = self.lock_changes();
        let mut stored = self.load_set_up()?;
        if is_enabled {
            refuse_outside_change(&stored)?;
        }
        self.update_last_contacts(&mut stored)?;

        stored.setup.is_enabled = is_enabled;
        let outcome = switch_interface(&stored.setup);
        if outcome.is_ok() {
            store::save_setup(&self.database.lock(), &stored.setup)?;
        }
        self.publish_state(&stored.setup)?;

        outcome
    }

    /// The user has seen what changed outside and chose homepanel's version.
    fn repair(&self, context: &Context<'_>) -> Result<(), AgentError> {
        let _guard = self.lock_changes();
        let stored = self.load_set_up()?;

        self.write_files(context, &stored)?;
        self.open_proxy(context, &stored.setup);
        if stored.setup.is_enabled {
            switch_interface(&stored.setup)?;
        }

        self.publish_state(&stored.setup)
    }

    fn add_device(
        &self,
        context: &Context<'_>,
        name: &str,
        device: &NewDevice,
    ) -> Result<DeviceConfig, AgentError> {
        let _guard = self.lock_changes();
        let mut stored = self.load_set_up()?;
        refuse_outside_change(&stored)?;
        let is_taken = |other: &StoredDevice| other.name.to_lowercase() == name.to_lowercase();
        if stored.devices.iter().any(is_taken) {
            return Err(invalid("There is already a device with this name."));
        }
        let number = stored
            .free_number()
            .ok_or_else(|| invalid("There is no room for more devices. Revoke one first."))?;

        let server_address = read_usage()?.server_address();
        let mut dns = None;
        if device.uses_server_dns {
            dns = Some(find_dns(&stored.setup, server_address)?);
        }
        let server_keys =
            KeyPair::from_private_key(&stored.setup.private_key).ok_or(AgentError::Internal)?;
        let keys = KeyPair::generate().map_err(random_failed)?;

        let new_device = StoredDevice {
            id: 0,
            name: name.to_owned(),
            public_key: keys.public_key.clone(),
            number,
            endpoint: stored.setup.endpoint.clone(),
            created_at: unix_time(),
            last_contact: None,
        };
        stored.devices.push(new_device.clone());
        stored.devices.sort_by_key(|device| device.number);
        self.write_files(context, &stored)?;
        store::add_device(&self.database.lock(), &new_device)?;

        let options = DeviceOptions {
            number,
            keys: &keys,
            server_public_key: &server_keys.public_key,
            server_address,
            dns,
        };
        Ok(DeviceConfig {
            config: config::device_config(&stored.setup, &options),
        })
    }

    fn revoke_device(
        &self,
        context: &Context<'_>,
        stored: &Stored,
        device: &StoredDevice,
    ) -> Result<(), AgentError> {
        // Saved first, so that nothing that happens from here on can let it back in.
        let saved = store::revoke_device(&mut self.database.lock(), device).map_err(|error| {
            tool_failed(
                "The revocation could not be saved, so the device can come back. Revoke it again.",
                error.to_string(),
            )
        });
        let is_saved = saved.is_ok();
        let revoked = cut_off(&stored.setup, device).and(saved);
        context.record(&format!("revoke the device {}", device.name), &revoked);
        if !is_saved {
            return revoked;
        }

        let written = self.take_out_of_file(context, stored, device);
        if written.is_ok() {
            return Ok(());
        }
        context.record(
            &format!("take the device {} out of the file", device.name),
            &written,
        );

        // Writing the file would have disconnected it too.
        revoked.and(written)
    }

    fn take_out_of_file(
        &self,
        context: &Context<'_>,
        stored: &Stored,
        device: &StoredDevice,
    ) -> Result<(), AgentError> {
        let mut remaining = stored.clone();
        remaining.devices.retain(|other| other.id != device.id);
        let written =
            refuse_outside_change(stored).and_then(|()| self.write_files(context, &remaining));

        match written {
            Err(error) if is_listed(&stored.setup, device) => {
                Err(still_listed(&stored.setup, device, error))
            }
            // Somebody already took it out, and the page shows the other changes.
            Err(AgentError::ChangedOutside { .. }) => Ok(()),
            other => other,
        }
    }

    fn write_files(&self, context: &Context<'_>, stored: &Stored) -> Result<(), AgentError> {
        let outcome = self.replace_files(context, stored);
        if outcome.is_ok() {
            return outcome;
        }

        // The old file is in use again, and it may list a device that was revoked.
        if let Err(error) = self.keep_revoked_out(&stored.setup) {
            tracing::error!("a revoked device may be connected: {error}");
        }
        outcome
    }

    fn keep_revoked_out(&self, setup: &Setup) -> Result<(), String> {
        let revoked =
            store::revoked_keys(&self.database.lock()).map_err(|error| error.to_string())?;
        if revoked.is_empty() || !interface_target(setup).is_up() {
            return Ok(());
        }

        let peers = targets::run("wg", &["show", &setup.interface, "peers"])?;
        for public_key in peers.lines().filter(|peer| revoked.contains(*peer)) {
            tracing::warn!("a revoked device was let back in, disconnecting it");
            remove_peer(setup, public_key)?;
        }

        Ok(())
    }

    /// The firewall rules come first, so that the interface never runs without them.
    fn replace_files(&self, context: &Context<'_>, stored: &Stored) -> Result<(), AgentError> {
        let setup = &stored.setup;
        let rules = config::firewall_rules(setup);
        let config = config::server_config(stored, &path_text(&rules_path(setup)));

        self.write_file(
            context,
            &rules_path(setup),
            rules.as_bytes(),
            &firewall_target(setup),
        )?;
        self.write_file(
            context,
            &config_path(setup),
            config.expose().as_bytes(),
            &interface_target(setup),
        )
        .map_err(without_keys)
    }

    fn write_file(
        &self,
        context: &Context<'_>,
        path: &Path,
        contents: &[u8],
        target: &dyn ConfigTarget,
    ) -> Result<(), AgentError> {
        let snapshot = read_snapshot(path)?;
        if snapshot.contents() == Some(contents) {
            return Ok(());
        }

        self.config_writer
            .write(context.actor, &snapshot, contents, target)
    }

    /// Remote access works without this, so a failure only shows on the page.
    fn open_proxy(&self, context: &Context<'_>, setup: &Setup) {
        if !proxy::is_nginx_running() {
            return;
        }
        let target = proxy_target();
        let rules = config::proxy_rules(setup);
        let written = target
            .path
            .parent()
            .map_or(Ok(()), fs::create_dir_all)
            .map_err(|error| tool_failed("The folder could not be made.", error.to_string()))
            .and_then(|()| self.write_file(context, &target.path, rules.as_bytes(), &target));

        if let Err(error) = written {
            tracing::warn!("nginx does not let VPN devices in: {error:?}");
        }
    }

    fn check(&self) -> Result<(), AgentError> {
        let _guard = self.lock_changes();
        let Some(mut stored) = self.load()? else {
            self.problems.publish(AREA, Vec::new());
            return Ok(());
        };

        self.update_last_contacts(&mut stored)?;
        self.publish_state(&stored.setup)
    }

    /// Runs right after the interface or its routing rules changed. A restart passes through
    /// short states that are no problem, so only `check` reports an interface that is down.
    fn guard(&self) -> Result<(), AgentError> {
        let _guard = self.lock_changes();
        let Some(stored) = self.load()? else {
            return Ok(());
        };
        if interface_target(&stored.setup).is_up() {
            self.problems.publish(AREA, self.protect(&stored.setup));
        }

        Ok(())
    }

    /// Never leaves the interface running with a revoked device, or without its rules, for
    /// example after another program cleared all of them. Returns what it could not mend.
    fn protect(&self, setup: &Setup) -> Vec<Problem> {
        let mut problems = Vec::new();

        if let Err(error) = self.keep_revoked_out(setup) {
            problems.push(problem(
                setup,
                "A revoked device may be connected",
                format!("It could not be disconnected: {error}"),
            ));
        }
        if let Err(error) = keep_firewall(setup) {
            problems.push(problem(
                setup,
                "Remote access was stopped",
                format!("Its firewall rules could not be loaded: {error}"),
            ));
            return problems;
        }
        if let Err(error) = keep_routing_rules(setup) {
            problems.push(problem(
                setup,
                "Remote access is less protected",
                format!("Only the firewall keeps devices out of the network: {error}"),
            ));
        }

        problems
    }

    fn publish_state(&self, setup: &Setup) -> Result<(), AgentError> {
        let state = interface_state(setup, &read_usage()?)?;
        let mut problems = Vec::new();

        match state {
            // Too early to say, so the last answer stands.
            InterfaceState::Starting => return Ok(()),
            InterfaceState::TurnedOff => {}
            InterfaceState::Down => problems.push(problem(
                setup,
                "Remote access is not working",
                "The WireGuard interface should be up, but it is not.".to_owned(),
            )),
            InterfaceState::Up => problems = self.protect(setup),
        }
        self.problems.publish(AREA, problems);

        Ok(())
    }
}

fn problem(setup: &Setup, title: &str, detail: String) -> Problem {
    Problem {
        kind: ProblemKind::RemoteAccess,
        subject: setup.interface.clone(),
        severity: Severity::Failed,
        title: title.to_owned(),
        detail,
    }
}

fn keep_firewall(setup: &Setup) -> Result<(), String> {
    let firewall = firewall_target(setup);
    if firewall.is_loaded() {
        return Ok(());
    }

    tracing::warn!("the firewall rules of remote access were gone, loading them again");
    let loaded = load_rules(setup);
    if loaded.is_err() {
        interface_target(setup).stop()?;
    }

    loaded
}

/// Other programs remove rules that they do not know, for example systemd-networkd when
/// it restarts. Adding one that is there changes nothing.
fn keep_routing_rules(setup: &Setup) -> Result<(), String> {
    for RoutingRule { family, rule } in config::routing_rules(setup) {
        let mut arguments = vec![family, "rule", "add"];
        arguments.extend(rule.split(' '));

        match targets::run("ip", &arguments) {
            Err(error) if !error.contains("File exists") => return Err(error),
            _ => {}
        }
    }

    Ok(())
}

/// Uses homepanel's own text, because the file may have been changed too.
fn load_rules(setup: &Setup) -> Result<(), String> {
    let mut file = tempfile::NamedTempFile::new().map_err(|error| error.to_string())?;
    let rules = config::firewall_rules(setup);
    std::io::Write::write_all(&mut file, rules.as_bytes()).map_err(|error| error.to_string())?;
    targets::run("nft", &["--file", &path_text(file.path())])?;

    if firewall_target(setup).is_loaded() {
        return Ok(());
    }
    Err("The rules are not there after loading them.".to_owned())
}

fn interface_state(setup: &Setup, usage: &Usage) -> Result<InterfaceState, AgentError> {
    if usage.has_wireguard_interface(&setup.interface) {
        return Ok(InterfaceState::Up);
    }
    if !setup.is_enabled {
        return Ok(InterfaceState::TurnedOff);
    }
    let unit = unit_state(&setup.interface)
        .map_err(|error| tool_failed("systemd did not answer.", error))?;
    if unit == "activating" {
        return Ok(InterfaceState::Starting);
    }

    Ok(InterfaceState::Down)
}

fn switch_interface(setup: &Setup) -> Result<(), AgentError> {
    let target = interface_target(setup);
    let failed = |step, message| AgentError::ChangeFailed {
        step,
        path: path_text(&target.path),
        message,
        restore_error: None,
    };

    if !setup.is_enabled {
        return target
            .stop()
            .map_err(|error| tool_failed("Remote access could not be turned off.", error));
    }
    load_rules(setup).map_err(|error| failed(ChangeStep::Apply, error))?;
    target
        .apply()
        .map_err(|error| failed(ChangeStep::Apply, error))?;

    target
        .check_health()
        .map_err(|error| failed(ChangeStep::HealthCheck, error))
}

fn cut_off(setup: &Setup, device: &StoredDevice) -> Result<(), AgentError> {
    if !interface_target(setup).is_up() {
        return Ok(());
    }

    remove_peer(setup, &device.public_key)
        .map_err(|error| tool_failed("The device could not be disconnected.", error))
}

fn remove_peer(setup: &Setup, public_key: &str) -> Result<(), String> {
    let arguments = ["set", &setup.interface, "peer", public_key, "remove"];

    targets::run("wg", &arguments).map(drop)
}

/// A file that cannot be read may still list it.
fn is_listed(setup: &Setup, device: &StoredDevice) -> bool {
    read_snapshot(&config_path(setup)).map_or(true, |snapshot| {
        let contents = snapshot.contents().unwrap_or_default();
        String::from_utf8_lossy(contents).contains(&device.public_key)
    })
}

fn still_listed(setup: &Setup, device: &StoredDevice, error: AgentError) -> AgentError {
    let detail = match error {
        AgentError::ChangedOutside { difference, .. } => difference,
        AgentError::ChangeFailed { message, .. } => message,
        AgentError::ToolFailed { detail, .. } => detail,
        other => format!("{other:?}"),
    };
    let message = format!(
        "{} is disconnected, but {} still lists it. Press Put back to take it out. Until then \
         homepanel disconnects it again each time WireGuard starts from that file.",
        device.name,
        config_path(setup).display()
    );

    tool_failed(&message, detail)
}

fn latest_handshakes(interface: &str) -> HashMap<String, i64> {
    let printed = targets::run("wg", &["show", interface, "latest-handshakes"]);

    printed
        .unwrap_or_default()
        .lines()
        .filter_map(|line| {
            let (public_key, at) = line.split_once('\t')?;
            let at: i64 = at.trim().parse().ok()?;
            (at > 0).then(|| (public_key.to_owned(), at))
        })
        .collect()
}

/// The first file that differs from homepanel's version, without any keys in the text.
fn outside_change(stored: &Stored) -> Result<Option<(String, String)>, AgentError> {
    let setup = &stored.setup;
    let rules = config::firewall_rules(setup);
    let config = config::server_config(stored, &path_text(&rules_path(setup)));
    let expected = [
        (config_path(setup), config.expose()),
        (rules_path(setup), rules.as_str()),
    ];

    for (path, contents) in expected {
        let snapshot = read_snapshot(&path)?;
        if snapshot.contents() != Some(contents.as_bytes()) {
            let changes = difference(Some(contents.as_bytes()), snapshot.contents());
            return Ok(Some((path_text(&path), config::hide_keys(&changes))));
        }
    }

    Ok(None)
}

fn refuse_outside_change(stored: &Stored) -> Result<(), AgentError> {
    match outside_change(stored)? {
        Some((path, difference)) => Err(AgentError::ChangedOutside { path, difference }),
        None => Ok(()),
    }
}

fn without_keys(error: AgentError) -> AgentError {
    match error {
        AgentError::ChangedOutside { path, difference } => AgentError::ChangedOutside {
            path,
            difference: config::hide_keys(&difference),
        },
        other => other,
    }
}

/// Undoes the first step of a setup that failed later.
fn remove_rules(setup: &Setup) {
    let target = firewall_target(setup);
    let removed = fs::remove_file(&target.path).map_err(|error| error.to_string());

    if let Err(error) = removed.and_then(|()| target.apply()) {
        tracing::warn!("could not remove the firewall rules of a failed setup: {error}");
    }
}

fn proxy_access(setup: &Setup, state: InterfaceState, usage: &Usage) -> ProxyAccess {
    if !proxy::is_nginx_running() {
        return other_proxy_access(setup, state, usage);
    }
    let target = proxy_target();
    let is_written = fs::read_to_string(&target.path)
        .is_ok_and(|contents| contents == config::proxy_rules(setup));
    if is_written && target.is_included() {
        return ProxyAccess::Open;
    }

    ProxyAccess::Closed
}

/// The server only has an address in the VPN while the interface is up.
fn other_proxy_access(setup: &Setup, state: InterfaceState, usage: &Usage) -> ProxyAccess {
    if state != InterfaceState::Up {
        return ProxyAccess::Unknown;
    }
    let vpn_address = setup.ipv4_address_of(SERVER_NUMBER);
    let server_address = usage.server_address().unwrap_or(vpn_address);

    proxy::try_as_device(vpn_address.into(), server_address.into())
}

fn find_dns(setup: &Setup, server_address: Option<Ipv4Addr>) -> Result<IpAddr, AgentError> {
    let mut addresses = setup.addresses_of(SERVER_NUMBER);
    addresses.extend(server_address.map(IpAddr::V4));

    dns::find_server(&addresses)
        .ok_or_else(|| invalid("No DNS server answers on this server. Add the device without it."))
}

fn find_public_address() -> Result<String, AgentError> {
    let failed = |detail| {
        tool_failed(
            "The public address could not be found. Enter it yourself.",
            detail,
        )
    };
    let arguments = [
        "--ipv4",
        "--fail",
        "--silent",
        "--show-error",
        "--max-time",
        "15",
        ADDRESS_SERVICE,
    ];
    let answer = command::run("curl", &arguments, ADDRESS_TIMEOUT).map_err(failed)?;
    let address: Ipv4Addr = answer
        .trim()
        .parse()
        .map_err(|_| failed(format!("{ADDRESS_SERVICE} did not answer with an address.")))?;

    Ok(address.to_string())
}

fn find_device(stored: &Stored, id: i64) -> Result<&StoredDevice, AgentError> {
    stored
        .devices
        .iter()
        .find(|device| device.id == id)
        .ok_or_else(|| AgentError::NotFound("That device is no longer there.".to_owned()))
}

fn check_port(usage: &Usage, port: u16) -> Result<(), AgentError> {
    if usage.is_port_free(port) {
        return Ok(());
    }

    Err(invalid(&format!(
        "Port {port} is already in use on this server. Choose another."
    )))
}

fn read_usage() -> Result<Usage, AgentError> {
    Usage::read(Path::new(CONFIG_DIRECTORY))
        .map_err(|error| tool_failed("The server's networks could not be read.", error))
}

fn read_snapshot(path: &Path) -> Result<FileSnapshot, AgentError> {
    FileSnapshot::read(path).map_err(|error| {
        tool_failed(
            &format!("{} could not be read.", path.display()),
            error.to_string(),
        )
    })
}

fn is_software_installed() -> bool {
    SOFTWARE.iter().all(|path| Path::new(path).exists())
}

fn is_ufw_enabled() -> bool {
    fs::read_to_string(UFW_SETTINGS)
        .is_ok_and(|settings| settings.lines().any(|line| line.trim() == "ENABLED=yes"))
}

fn config_path(setup: &Setup) -> PathBuf {
    Path::new(CONFIG_DIRECTORY).join(format!("{}.conf", setup.interface))
}

fn rules_path(setup: &Setup) -> PathBuf {
    Path::new(CONFIG_DIRECTORY).join(format!("{}.nft", setup.interface))
}

fn firewall_target(setup: &Setup) -> FirewallTarget<'_> {
    FirewallTarget {
        interface: &setup.interface,
        path: rules_path(setup),
    }
}

fn interface_target(setup: &Setup) -> InterfaceTarget<'_> {
    InterfaceTarget {
        interface: &setup.interface,
        path: config_path(setup),
        is_enabled: setup.is_enabled,
    }
}

fn proxy_target() -> ProxyTarget {
    ProxyTarget {
        path: PathBuf::from(PROXY_FILE),
    }
}

fn path_text(path: &Path) -> String {
    path.display().to_string()
}

fn to_texts(addresses: &[IpAddr]) -> Vec<String> {
    addresses.iter().map(ToString::to_string).collect()
}

fn tool_failed(message: &str, detail: String) -> AgentError {
    AgentError::ToolFailed {
        message: message.to_owned(),
        detail,
    }
}

fn random_failed(error: getrandom::Error) -> AgentError {
    tracing::error!("could not read random bytes: {error}");
    AgentError::Internal
}
