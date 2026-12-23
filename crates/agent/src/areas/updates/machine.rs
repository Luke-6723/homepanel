//! Everything the updates area does to the server, in one place that tests replace.

use std::{
    fs,
    path::Path,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use homepanel_protocol::areas::updates::Reboot;

use super::packages::{self, Pending};
use crate::command;

const UNIT: &str = "homepanel-update.service";
const TIMEOUT: Duration = Duration::from_secs(20);
/// Less than the web service waits for an answer.
const REFRESH_TIMEOUT: Duration = Duration::from_secs(110);
const REBOOT_REQUIRED: &str = "/run/reboot-required";
const REBOOT_PACKAGES: &str = "/run/reboot-required.pkgs";
/// These change when packages are installed or held, or the lists are downloaded.
const PACKAGE_STATE: [&str; 2] = ["/var/lib/dpkg/status", "/var/lib/apt/lists"];
/// Ubuntu touches this after every successful download of the lists.
const LISTS_STAMP: &str = "/var/lib/apt/periodic/update-success-stamp";
/// The program or the socket of any Docker, running or not.
const DOCKER: [&str; 6] = [
    "/usr/bin/docker",
    "/usr/bin/dockerd",
    "/usr/local/bin/docker",
    "/usr/local/bin/dockerd",
    "/snap/bin/docker",
    "/run/docker.sock",
];

pub trait Machine: Send + Sync {
    fn pending(&self) -> Result<Pending, String>;
    /// Differs when `pending` may have a new answer. Must be cheap.
    fn package_state(&self) -> Vec<Option<SystemTime>>;
    fn lists_downloaded_at(&self) -> Option<i64>;
    fn download_lists(&self) -> Result<(), String>;
    fn needed_reboot(&self) -> Option<Reboot>;
    /// From any source: Ubuntu, Docker's own packages, a snap or a manual installation.
    fn has_docker(&self) -> bool;
    fn start_unit(&self, script: &Path, log: &Path, arguments: &[&str]) -> Result<(), String>;
    fn is_unit_running(&self) -> Result<bool, String>;
    fn reboot(&self) -> Result<(), String>;
}

pub struct Ubuntu;

impl Machine for Ubuntu {
    fn pending(&self) -> Result<Pending, String> {
        packages::read_pending()
    }

    fn package_state(&self) -> Vec<Option<SystemTime>> {
        PACKAGE_STATE
            .iter()
            .map(|path| changed_at(Path::new(path)))
            .collect()
    }

    fn lists_downloaded_at(&self) -> Option<i64> {
        let changed_at = changed_at(Path::new(LISTS_STAMP))?;
        let seconds = changed_at.duration_since(UNIX_EPOCH).ok()?.as_secs();

        i64::try_from(seconds).ok()
    }

    /// In a unit of its own, because the agent's file mask would make the lists
    /// unreadable for other users.
    fn download_lists(&self) -> Result<(), String> {
        let arguments = [
            "--quiet",
            "--collect",
            "--wait",
            "--pipe",
            "--property=UMask=0022",
            "--setenv=LC_ALL=C.UTF-8",
            "apt-get",
            "--quiet",
            "--option=APT::Update::Error-Mode=any",
            "--option=Acquire::http::Timeout=20",
            "--option=Acquire::https::Timeout=20",
            "update",
        ];

        command::run("systemd-run", &arguments, REFRESH_TIMEOUT).map(drop)
    }

    fn needed_reboot(&self) -> Option<Reboot> {
        if !Path::new(REBOOT_REQUIRED).exists() {
            return None;
        }
        let names = fs::read_to_string(REBOOT_PACKAGES).unwrap_or_default();
        let mut packages: Vec<_> = names.lines().map(str::to_owned).collect();
        packages.sort();
        packages.dedup();

        Some(Reboot { packages })
    }

    fn has_docker(&self) -> bool {
        DOCKER.iter().any(|path| Path::new(path).exists())
    }

    /// The unit refuses to be stopped, because the tool that restarts services after an
    /// update would otherwise restart the update itself.
    fn start_unit(&self, script: &Path, log: &Path, arguments: &[&str]) -> Result<(), String> {
        let unit = format!("--unit={UNIT}");
        let output = format!("--property=StandardOutput=append:{}", log.display());
        let script = script.display().to_string();
        let mut all = vec![
            "--quiet",
            "--collect",
            &unit,
            "--description=Package installation started by homepanel",
            "--property=UMask=0022",
            "--property=RefuseManualStop=yes",
            &output,
            "/bin/sh",
            &script,
        ];
        all.extend(arguments);

        command::run("systemd-run", &all, TIMEOUT).map(drop)
    }

    fn is_unit_running(&self) -> Result<bool, String> {
        let state = command::run(
            "systemctl",
            &["show", "--property=ActiveState", "--value", UNIT],
            TIMEOUT,
        )?;

        Ok(!["inactive", "failed"].contains(&state.trim()))
    }

    fn reboot(&self) -> Result<(), String> {
        command::run("systemctl", &["reboot"], TIMEOUT).map(drop)
    }
}

fn changed_at(path: &Path) -> Option<SystemTime> {
    fs::metadata(path).ok()?.modified().ok()
}
