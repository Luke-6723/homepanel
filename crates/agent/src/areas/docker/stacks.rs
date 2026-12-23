//! Compose stacks: which ones homepanel manages, and changes to their files.

use std::{
    fs::{self, DirBuilder, OpenOptions},
    io::{self, Write},
    os::unix::fs::{DirBuilderExt, OpenOptionsExt},
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};

use homepanel_protocol::{
    AgentError, SecretText,
    areas::docker::{Stack, StackFiles, Variable},
};
use rusqlite::{Connection, OptionalExtension, params};
use serde::Deserialize;

use super::{dotenv, files, hidden_values::HiddenValues};
use crate::{
    audit::Actor,
    command,
    config_writer::{ConfigTarget, ConfigWriter, FileSnapshot},
    database::{Database, DatabaseError},
    settings,
};

const TABLES: &[&str] = &[
    "
    CREATE TABLE docker_stacks (
        name TEXT PRIMARY KEY,
        path TEXT NOT NULL UNIQUE
    ) STRICT;
",
    "
    CREATE TABLE docker_jobs (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        stack TEXT NOT NULL UNIQUE,
        title TEXT NOT NULL,
        started_at INTEGER NOT NULL,
        username TEXT,
        client_address TEXT NOT NULL,
        is_interrupted INTEGER NOT NULL
    ) STRICT;
",
];
const FOLDER_SETTING: &str = "docker_stacks_folder";
const DEFAULT_FOLDER: &str = "/opt/stacks";
const COMPOSE_FILE: &str = "compose.yaml";
const PRIVATE_FILE: u32 = 0o600;
const PRIVATE_FOLDER: u32 = 0o700;
const MAX_NAME_BYTES: usize = 63;
const VALIDATION_TIMEOUT: Duration = Duration::from_secs(60);

pub struct Stacks {
    database: Arc<Database>,
    config_writer: Arc<ConfigWriter>,
    docker: PathBuf,
}

/// What `docker compose config` prints, without the parts that can hold secrets.
#[derive(Deserialize)]
struct ComposeConfig {
    name: String,
}

/// A new version of one of the two files, checked by compose before it is used.
/// Saving does not start anything, so there is nothing to apply.
struct Candidate<'a> {
    stacks: &'a Stacks,
    stack: &'a str,
    compose_file: &'a Path,
    is_variables: bool,
    hidden: HiddenValues,
}

impl ConfigTarget for Candidate<'_> {
    fn validate(&self, candidate: &Path) -> Result<(), String> {
        let candidate_text = candidate.to_string_lossy();
        let mut arguments = vec!["compose".to_owned()];
        let mut compose_file = candidate_text.to_string();
        let mut replaced_file = self.compose_file.to_path_buf();
        if self.is_variables {
            arguments.extend(["--env-file".to_owned(), candidate_text.to_string()]);
            compose_file = self.compose_file.display().to_string();
            replaced_file = files::variables_file(self.compose_file);
        }
        arguments.extend([
            "--project-directory".to_owned(),
            files::folder_of(self.compose_file).display().to_string(),
            "--project-name".to_owned(),
            self.stack.to_owned(),
            "--file".to_owned(),
            compose_file,
            "config".to_owned(),
            "--quiet".to_owned(),
        ]);

        self.stacks
            .run_docker(&arguments)
            .map(|_| ())
            .map_err(|message| {
                let real_name = replaced_file.display().to_string();
                self.hidden
                    .hide(&message.replace(&*candidate_text, &real_name))
            })
    }

    fn apply(&self) -> Result<(), String> {
        Ok(())
    }

    fn check_health(&self) -> Result<(), String> {
        Ok(())
    }

    fn mode(&self) -> Option<u32> {
        Some(PRIVATE_FILE)
    }
}

impl Stacks {
    pub fn new(
        database: Arc<Database>,
        config_writer: Arc<ConfigWriter>,
        docker: PathBuf,
    ) -> Result<Self, DatabaseError> {
        database.migrate_area("docker", TABLES)?;

        Ok(Self {
            database,
            config_writer,
            docker,
        })
    }

