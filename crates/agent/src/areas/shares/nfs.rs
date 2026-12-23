use std::{
    fs,
    net::{IpAddr, ToSocketAddrs},
    path::{Path, PathBuf},
    sync::{Arc, Mutex, PoisonError},
};

use homepanel_protocol::{
    AgentError,
    areas::shares::{Export, ExportClient, ExportSettings, Nfs},
};
use nix::sys::statfs::{FUSE_SUPER_MAGIC, statfs};
use sha2::{Digest, Sha256};

use super::{
    exportfs::{ExportFiles, ExportTool, Exportfs, TOOL},
    exports, offers,
    samba::check_folder,
    snapshots::Snapshots,
    tool_failed,
};
use crate::{
    areas::Context,
    config_writer::{ConfigTarget, ConfigWriter, FileSnapshot},
};

const UNIT: &str = "nfs-server.service";

pub struct NfsServer {
    config_writer: Arc<ConfigWriter>,
    files: ExportFiles,
    tool: Arc<dyn ExportTool>,
    seen: Snapshots<(PathBuf, FileSnapshot)>,
}

pub fn is_installed() -> bool {
    Path::new(TOOL).exists()
}

fn invalid(message: impl Into<String>) -> AgentError {
    AgentError::InvalidInput(message.into())
}

fn text_of(snapshot: &FileSnapshot) -> Result<String, AgentError> {
    let contents = snapshot.contents().unwrap_or_default();

    String::from_utf8(contents.to_vec())
        .map_err(|error| tool_failed("The exports are not UTF-8 text.", error.to_string()))
}

impl NfsServer {
    pub fn new(config_writer: Arc<ConfigWriter>) -> Self {
        Self::on(config_writer, ExportFiles::default(), Arc::new(Exportfs))
    }

    pub fn on(
        config_writer: Arc<ConfigWriter>,
        files: ExportFiles,
        tool: Arc<dyn ExportTool>,
    ) -> Self {
        Self {
            config_writer,
            files,
            tool,
            seen: Snapshots::new(),
        }
    }

    /// The main file first, then the ones that other programs put beside it.
    fn export_files(&self) -> Vec<PathBuf> {
        let mut more: Vec<_> = fs::read_dir(&self.files.more)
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
        more.insert(0, self.files.main.clone());

        more
    }

    /// The empty line ends a file whose last line goes on in the next one.
    fn all_exports(&self) -> Result<String, String> {
        let mut all = String::new();
        for path in self.export_files() {
            let snapshot = FileSnapshot::read(&path).map_err(|error| error.to_string())?;
            let contents = snapshot.contents().unwrap_or_default();
            all.push_str(&String::from_utf8_lossy(contents));
            all.push_str("\n\n");
        }

        Ok(all)
    }

    pub fn overview(&self) -> Result<Nfs, AgentError> {
        let mut all = Vec::new();
        let mut first_revision = None;
        for path in self.export_files() {
            let snapshot = FileSnapshot::read(&path)
                .map_err(|error| tool_failed("The exports cannot be read.", error.to_string()))?;
            let text = text_of(&snapshot)?;
            let file = path.display().to_string();
            let revision = self.seen.remember(&file, text.as_bytes(), (path, snapshot));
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
        let (_, snapshot) = self.seen.find(revision)?;
        check_settings(None, settings)?;
        let settings = &with_identity(settings, is_on_fuse(&settings.path));
        let line = exports::write_entry(settings, None);
        let contents = exports::append(&text_of(&snapshot)?, &line);

        self.write(context, &snapshot, &contents, Some(line), &[&settings.path])
    }

    pub fn change(
        &self,
        context: &Context<'_>,
        revision: &str,
        line: usize,
        settings: &ExportSettings,
    ) -> Result<(), AgentError> {
        let (_, snapshot) = self.seen.find(revision)?;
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
            Some(new_line),
            &[&entry.settings.path, &settings.path],
        )
    }

    pub fn remove(
        &self,
        context: &Context<'_>,
        revision: &str,
        line: usize,
    ) -> Result<(), AgentError> {
        let (_, snapshot) = self.seen.find(revision)?;
        let text = text_of(&snapshot)?;
        let entry = find_entry(&text, line)?;

        self.write(
            context,
            &snapshot,
            &exports::replace(&text, &entry, None),
            None,
            &[&entry.settings.path],
        )
    }

    fn write(
        &self,
        context: &Context<'_>,
        snapshot: &FileSnapshot,
        contents: &str,
        new_line: Option<String>,
        paths: &[&str],
    ) -> Result<(), AgentError> {
        let target = ExportsFile {
            server: self,
            new_line,
            paths: paths.iter().flat_map(|path| with_real_path(path)).collect(),
            reload_error: Mutex::new(None),
        };

        self.config_writer
            .write(context.actor, snapshot, contents.as_bytes(), &target)
    }
}

/// `exportfs` follows links, so the server can know a folder by another path.
fn with_real_path(path: &str) -> Vec<PathBuf> {
    let mut paths = vec![PathBuf::from(path)];
    paths.extend(fs::canonicalize(path));

    paths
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

    if !offers::is_single_host(host) || host.parse::<IpAddr>().is_ok() {
        return Ok(());
    }
    // `exportfs` only prints a warning about this and then exports nothing.
    if (host.as_str(), 0).to_socket_addrs().is_err() {
        return Err(invalid(format!("The name {host} cannot be found.")));
    }

    Ok(())
}

struct ExportsFile<'a> {
    server: &'a NfsServer,
    /// Missing when the export is removed.
    new_line: Option<String>,
    /// The folders whose access changes, by every path they have.
    paths: Vec<PathBuf>,
    reload_error: Mutex<Option<String>>,
}

impl ConfigTarget for ExportsFile<'_> {
    /// Checks only the changed line, or one bad export would block repairing another.
    fn validate(&self, _candidate: &Path) -> Result<(), String> {
        let Some(line) = &self.new_line else {
            return Ok(());
        };
        let exports = format!("{line}\n");
        let hosts = offers::hosts_of(&exports);

        self.server
            .tool
            .rehearse(&exports, &hosts)
            .error
            .map_or(Ok(()), Err)
    }

    /// `exportfs` also fails because of another export, for example when its disk is
    /// missing. Whether this export is right is decided by the health check.
    fn apply(&self) -> Result<(), String> {
        let error = self.server.tool.reload().err();
        self.reload_error
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone_from(&error);
        let Some(error) = error else {
            return Ok(());
        };

        // The tool may have stopped before it told the kernel.
        self.server
            .tool
            .flush()
            .map_err(|flush_error| format!("{error}\n{flush_error}"))
    }

    /// Reads the files again, so that this also fits the original after a failure.
    fn check_health(&self) -> Result<(), String> {
        let exports = self.server.all_exports()?;
        let wanted = self
            .server
            .tool
            .rehearse(&exports, &offers::hosts_of(&exports));
        let active = self.server.tool.active()?;

        let mut outcome = offers::compare(&self.paths, &wanted.offered, &active);
        let is_missing =
            offers::has_any(&self.paths, &exports) && !offers::has_any(&self.paths, &active);
        if outcome.is_ok() && is_missing {
            outcome = Err("The server does not offer this folder.".to_owned());
        }

        outcome.map_err(|difference| {
            let reload_error = self
                .reload_error
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .take();
            match reload_error.or(wanted.error) {
                Some(error) => format!("{difference}\n{error}"),
                None => difference,
            }
        })
    }
}
