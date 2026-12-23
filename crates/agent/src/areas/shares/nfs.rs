use std::{
    fs,
    io::Write,
    net::{IpAddr, ToSocketAddrs},
    path::{Path, PathBuf},
    sync::{Arc, Mutex, PoisonError},
    time::Duration,
};

use homepanel_protocol::{
    AgentError,
    areas::shares::{Export, ExportClient, ExportSettings, Nfs},
};
use nix::sys::statfs::{FUSE_SUPER_MAGIC, statfs};
use sha2::{Digest, Sha256};
use tempfile::NamedTempFile;

use super::{exports, samba::check_folder, snapshots::Snapshots, tool_failed};
use crate::{
    areas::Context,
    command,
    config_writer::{ConfigTarget, ConfigWriter, FileSnapshot},
};

const TOOL: &str = "/usr/sbin/exportfs";
const UNIT: &str = "nfs-server.service";
const EXPORTS: &str = "/etc/exports";
const MORE_EXPORTS: &str = "/etc/exports.d";
/// What the server offers right now, written by `exportfs`.
const ACTIVE_EXPORTS: &str = "/var/lib/nfs/etab";
const TIMEOUT: Duration = Duration::from_secs(40);

pub struct NfsServer {
    config_writer: Arc<ConfigWriter>,
    files: Snapshots<(PathBuf, FileSnapshot)>,
}

pub fn is_installed() -> bool {
    Path::new(TOOL).exists()
}

fn invalid(message: impl Into<String>) -> AgentError {
    AgentError::InvalidInput(message.into())
}

/// `/etc/exports` first, then the files that other programs put beside it.
fn export_files() -> Vec<PathBuf> {
    let mut more: Vec<_> = fs::read_dir(MORE_EXPORTS)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            name.ends_with(".exports") && !name.starts_with('.')
        })
        .collect();
    more.sort();
    more.insert(0, PathBuf::from(EXPORTS));

    more
}

fn text_of(snapshot: &FileSnapshot) -> Result<String, AgentError> {
    let contents = snapshot.contents().unwrap_or_default();

    String::from_utf8(contents.to_vec())
        .map_err(|error| tool_failed("The exports are not UTF-8 text.", error.to_string()))
}

impl NfsServer {
    pub fn new(config_writer: Arc<ConfigWriter>) -> Self {
        Self {
            config_writer,
            files: Snapshots::new(),
        }
    }

    pub fn overview(&self) -> Result<Nfs, AgentError> {
        let mut all = Vec::new();
        let mut first_revision = None;
        for path in export_files() {
            let snapshot = FileSnapshot::read(&path)
                .map_err(|error| tool_failed("The exports cannot be read.", error.to_string()))?;
            let text = text_of(&snapshot)?;
            let file = path.display().to_string();
            let revision = self
                .files
                .remember(&file, text.as_bytes(), (path, snapshot));
            first_revision.get_or_insert_with(|| revision.clone());

            all.extend(exports::parse(&text).into_iter().map(|entry| Export {
                file: file.clone(),
                revision: revision.clone(),
                line: entry.line(),
                defaults: entry.defaults.trim_start_matches('-').to_owned(),
                settings: entry.settings,
            }));
        }

        Ok(Nfs {
            is_running: super::is_active(UNIT),
            revision: first_revision.unwrap_or_default(),
            exports: all,
        })
    }

    pub fn create(
        &self,
        context: &Context<'_>,
        revision: &str,
        settings: &ExportSettings,
    ) -> Result<(), AgentError> {
        let (_, snapshot) = self.files.find(revision)?;
        check_settings(None, settings)?;
        let settings = &with_identity(settings, is_on_fuse(&settings.path));
        let line = exports::write_entry(settings, None);
        let contents = exports::append(&text_of(&snapshot)?, &line);

        self.write(context, &snapshot, &contents, Some((&settings.path, line)))
    }

    pub fn change(
        &self,
        context: &Context<'_>,
        revision: &str,
        line: usize,
        settings: &ExportSettings,
    ) -> Result<(), AgentError> {
        let (_, snapshot) = self.files.find(revision)?;
        let text = text_of(&snapshot)?;
        let entry = find_entry(&text, line)?;
        check_settings(Some(&entry.settings), settings)?;
        let settings = &with_identity(settings, is_on_fuse(&settings.path));
        let new_line = exports::write_entry(settings, Some(&entry));
        let contents = exports::replace(&text, &entry, Some(&new_line));

        self.write(
            context,
            &snapshot,
            &contents,
            Some((&settings.path, new_line)),
        )
    }

    pub fn remove(
        &self,
        context: &Context<'_>,
        revision: &str,
        line: usize,
    ) -> Result<(), AgentError> {
        let (_, snapshot) = self.files.find(revision)?;
        let text = text_of(&snapshot)?;
        let entry = find_entry(&text, line)?;

        self.write(
            context,
            &snapshot,
            &exports::replace(&text, &entry, None),
            None,
        )
    }

    fn write(
        &self,
        context: &Context<'_>,
        snapshot: &FileSnapshot,
        contents: &str,
        expected: Option<(&str, String)>,
    ) -> Result<(), AgentError> {
        let target = ExportsFile {
            expected,
            apply_error: Mutex::new(None),
        };

        self.config_writer
            .write(context.actor, snapshot, contents.as_bytes(), &target)
    }
}

/// Whether a program provides the filesystem, as mergerfs does.
fn is_on_fuse(path: &str) -> bool {
    statfs(path).is_ok_and(|information| information.filesystem_type() == FUSE_SUPER_MAGIC)
}