    pub fn folder(&self) -> Result<String, AgentError> {
        let folder = settings::read(&self.database.lock(), FOLDER_SETTING)?;

        Ok(folder.unwrap_or_else(|| DEFAULT_FOLDER.to_owned()))
    }

    pub fn set_folder(&self, typed: &str) -> Result<(), AgentError> {
        let folder = files::absolute(typed)?;
        if folder.is_file() {
            return Err(AgentError::InvalidInput(format!(
                "{} is a file, not a folder.",
                folder.display()
            )));
        }

        settings::write(&self.database.lock(), FOLDER_SETTING, &folder)?;
        Ok(())
    }

    pub fn managed(&self) -> Result<Vec<Stack>, AgentError> {
        let paths = list(&self.database.lock())?;
        let stacks = paths.into_iter().map(|(name, path)| Stack {
            name,
            file_error: files::read(Path::new(&path)).err().map(message_of),
            path: Some(path),
            is_managed: true,
        });

        Ok(stacks.collect())
    }

    pub fn path(&self, stack: &str) -> Result<PathBuf, AgentError> {
        let path: Option<String> = self
            .database
            .lock()
            .query_row(
                "SELECT path FROM docker_stacks WHERE name = ?1",
                params![stack],
                |row| row.get(0),
            )
            .optional()
            .map_err(DatabaseError::from)?;

        path.map(PathBuf::from)
            .ok_or_else(|| AgentError::NotFound("homepanel does not manage this stack.".to_owned()))
    }

    pub fn forget(&self, stack: &str) -> Result<(), DatabaseError> {
        self.database
            .lock()
            .execute("DELETE FROM docker_stacks WHERE name = ?1", params![stack])?;

        Ok(())
    }

    fn remember(&self, stack: &str, path: &Path) -> Result<(), AgentError> {
        self.database
            .lock()
            .execute(
                "INSERT INTO docker_stacks (name, path) VALUES (?1, ?2)",
                params![stack, path.to_string_lossy()],
            )
            .map_err(DatabaseError::from)?;

        Ok(())
    }

    /// Everything that messages about this stack must not show.
    pub fn hidden_values(&self, stack: &str) -> HiddenValues {
        let Ok(path) = self.path(stack) else {
            return HiddenValues::default();
        };
        let compose = files::read(&path).unwrap_or_default();
        let variables = files::read(&files::variables_file(&path)).unwrap_or_default();

        HiddenValues::collect(stack, &[&compose], &[&variables])
    }

    pub fn read_files(&self, stack: &str) -> Result<StackFiles, AgentError> {
        let path = self.path(stack)?;
        let text = files::read(&path)?;
        let variables_text = files::read_if_exists(&files::variables_file(&path))?;
        let variables = dotenv::read(variables_text.as_deref().unwrap_or_default());

        Ok(StackFiles {
            text: SecretText::new(text),
            variables: variables
                .into_iter()
                .map(|(name, value)| Variable {
                    name,
                    value: SecretText::new(value),
                })
                .collect(),
            variables_text: variables_text.map(SecretText::new),
        })
    }

    pub fn save_compose(
        &self,
        actor: &Actor,
        stack: &str,
        original: &SecretText,
        text: &SecretText,
    ) -> Result<(), AgentError> {
        let path = self.path(stack)?;
        let now = files::read(&path)?;
        files::check_size(&path, text.expose().len())?;
        let variables = files::read_if_exists(&files::variables_file(&path))?.unwrap_or_default();
        let hidden = HiddenValues::collect(
            stack,
            &[&now, original.expose(), text.expose()],
            &[&variables],
        );

        self.write(
            actor,
            &path,
            Some(original.expose()),
            text.expose(),
            Candidate {
                stacks: self,
                stack,
                compose_file: &path,
                is_variables: false,
                hidden,
            },
        )
    }

