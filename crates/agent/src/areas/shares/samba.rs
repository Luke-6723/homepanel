use std::{
    fs,
    path::Path,
    sync::{Arc, OnceLock},
    time::Duration,
};

use homepanel_protocol::{
    AgentError, Password,
    areas::shares::{Samba, Share, ShareSettings, ShareStore, ShareUser},
};
use nix::unistd::{Group, User};

use super::{
    registry::{Registry, RegistryTool},
    smb_conf,
    snapshots::Snapshots,
    tool_failed,
};
use crate::{
    areas::Context,
    command,
    config_writer::{ConfigTarget, ConfigWriter, FileSnapshot},
};

const CONFIG: &str = "/etc/samba/smb.conf";
const SERVER: &str = "/usr/sbin/smbd";
const UNIT: &str = "smbd.service";
const REGISTRY: &str = "registry";
const TIMEOUT: Duration = Duration::from_secs(20);
/// Sections that Samba does not treat as a normal folder.
const SPECIAL: [&str; 3] = ["homes", "printers", "print$"];
const RESERVED: [&str; 3] = ["global", "ipc$", "admin$"];
const MAX_NAME_CHARACTERS: usize = 80;
/// `smbpasswd` reads no more than this.
const MAX_PASSWORD_BYTES: usize = 127;
const PEOPLE: std::ops::RangeInclusive<u32> = 1000..=59999;

pub struct SambaServer {
    config_writer: Arc<ConfigWriter>,
    registry: Registry,
    files: Snapshots<FileSnapshot>,
    registries: Snapshots<String>,
    known_settings: OnceLock<Vec<String>>,
}

pub fn is_installed() -> bool {
    Path::new(SERVER).exists()
}

fn invalid(message: impl Into<String>) -> AgentError {
    AgentError::InvalidInput(message.into())
}

fn read_file() -> Result<(FileSnapshot, String), AgentError> {
    let snapshot = FileSnapshot::read(Path::new(CONFIG))
        .map_err(|error| tool_failed("Samba's settings cannot be read.", error.to_string()))?;
    let text = text_of(&snapshot)?;

    Ok((snapshot, text))
}

/// Text in another encoding would be damaged by an edit.
fn text_of(snapshot: &FileSnapshot) -> Result<String, AgentError> {
    let contents = snapshot.contents().unwrap_or_default();

    String::from_utf8(contents.to_vec())
        .map_err(|error| tool_failed("smb.conf is not UTF-8 text.", error.to_string()))
}

impl SambaServer {
    pub fn new(config_writer: Arc<ConfigWriter>, state_directory: &Path) -> Self {
        let backups = state_directory.join("backups").join("samba-registry");

        Self {
            config_writer,
            registry: Registry::new(Box::new(SambaTools), backups),
            files: Snapshots::new(),
            registries: Snapshots::new(),
            known_settings: OnceLock::new(),
        }
    }

    pub fn overview(&self) -> Result<Samba, AgentError> {
        let (snapshot, file) = read_file()?;
        let registry = self.list_registry()?;
        let mut shares = Vec::new();
        for (store, text) in [(ShareStore::File, &file), (ShareStore::Registry, &registry)] {
            for name in smb_conf::section_names(text) {
                shares.push(Share {
                    store,
                    is_special: is_any_of(&name, &SPECIAL),
                    settings: smb_conf::read_share(text, &name, &[&file, &registry]),
                    name,
                });
            }
        }
        shares.sort_by_key(|share| (share.is_special, share.name.to_lowercase()));

        Ok(Samba {
            is_running: super::is_active(UNIT),
            uses_registry: smb_conf::uses_registry(&file),
            file_revision: self.files.remember(CONFIG, file.as_bytes(), snapshot),
            registry_revision: self.registries.remember(
                REGISTRY,
                registry.as_bytes(),
                registry.clone(),
            ),
            shares,
            users: list_users()?,
        })
    }

    fn list_registry(&self) -> Result<String, AgentError> {
        self.registry
            .list()
            .map_err(|detail| tool_failed("The Samba registry cannot be read.", detail))
    }

    pub fn create(
        &self,
        context: &Context<'_>,
        revision: &str,
        name: &str,
        settings: &ShareSettings,
    ) -> Result<(), AgentError> {
        let seen = self.registries.find(revision)?;
        let (_, file) = read_file()?;
        check_new_name(name)?;
        if !smb_conf::uses_registry(&file) {
            return Err(invalid("Samba does not read its registry yet."));
        }
        let is_taken = [&file, &seen].iter().any(|text| has_share(text, name));
        if is_taken {
            return Err(invalid(format!("There is already a share named {name}.")));
        }
        self.check_settings(None, settings)?;

        let section = smb_conf::write_share(name, settings);
        let outcome = self.registry.change(&seen, name, Some(&section));
        context.record(&format!("create the Samba share {name}"), &outcome);

        outcome
    }