/// The kernel cannot recognise such a filesystem after a restart, so NFS refuses it
/// without a number of its own. The number comes from the path, so that it never changes.
pub fn with_identity(settings: &ExportSettings, needs_identity: bool) -> ExportSettings {
    let mut settings = settings.clone();
    if !needs_identity {
        return settings;
    }

    let hash: String = Sha256::digest(&settings.path)
        .iter()
        .take(16)
        .map(|byte| format!("{byte:02x}"))
        .collect();
    let identity = format!(
        "fsid={}-{}-{}-{}-{}",
        &hash[..8],
        &hash[8..12],
        &hash[12..16],
        &hash[16..20],
        &hash[20..]
    );
    for client in &mut settings.clients {
        if client
            .options
            .split(',')
            .any(|option| option.starts_with("fsid="))
        {
            continue;
        }
        if !client.options.is_empty() {
            client.options.push(',');
        }
        client.options.push_str(&identity);
    }

    settings
}

fn find_entry(text: &str, line: usize) -> Result<exports::Entry, AgentError> {
    exports::parse(text)
        .into_iter()
        .find(|entry| entry.line() == line)
        .ok_or_else(|| AgentError::NotFound("That export is not there any more.".to_owned()))
}

/// Checks only what the user changed, so that an odd old value blocks nothing.
fn check_settings(
    current: Option<&ExportSettings>,
    wanted: &ExportSettings,
) -> Result<(), AgentError> {
    if current.is_none_or(|current| current.path != wanted.path) {
        check_folder(&wanted.path)?;
        if wanted.path.contains(char::is_control) {
            return Err(invalid("The path has a character that cannot be typed."));
        }
    }
    if wanted.clients.is_empty() {
        return Err(invalid("Say who can connect."));
    }

    for client in &wanted.clients {
        if current.is_none_or(|current| !current.clients.contains(client)) {
            check_client(client)?;
        }
    }

    Ok(())
}

pub fn check_client(client: &ExportClient) -> Result<(), AgentError> {
    let host = &client.host;
    let has_bad_character = |text: &str| {
        text.contains(|character: char| {
            character.is_whitespace() || character.is_control() || "()\"#\\".contains(character)
        })
    };
    if host.is_empty() || host.starts_with('-') || has_bad_character(host) {
        return Err(invalid(
            "Give an address, a network such as 192.0.2.0/24, a name, or * for everybody.",
        ));
    }
    if has_bad_character(&client.options) {
        return Err(invalid("Separate the options with commas, without spaces."));
    }
    let has_access = client
        .options
        .split(',')
        .any(|option| ["rw", "ro"].contains(&option));
    if has_access {
        return Err(invalid("Choose the access instead of the option rw or ro."));
    }

    let is_pattern = host.contains(['*', '?', '/', '[', '@']);
    if is_pattern || host.parse::<IpAddr>().is_ok() {
        return Ok(());
    }
    // `exportfs` only prints a warning about this and then exports nothing.
    if (host.as_str(), 0).to_socket_addrs().is_err() {
        return Err(invalid(format!("The name {host} cannot be found.")));
    }

    Ok(())
}

struct ExportsFile<'a> {
    /// The path and the line of the export that must be active afterwards.
    expected: Option<(&'a str, String)>,
    apply_error: Mutex<Option<String>>,
}

impl ConfigTarget for ExportsFile<'_> {
    /// Checks only the changed line, or one bad export would block repairing another.
    fn validate(&self, _candidate: &Path) -> Result<(), String> {
        let Some((_, line)) = &self.expected else {
            return Ok(());
        };
        let mut file = NamedTempFile::new_in("/run").map_err(|error| error.to_string())?;
        writeln!(file, "{line}").map_err(|error| error.to_string())?;

        try_exports(file.path())
    }

    /// `exportfs` also fails because of another export, for example when its disk is
    /// missing. Whether this export works is decided by the health check.
    fn apply(&self) -> Result<(), String> {
        let error = run_in_unit(&[], TOOL).err();
        *self
            .apply_error
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = error;

        Ok(())
    }

    fn check_health(&self) -> Result<(), String> {
        let Some((path, _)) = &self.expected else {
            return Ok(());
        };
        let active = fs::read_to_string(ACTIVE_EXPORTS).map_err(|error| error.to_string())?;
        if exports::parse(&active)
            .iter()
            .any(|entry| entry.settings.path == *path)
        {
            return Ok(());
        }

        let error = self
            .apply_error
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        Err(error.unwrap_or_else(|| format!("The server does not offer {path}.")))
    }
}

/// Lets the real tool and the kernel judge an exports file, without any effect on the
/// server: the file, the list of active exports and the network are private to the unit.
fn try_exports(file: &Path) -> Result<(), String> {
    let as_exports = format!("--property=BindReadOnlyPaths={}:{EXPORTS}", file.display());
    let mut properties = vec![
        "--property=PrivateNetwork=yes",
        "--property=PrivateMounts=yes",
        "--property=TemporaryFileSystem=/var/lib/nfs",
        &as_exports,
    ];
    let hidden = format!("--property=TemporaryFileSystem={MORE_EXPORTS}");
    if Path::new(MORE_EXPORTS).exists() {
        properties.push(&hidden);
    }

    run_in_unit(&properties, TOOL)
}

/// The agent's own sandbox cannot write to the kernel's list of exports.
fn run_in_unit(properties: &[&str], tool: &str) -> Result<(), String> {
    let mut arguments = vec![
        "--quiet",
        "--collect",
        "--wait",
        "--pipe",
        "--property=UMask=0022",
    ];
    arguments.extend(properties);
    arguments.extend([tool, "-ra"]);

    command::run("systemd-run", &arguments, TIMEOUT).map(drop)
}