    pub fn save_variables(
        &self,
        actor: &Actor,
        stack: &str,
        original: Option<&SecretText>,
        variables: &[Variable],
    ) -> Result<(), AgentError> {
        let compose_file = self.path(stack)?;
        let path = files::variables_file(&compose_file);
        let now = files::read_if_exists(&path)?.unwrap_or_default();
        let before = original.map_or("", SecretText::expose);
        let text = change_variables(before, variables)?;
        files::check_size(&path, text.len())?;
        let compose = files::read(&compose_file)?;
        let hidden = HiddenValues::collect(stack, &[&compose], &[&now, before, &text]);

        self.write(
            actor,
            &path,
            original.map(SecretText::expose),
            &text,
            Candidate {
                stacks: self,
                stack,
                compose_file: &compose_file,
                is_variables: true,
                hidden,
            },
        )
    }

    fn write(
        &self,
        actor: &Actor,
        path: &Path,
        original: Option<&str>,
        text: &str,
        candidate: Candidate<'_>,
    ) -> Result<(), AgentError> {
        let original = original.map(|text| text.as_bytes().to_vec());
        let snapshot = FileSnapshot::seen_by_browser(path.to_owned(), original);
        let written = self
            .config_writer
            .write(actor, &snapshot, text.as_bytes(), &candidate);

        written.map_err(|error| match error {
            AgentError::ChangedOutside { path, difference } => AgentError::ChangedOutside {
                path,
                difference: candidate.hidden.hide(&difference),
            },
            other => other,
        })
    }

    /// Makes a folder for the stack and writes its files there.
    pub fn create(
        &self,
        actor: &Actor,
        stack: &str,
        text: &SecretText,
        variables: &[Variable],
    ) -> Result<(), AgentError> {
        check_name(stack)?;
        if self.path(stack).is_ok() {
            return Err(already_managed(stack));
        }
        let variables_text = change_variables("", variables)?;
        let folder = self.make_folder(stack)?;
        let compose_file = folder.join(COMPOSE_FILE);

        let written = self
            .write_new(actor, stack, &compose_file, text.expose(), &variables_text)
            .and_then(|()| self.remember(stack, &compose_file));
        if written.is_err() {
            remove_new(&compose_file);
        }

        written
    }

    fn make_folder(&self, stack: &str) -> Result<PathBuf, AgentError> {
        let parent = PathBuf::from(self.folder()?);
        let failed = |path: &Path, error: io::Error| {
            let mut detail = error.to_string();
            if error.kind() == io::ErrorKind::AlreadyExists {
                detail = "It already exists. If it holds a compose file, import that.".to_owned();
            }
            AgentError::ToolFailed {
                message: format!("The folder {} could not be made.", path.display()),
                detail,
            }
        };
        DirBuilder::new()
            .recursive(true)
            .mode(0o755)
            .create(&parent)
            .map_err(|error| failed(&parent, error))?;
        let parent = fs::canonicalize(&parent).map_err(|error| failed(&parent, error))?;
        let folder = parent.join(stack);

        DirBuilder::new()
            .mode(PRIVATE_FOLDER)
            .create(&folder)
            .map_err(|error| failed(&folder, error))?;
        Ok(folder)
    }

    /// The variables come first, because the compose file can need them to be valid.
    fn write_new(
        &self,
        actor: &Actor,
        stack: &str,
        compose_file: &Path,
        text: &str,
        variables_text: &str,
    ) -> Result<(), AgentError> {
        files::check_size(compose_file, text.len())?;
        let variables_file = files::variables_file(compose_file);
        files::check_size(&variables_file, variables_text.len())?;

        if !variables_text.is_empty() {
            OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(PRIVATE_FILE)
                .open(&variables_file)
                .and_then(|mut file| file.write_all(variables_text.as_bytes()))
                .map_err(|error| AgentError::ToolFailed {
                    message: format!("{} could not be written.", variables_file.display()),
                    detail: error.to_string(),
                })?;
        }

        let candidate = Candidate {
            stacks: self,
            stack,
            compose_file,
            is_variables: false,
            hidden: HiddenValues::collect(stack, &[text], &[variables_text]),
        };
        self.write(actor, compose_file, None, text, candidate)
    }