    pub fn change(
        &self,
        context: &Context<'_>,
        store: ShareStore,
        revision: &str,
        name: &str,
        settings: &ShareSettings,
    ) -> Result<(), AgentError> {
        if store == ShareStore::File {
            let snapshot = self.files.find(revision)?;
            let text = text_of(&snapshot)?;
            let changed = self.edit(&text, name, settings)?;
            return self.write_file(context, &snapshot, &changed, Some(name));
        }

        let seen = self.registries.find(revision)?;
        let changed = self.edit(&seen, name, settings)?;
        let section = smb_conf::section_text(&changed, name);
        let outcome = self.registry.change(&seen, name, section.as_deref());
        context.record(&format!("change the Samba share {name}"), &outcome);

        outcome
    }

    pub fn remove(
        &self,
        context: &Context<'_>,
        store: ShareStore,
        revision: &str,
        name: &str,
    ) -> Result<(), AgentError> {
        let outcome = self.remove_from(context, store, revision, name);
        if outcome.is_ok()
            && !name.starts_with('-')
            && let Err(error) = command::run("smbcontrol", &["smbd", "close-share", name], TIMEOUT)
        {
            // Without a running server there is nobody to disconnect.
            tracing::info!("could not disconnect the users of a removed share: {error}");
        }

        outcome
    }

    fn remove_from(
        &self,
        context: &Context<'_>,
        store: ShareStore,
        revision: &str,
        name: &str,
    ) -> Result<(), AgentError> {
        if store == ShareStore::File {
            let snapshot = self.files.find(revision)?;
            let text = text_of(&snapshot)?;
            require_share(&text, name)?;
            return self.write_file(
                context,
                &snapshot,
                &smb_conf::remove_share(&text, name),
                None,
            );
        }

        let seen = self.registries.find(revision)?;
        require_share(&seen, name)?;
        let outcome = self.registry.change(&seen, name, None);
        context.record(&format!("remove the Samba share {name}"), &outcome);

        outcome
    }

    pub fn use_registry(&self, context: &Context<'_>, revision: &str) -> Result<(), AgentError> {
        let snapshot = self.files.find(revision)?;
        let text = text_of(&snapshot)?;
        if smb_conf::uses_registry(&text) {
            return Ok(());
        }

        self.write_file(context, &snapshot, &smb_conf::with_registry(&text), None)
    }

    fn write_file(
        &self,
        context: &Context<'_>,
        snapshot: &FileSnapshot,
        contents: &str,
        expected_share: Option<&str>,
    ) -> Result<(), AgentError> {
        let target = SmbConf { expected_share };

        self.config_writer
            .write(context.actor, snapshot, contents.as_bytes(), &target)
    }

    fn edit(&self, text: &str, name: &str, wanted: &ShareSettings) -> Result<String, AgentError> {
        require_share(text, name)?;
        if is_any_of(name, &SPECIAL) {
            return Err(invalid(format!("{name} is not a normal folder share.")));
        }
        let (_, file) = read_file()?;
        let registry = self.list_registry()?;
        let defaults = [file.as_str(), registry.as_str()];
        let current = smb_conf::read_share(text, name, &defaults);
        self.check_settings(Some(&current), wanted)?;

        let changed = smb_conf::change_share(text, name, &current, wanted);
        if smb_conf::read_share(&changed, name, &defaults) != *wanted {
            return Err(invalid(
                "These settings cannot be saved, because Samba's general settings say otherwise.",
            ));
        }

        Ok(changed)
    }

    /// Checks only what the user changed, so that an odd old value blocks nothing.
    fn check_settings(
        &self,
        current: Option<&ShareSettings>,
        wanted: &ShareSettings,
    ) -> Result<(), AgentError> {
        for value in [&wanted.path, &wanted.comment, &wanted.valid_users] {
            check_value(value)?;
        }
        if current.is_none_or(|current| current.path != wanted.path) {
            check_folder(&wanted.path)?;
        }
        if current.is_none_or(|current| current.valid_users != wanted.valid_users) {
            check_users(&wanted.valid_users)?;
        }

        let mut names: Vec<String> = Vec::new();
        for setting in &wanted.other {
            check_value(&setting.value)?;
            if names
                .iter()
                .any(|name| smb_conf::is_same_name(name, &setting.name))
            {
                return Err(invalid(format!("{} is there twice.", setting.name)));
            }
            names.push(setting.name.clone());
            if current.is_none_or(|current| !current.other.contains(setting)) {
                self.check_setting_name(&setting.name)?;
            }
        }

        Ok(())
    }

