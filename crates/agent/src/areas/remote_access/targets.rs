//! Applies homepanel's files and checks the result.

use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
    time::Duration,
};

use crate::{
    areas::remote_access::config::{firewall_table, hide_keys},
    command,
    config_writer::ConfigTarget,
};

const SECRET_MODE: u32 = 0o600;
const TIMEOUT: Duration = Duration::from_secs(45);
const JOURNAL_LINES: &str = "8";

pub fn run(program: &str, arguments: &[&str]) -> Result<String, String> {
    command::run(program, arguments, TIMEOUT)
}

fn to_text(path: &Path) -> Result<&str, String> {
    path.to_str()
        .ok_or_else(|| "The path is not readable text.".to_owned())
}

/// The firewall rules of one interface.
pub struct FirewallTarget<'a> {
    pub interface: &'a str,
    pub path: PathBuf,
}

impl FirewallTarget<'_> {
    pub fn is_loaded(&self) -> bool {
        let table = firewall_table(self.interface);
        let Ok(rules) = run("nft", &["list", "table", "inet", &table]) else {
            return false;
        };

        // Without the mark, the routing rules would also stop published ports.
        rules.contains("meta mark set")
            && ["iifname", "oifname"].iter().all(|direction| {
                let rule = format!("{direction} \"{}\" drop", self.interface);
                rules.lines().any(|line| line.trim() == rule)
            })
    }
}

impl ConfigTarget for FirewallTarget<'_> {
    fn validate(&self, candidate: &Path) -> Result<(), String> {
        run("nft", &["--check", "--file", to_text(candidate)?]).map(drop)
    }

    fn apply(&self) -> Result<(), String> {
        if self.path.exists() {
            return run("nft", &["--file", to_text(&self.path)?]).map(drop);
        }

        // The file is gone after a first setup that failed. The table may not be there.
        let _ = run(
            "nft",
            &["delete", "table", "inet", &firewall_table(self.interface)],
        );
        Ok(())
    }

    fn check_health(&self) -> Result<(), String> {
        if !self.path.exists() || self.is_loaded() {
            return Ok(());
        }

        Err("The firewall rules are not active.".to_owned())
    }

    fn mode(&self) -> Option<u32> {
        Some(SECRET_MODE)
    }
}

/// The interface itself, run by the `wg-quick` unit that comes with WireGuard.
pub struct InterfaceTarget<'a> {
    pub interface: &'a str,
    pub path: PathBuf,
    pub is_enabled: bool,
}

pub fn unit_name(interface: &str) -> String {
    format!("wg-quick@{interface}.service")
}

/// For example `active`, `activating` or `failed`.
pub fn unit_state(interface: &str) -> Result<String, String> {
    let unit = unit_name(interface);
    let state = run(
        "systemctl",
        &["show", "--property=ActiveState", "--value", &unit],
    )?;

    Ok(state.trim().to_owned())
}

impl InterfaceTarget<'_> {
    pub fn is_up(&self) -> bool {
        run("wg", &["show", self.interface, "listen-port"]).is_ok()
    }

    /// Also starts at boot from now on.
    fn start(&self) -> Result<(), String> {
        let unit = unit_name(self.interface);
        // Only clears the count of failed starts, and fails when there is none.
        let _ = run("systemctl", &["reset-failed", &unit]);
        run("systemctl", &["enable", "--quiet", &unit])?;

        run("systemctl", &["restart", &unit])
            .map(drop)
            .map_err(|error| describe_failure(&unit, &error))
    }

    pub fn stop(&self) -> Result<(), String> {
        let unit = unit_name(self.interface);

        run("systemctl", &["disable", "--quiet", "--now", &unit]).map(drop)
    }
}

/// `wg-quick` explains itself in the journal, not to `systemctl`.
fn describe_failure(unit: &str, error: &str) -> String {
    let journal = run(
        "journalctl",
        &[
            "--unit",
            unit,
            "--lines",
            JOURNAL_LINES,
            "--output=cat",
            "--no-pager",
        ],
    );

    hide_keys(&format!("{error}\n{}", journal.unwrap_or_default()))
}

impl ConfigTarget for InterfaceTarget<'_> {
    /// WireGuard cannot check a file without using it. homepanel makes the whole file
    /// from checked values, and a refusal while applying puts the original back.
    fn validate(&self, _candidate: &Path) -> Result<(), String> {
        Ok(())
    }

    fn apply(&self) -> Result<(), String> {
        if !self.path.exists() {
            return self.stop();
        }
        if !self.is_enabled {
            return Ok(());
        }
        if !self.is_up() {
            return self.start();
        }

        // Keeps the connections of the other devices.
        let unit = unit_name(self.interface);
        run("systemctl", &["reload", &unit])
            .map(drop)
            .map_err(|error| describe_failure(&unit, &error))
    }

    /// Compares the running interface with the file, which may be the original again.
    fn check_health(&self) -> Result<(), String> {
        if !self.path.exists() || !self.is_enabled {
            return Ok(());
        }
        let config = fs::read_to_string(&self.path).map_err(|error| error.to_string())?;
        let port = run("wg", &["show", self.interface, "listen-port"])?;
        let peers = run("wg", &["show", self.interface, "peers"])?;

        if values_of(&config, "ListenPort") != BTreeSet::from([port.trim()]) {
            return Err("WireGuard does not listen on the chosen port.".to_owned());
        }
        if values_of(&config, "PublicKey") != peers.lines().collect() {
            return Err("WireGuard does not use the chosen list of devices.".to_owned());
        }

        Ok(())
    }

    fn mode(&self) -> Option<u32> {
        Some(SECRET_MODE)
    }
}

fn values_of<'a>(config: &'a str, name: &str) -> BTreeSet<&'a str> {
    config
        .lines()
        .filter_map(|line| line.split_once(" = "))
        .filter(|(found, _)| *found == name)
        .map(|(_, value)| value)
        .collect()
}

/// The list of networks that nginx lets in.
pub struct ProxyTarget {
    pub path: PathBuf,
}

impl ProxyTarget {
    /// Whether nginx reads the file. `nginx -T` names every file that it reads.
    pub fn is_included(&self) -> bool {
        let Ok(config) = run("nginx", &["-T", "-q"]) else {
            return false;
        };
        let heading = format!("# configuration file {}:", self.path.display());

        config.lines().any(|line| line == heading)
    }
}

impl ConfigTarget for ProxyTarget {
    fn validate(&self, _candidate: &Path) -> Result<(), String> {
        Ok(())
    }

    fn apply(&self) -> Result<(), String> {
        run("nginx", &["-t", "-q"])?;
        if !self.is_included() {
            return Ok(());
        }

        run("systemctl", &["reload", "nginx.service"]).map(drop)
    }

    fn check_health(&self) -> Result<(), String> {
        Ok(())
    }
}