    /// Finds the name of the stack that a compose file describes. The file is only read.
    pub fn identify(&self, compose_file: &Path) -> Result<String, AgentError> {
        let text = files::read(compose_file)?;
        let variables = files::read(&files::variables_file(compose_file)).unwrap_or_default();
        let arguments = ["compose", "--file", &compose_file.to_string_lossy()]
            .into_iter()
            .chain(["config", "--format", "json"])
            .map(str::to_owned)
            .collect::<Vec<_>>();

        let config = self.run_docker(&arguments).map_err(|message| {
            let hidden = HiddenValues::collect("", &[&text], &[&variables]);
            AgentError::ToolFailed {
                message: format!("{} is not a valid compose file.", compose_file.display()),
                detail: hidden.hide(&message),
            }
        })?;
        let config: ComposeConfig =
            serde_json::from_str(&config).map_err(|_| AgentError::ToolFailed {
                message: format!("{} could not be understood.", compose_file.display()),
                detail: "Compose did not name the stack.".to_owned(),
            })?;

        Ok(config.name)
    }

    pub fn import(&self, stack: &str, compose_file: &Path) -> Result<(), AgentError> {
        check_name(stack)?;
        let path = compose_file.to_string_lossy();
        let known = list(&self.database.lock())?;
        if known
            .iter()
            .any(|(name, known_path)| name == stack || *known_path == path)
        {
            return Err(already_managed(stack));
        }

        self.remember(stack, compose_file)
    }

    fn run_docker(&self, arguments: &[String]) -> Result<String, String> {
        let arguments: Vec<&str> = arguments.iter().map(String::as_str).collect();

        command::run(
            &self.docker.to_string_lossy(),
            &arguments,
            VALIDATION_TIMEOUT,
        )
    }
}

fn list(connection: &Connection) -> Result<Vec<(String, String)>, DatabaseError> {
    let mut statement = connection.prepare("SELECT name, path FROM docker_stacks ORDER BY name")?;
    let rows = statement.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?;

    Ok(rows.collect::<Result<_, _>>()?)
}

fn change_variables(before: &str, variables: &[Variable]) -> Result<String, AgentError> {
    let mut wanted: Vec<(&str, &str)> = Vec::new();

    for Variable { name, value } in variables {
        if !dotenv::is_name(name) {
            return Err(AgentError::InvalidInput(
                "The name of a value starts with a letter or _ and has only letters, digits, _, . and -."
                    .to_owned(),
            ));
        }
        if wanted.iter().any(|(known, _)| known == name) {
            return Err(AgentError::InvalidInput(format!("{name} is there twice.")));
        }
        wanted.push((name, value.expose()));
    }

    Ok(dotenv::change(before, &wanted))
}

/// The rule of compose. It also keeps the name from leaving the folder or looking like
/// an option.
fn check_name(stack: &str) -> Result<(), AgentError> {
    let starts_well =
        stack.starts_with(|first: char| first.is_ascii_lowercase() || first.is_ascii_digit());
    let is_plain = stack
        .chars()
        .all(|next| next.is_ascii_lowercase() || next.is_ascii_digit() || "_-".contains(next));
    if starts_well && is_plain && stack.len() <= MAX_NAME_BYTES {
        return Ok(());
    }

    Err(AgentError::InvalidInput(format!(
        "A stack's name has lower case letters, digits, - and _, starts with a letter or digit, \
         and is at most {MAX_NAME_BYTES} long."
    )))
}

fn already_managed(stack: &str) -> AgentError {
    AgentError::InvalidInput(format!("homepanel already manages {stack}."))
}

/// Takes back a stack that could not be created. Removes only what was just made, so a
/// folder with anything else in it stays.
fn remove_new(compose_file: &Path) {
    let _ = fs::remove_file(compose_file);
    let _ = fs::remove_file(files::variables_file(compose_file));
    let _ = fs::remove_dir(files::folder_of(compose_file));
}

fn message_of(error: AgentError) -> String {
    match error {
        AgentError::InvalidInput(message) => message,
        _ => "The compose file cannot be read.".to_owned(),
    }
}