    fn check_setting_name(&self, name: &str) -> Result<(), AgentError> {
        if smb_conf::has_own_field(name) {
            return Err(invalid(format!("{name} has a field of its own.")));
        }
        let known = match self.known_settings.get() {
            Some(known) => known,
            None => {
                let known = read_known_settings()?;
                self.known_settings.get_or_init(|| known)
            }
        };
        // Names with a colon belong to a module, and Samba cannot check those.
        let is_module_setting = name.contains(':') && !name.contains(['=', '[', ']', '\n', '\r']);
        let is_known = known
            .iter()
            .any(|known| smb_conf::is_same_name(known, name));
        if !is_known && !is_module_setting {
            return Err(invalid(format!("Samba has no setting named \"{name}\".")));
        }

        Ok(())
    }

    /// The password reaches `smbpasswd` through its input and is in no message.
    pub fn set_password(
        &self,
        context: &Context<'_>,
        username: &str,
        password: &Password,
    ) -> Result<(), AgentError> {
        if !linux_users()?.iter().any(|user| user == username) {
            return Err(invalid("Choose a user of this server."));
        }
        let password = password.expose();
        if password.is_empty() || password.len() > MAX_PASSWORD_BYTES {
            return Err(invalid(format!(
                "The password must have 1 to {MAX_PASSWORD_BYTES} characters."
            )));
        }
        if password.contains(char::is_control) {
            return Err(invalid(
                "The password has a character that cannot be typed.",
            ));
        }

        let input = zeroize::Zeroizing::new(format!("{password}\n{password}\n"));
        let outcome = command::run_with_input(
            "smbpasswd",
            &["-s", "-a", username],
            input.as_bytes(),
            TIMEOUT,
        )
        .map(drop)
        .map_err(|detail| tool_failed("Samba did not accept the password.", detail));
        context.record(&format!("set the Samba password of {username}"), &outcome);

        outcome
    }
}

fn is_any_of(name: &str, names: &[&str]) -> bool {
    names
        .iter()
        .any(|known| smb_conf::is_same_name(known, name))
}

fn has_share(text: &str, name: &str) -> bool {
    smb_conf::section_names(text)
        .iter()
        .any(|known| smb_conf::is_same_name(known, name))
}

fn require_share(text: &str, name: &str) -> Result<(), AgentError> {
    if has_share(text, name) {
        return Ok(());
    }

    Err(AgentError::NotFound(format!(
        "There is no share named {name}."
    )))
}

pub fn check_new_name(name: &str) -> Result<(), AgentError> {
    let has_bad_character = name.contains(|character: char| {
        character.is_control() || "%<>*?|/\\+=;:\",[]$".contains(character)
    });
    if name.is_empty()
        || name.trim() != name
        || name.starts_with('-')
        || name.chars().count() > MAX_NAME_CHARACTERS
        || has_bad_character
    {
        return Err(invalid(
            "Choose a name of up to 80 letters, numbers, spaces, dashes or dots.",
        ));
    }
    if is_any_of(name, &SPECIAL) || is_any_of(name, &RESERVED) {
        return Err(invalid(format!("Samba uses the name {name} itself.")));
    }

    Ok(())
}

/// A line break would start a new setting, and a backslash would swallow the next line.
fn check_value(value: &str) -> Result<(), AgentError> {
    if value.contains(char::is_control) || value.ends_with('\\') || value.trim() != value {
        return Err(invalid(
            "A value cannot have line breaks, spaces around it or a backslash at the end.",
        ));
    }

    Ok(())
}

pub fn check_folder(path: &str) -> Result<(), AgentError> {
    if !path.starts_with('/') {
        return Err(invalid(
            "Give the whole path of the folder, starting with /.",
        ));
    }
    if !Path::new(path).is_dir() {
        return Err(invalid(format!("There is no folder {path} on the server.")));
    }

    Ok(())
}

/// Splits at spaces and commas outside quotes, like Samba.
pub fn split_users(users: &str) -> Vec<String> {
    let mut names = vec![String::new()];
    let mut is_quoted = false;
    for character in users.chars() {
        if character == '"' {
            is_quoted = !is_quoted;
            continue;
        }
        if !is_quoted && (character.is_whitespace() || character == ',') {
            names.push(String::new());
            continue;
        }
        if let Some(name) = names.last_mut() {
            name.push(character);
        }
    }
    names.retain(|name| !name.is_empty());

    names
}

