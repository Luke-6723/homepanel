//! Everything the NFS area does to the server, in one place that tests replace.

use std::{
    fs, io,
    path::{Path, PathBuf},
    time::Duration,
};

use tempfile::TempDir;

use crate::command;

pub const TOOL: &str = "/usr/sbin/exportfs";
const EXPORTS: &str = "/etc/exports";
const MORE_EXPORTS: &str = "/etc/exports.d";
const TOOL_STATE: &str = "/var/lib/nfs";
/// What the server offers, written by `exportfs` in its state folder.
const ACTIVE_EXPORTS: &str = "etab";
const TIMEOUT: Duration = Duration::from_secs(40);
/// Shorter than `TIMEOUT`, so that no unit works on after homepanel gave up on it.
const UNIT_TIME_LIMIT: &str = "--property=RuntimeMaxSec=30";

/// What the tool would make of some exports.
#[derive(Default)]
pub struct Rehearsal {
    /// In the format of `ExportTool::active`. Can have entries despite an error.
    pub offered: String,
    pub error: Option<String>,
}

pub trait ExportTool: Send + Sync {
    /// Lets the real tool and the kernel judge exports without any effect on the server.
    /// `hosts` has the addresses of the names, because the unit has no network.
    fn rehearse(&self, exports: &str, hosts: &str) -> Rehearsal;
    /// Makes the server follow its files. An error can be about any one export.
    fn reload(&self) -> Result<(), String>;
    /// Makes the kernel forget who had access, so that it asks again.
    fn flush(&self) -> Result<(), String>;
    /// What the server offers right now, in the format of `/etc/exports`.
    fn active(&self) -> Result<String, String>;
}

/// The files that say what to offer.
pub struct ExportFiles {
    pub main: PathBuf,
    /// A folder where other programs put theirs.
    pub more: PathBuf,
}

impl Default for ExportFiles {
    fn default() -> Self {
        Self {
            main: EXPORTS.into(),
            more: MORE_EXPORTS.into(),
        }
    }
}

pub struct Exportfs;

impl ExportTool for Exportfs {
    fn rehearse(&self, exports: &str, hosts: &str) -> Rehearsal {
        rehearse(exports, hosts).unwrap_or_else(|error| Rehearsal {
            offered: String::new(),
            error: Some(error.to_string()),
        })
    }

    fn reload(&self) -> Result<(), String> {
        run_in_unit(&[], "-ra")
    }

    fn flush(&self) -> Result<(), String> {
        run_in_unit(&[], "-f")
    }

    fn active(&self) -> Result<String, String> {
        let file = Path::new(TOOL_STATE).join(ACTIVE_EXPORTS);

        fs::read_to_string(&file).map_err(|error| format!("{}: {error}", file.display()))
    }
}

/// The files, the state of the tool and the network are private to the unit.
fn rehearse(exports: &str, hosts: &str) -> io::Result<Rehearsal> {
    let folder = TempDir::new_in("/run")?;
    let exports_file = folder.path().join("exports");
    let hosts_file = folder.path().join("hosts");
    let state = folder.path().join("state");
    fs::write(&exports_file, exports)?;
    fs::write(&hosts_file, hosts)?;
    fs::create_dir(&state)?;

    let as_exports = read_only(&exports_file, EXPORTS);
    let as_hosts = read_only(&hosts_file, "/etc/hosts");
    let as_state = format!("--property=BindPaths={}:{TOOL_STATE}", state.display());
    let hidden = format!("--property=TemporaryFileSystem={MORE_EXPORTS}");
    let mut properties = vec![
        "--property=PrivateNetwork=yes",
        "--property=PrivateMounts=yes",
        &as_exports,
        &as_hosts,
        &as_state,
    ];
    if Path::new(MORE_EXPORTS).exists() {
        properties.push(&hidden);
    }
    let error = run_in_unit(&properties, "-ra").err();

    Ok(Rehearsal {
        offered: fs::read_to_string(state.join(ACTIVE_EXPORTS)).unwrap_or_default(),
        error,
    })
}

fn read_only(file: &Path, place: &str) -> String {
    format!("--property=BindReadOnlyPaths={}:{place}", file.display())
}

/// The agent's own sandbox cannot write to the kernel's list of exports.
fn run_in_unit(properties: &[&str], action: &str) -> Result<(), String> {
    let mut arguments = vec![
        "--quiet",
        "--collect",
        "--wait",
        "--pipe",
        "--property=UMask=0022",
        UNIT_TIME_LIMIT,
    ];
    arguments.extend(properties);
    arguments.extend([TOOL, action]);

    command::run("systemd-run", &arguments, TIMEOUT).map(drop)
}