/// Samba accepts any name, and a typing mistake would lock everybody out.
fn check_users(users: &str) -> Result<(), AgentError> {
    if !users.matches('"').count().is_multiple_of(2) {
        return Err(invalid("A quote is missing in the list of users."));
    }
    for name in split_users(users) {
        // Names of a domain and names that Samba fills in cannot be checked here.
        if name.contains(['\\', '%', '+', '&']) {
            continue;
        }
        let is_known = match name.strip_prefix('@') {
            Some(group) => matches!(Group::from_name(group), Ok(Some(_))),
            None => matches!(User::from_name(&name), Ok(Some(_))),
        };
        if !is_known {
            return Err(invalid(format!(
                "This server has no user or group {name}. A group starts with @."
            )));
        }
    }

    Ok(())
}

/// Printed as `create mask=P_OCTAL, (synonyms: create mode)`.
fn read_known_settings() -> Result<Vec<String>, AgentError> {
    let printed = command::run("testparm", &["--show-all-parameters"], TIMEOUT)
        .map_err(|detail| tool_failed("Samba did not list its settings.", detail))?;
    let share_settings = printed.lines().take_while(|line| *line != "[global]");

    Ok(share_settings
        .filter_map(|line| line.split_once("=P_"))
        .map(|(name, _)| name.to_owned())
        .collect())
}

fn linux_users() -> Result<Vec<String>, AgentError> {
    let accounts = fs::read_to_string("/etc/passwd")
        .map_err(|error| tool_failed("The users cannot be listed.", error.to_string()))?;

    Ok(accounts
        .lines()
        .filter_map(|line| {
            let mut fields = line.split(':');
            let name = fields.next()?;
            let id: u32 = fields.nth(1)?.parse().ok()?;
            PEOPLE.contains(&id).then(|| name.to_owned())
        })
        .collect())
}

fn list_users() -> Result<Vec<ShareUser>, AgentError> {
    let printed = command::run("pdbedit", &["--list"], TIMEOUT)
        .map_err(|detail| tool_failed("The Samba users cannot be listed.", detail))?;
    let with_password: Vec<_> = printed
        .lines()
        .filter_map(|line| line.split(':').next())
        .collect();
    let users = linux_users()?.into_iter().map(|username| ShareUser {
        has_password: with_password.contains(&username.as_str()),
        username,
    });

    Ok(users.collect())
}

/// Loads a file like the server would and returns the settings Samba understood.
fn test(config: &Path) -> Result<String, String> {
    let path = config.display().to_string();

    command::run(
        "testparm",
        &["--suppress-prompt", "--skip-logic-checks", &path],
        TIMEOUT,
    )
}

fn control_server(message: &str) -> Result<(), String> {
    command::run("smbcontrol", &["smbd", message], TIMEOUT).map(drop)
}

fn is_server_there() -> bool {
    !control_server("ping").is_err_and(|error| error.contains("Can't find pid"))
}

/// A server that is not running reads the settings when it starts.
fn reload() -> Result<(), String> {
    if !is_server_there() {
        return Ok(());
    }

    control_server("reload-config")
}

struct SmbConf<'a> {
    expected_share: Option<&'a str>,
}

impl ConfigTarget for SmbConf<'_> {
    fn validate(&self, candidate: &Path) -> Result<(), String> {
        let understood = test(candidate)?;
        let Some(name) = self.expected_share else {
            return Ok(());
        };
        if has_share(&understood, name) {
            return Ok(());
        }

        Err(format!("Samba did not find the share {name}."))
    }

    fn apply(&self) -> Result<(), String> {
        reload()
    }

    fn check_health(&self) -> Result<(), String> {
        test(Path::new(CONFIG))?;
        if !is_server_there() {
            return Ok(());
        }

        control_server("ping")
    }
}

struct SambaTools;

impl RegistryTool for SambaTools {
    fn list(&self) -> Result<String, String> {
        command::run("net", &["conf", "list"], TIMEOUT)
    }

    fn check(&self, candidate: &Path) -> Result<(), String> {
        test(candidate).map(drop)
    }

    fn import(&self, file: &Path, name: &str) -> Result<(), String> {
        let file = file.display().to_string();

        command::run("net", &["conf", "import", &file, "--", name], TIMEOUT).map(drop)
    }

    fn delete(&self, name: &str) -> Result<(), String> {
        command::run("net", &["conf", "delshare", "--", name], TIMEOUT).map(drop)
    }

    fn reload(&self) -> Result<(), String> {
        reload()
    }
}
