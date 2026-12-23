//! One installation at a time, in its own systemd unit. Everything about it is in files,
//! so that it can be followed again after the agent restarts.

use std::{
    fs::{self, DirBuilder},
    io,
    os::unix::fs::DirBuilderExt,
    path::{Path, PathBuf},
    sync::Arc,
};

use homepanel_protocol::areas::updates::{Run, RunState, Work};
use serde::{Deserialize, Serialize};
use tokio::sync::watch;

use super::machine::Machine;
use crate::{audit::Actor, service::unix_time};

const SCRIPT: &str = include_str!("install.sh");
const MAX_OUTPUT_BYTES: usize = 256 * 1024;
const CUT_NOTICE: &str = "(the start is left out)\n";

/// What `run.json` holds: everything that the unit itself does not know.
#[derive(Clone, Deserialize, Serialize)]
struct Started {
    work: Work,
    started_at: i64,
    username: Option<String>,
    client_address: String,
    ended: Option<Ended>,
}

#[derive(Clone, Copy, Deserialize, Serialize)]
struct Ended {
    at: i64,
    state: RunState,
}

pub struct Runs {
    folder: PathBuf,
    machine: Arc<dyn Machine>,
    current: watch::Sender<Option<Run>>,
}

/// An installation that was found to have ended, for the audit log.
pub struct EndedRun {
    pub actor: Actor,
    pub work: Work,
    pub state: RunState,
}

impl Runs {
    pub fn new(folder: PathBuf, machine: Arc<dyn Machine>) -> Self {
        let runs = Self {
            folder,
            machine,
            current: watch::Sender::new(None),
        };
        match runs.read() {
            Ok(run) => drop(runs.current.send_replace(run)),
            Err(error) => tracing::error!("could not read the last installation: {error}"),
        }

        runs
    }

    pub fn follow(&self) -> watch::Receiver<Option<Run>> {
        self.current.subscribe()
    }

    pub fn latest(&self) -> Option<Run> {
        self.current.borrow().clone()
    }

    pub fn is_running(&self) -> bool {
        self.current
            .borrow()
            .as_ref()
            .is_some_and(|run| run.state == RunState::Running)
    }

    /// The caller makes sure that nothing is running and that two calls do not overlap.
    pub fn start(&self, actor: &Actor, work: Work, arguments: &[&str]) -> Result<(), String> {
        if self.machine.is_unit_running()? {
            return Err("Another copy of homepanel is installing packages.".to_owned());
        }

        let started = Started {
            work,
            started_at: unix_time(),
            username: actor.username.clone(),
            client_address: actor.client_address.clone(),
            ended: None,
        };
        self.prepare_folder(&started)
            .map_err(|error| error.to_string())?;

        let folder = self.folder.display().to_string();
        let mut all = vec![folder.as_str()];
        all.extend(arguments);
        let outcome = self.machine.start_unit(&self.script(), &self.log(), &all);
        if let Err(message) = outcome {
            fs::remove_file(self.started_file()).map_err(|error| error.to_string())?;
            self.current.send_replace(None);
            return Err(message);
        }

        self.show(&started).map_err(|error| error.to_string())
    }

    fn prepare_folder(&self, started: &Started) -> io::Result<()> {
        if self.folder.exists() {
            fs::remove_dir_all(&self.folder)?;
        }
        DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(&self.folder)?;
        fs::write(self.script(), SCRIPT)?;

        self.save(started)
    }

    /// Reads new output. Returns the installation once, when it has ended.
    pub fn check(&self) -> Result<Option<EndedRun>, String> {
        let describe = |error: io::Error| error.to_string();
        let Some(mut started) = self.load().map_err(describe)? else {
            return Ok(None);
        };
        if started.ended.is_some() {
            return Ok(None);
        }

        let mut state = self.result().map_err(describe)?;
        if state.is_none() && !self.machine.is_unit_running()? {
            // It may have ended between the two questions.
            state = self.result().map_err(describe)?;
            state = state.or(Some(RunState::Interrupted));
        }
        let Some(state) = state else {
            self.show(&started).map_err(describe)?;
            return Ok(None);
        };

        started.ended = Some(Ended {
            at: unix_time(),
            state,
        });
        self.save(&started).map_err(describe)?;
        self.show(&started).map_err(describe)?;

        Ok(Some(EndedRun {
            actor: Actor {
                username: started.username,
                client_address: started.client_address,
            },
            work: started.work,
            state,
        }))
    }

    fn show(&self, started: &Started) -> io::Result<()> {
        let run = self.describe(started)?;
        self.current.send_if_modified(|current| {
            if current.as_ref() == Some(&run) {
                return false;
            }
            *current = Some(run);
            true
        });

        Ok(())
    }

    fn read(&self) -> io::Result<Option<Run>> {
        let Some(started) = self.load()? else {
            return Ok(None);
        };

        self.describe(&started).map(Some)
    }

    fn describe(&self, started: &Started) -> io::Result<Run> {
        let kept_files = read_if_exists(&self.folder.join("kept"))?.unwrap_or_default();
        let output = read_if_exists(&self.log())?.unwrap_or_default();

        Ok(Run {
            work: started.work,
            state: started.ended.map_or(RunState::Running, |ended| ended.state),
            started_at: started.started_at,
            finished_at: started.ended.map(|ended| ended.at),
            kept_files: kept_files.lines().map(str::to_owned).collect(),
            output: readable(&output),
        })
    }

    fn result(&self) -> io::Result<Option<RunState>> {
        let Some(code) = read_if_exists(&self.folder.join("result"))? else {
            return Ok(None);
        };
        if code.trim() == "0" {
            return Ok(Some(RunState::Succeeded));
        }

        Ok(Some(RunState::Failed))
    }

    fn load(&self) -> io::Result<Option<Started>> {
        let Some(text) = read_if_exists(&self.started_file())? else {
            return Ok(None);
        };

        Ok(Some(serde_json::from_str(&text)?))
    }

    fn save(&self, started: &Started) -> io::Result<()> {
        let new_file = self.folder.join("run.json.new");
        fs::write(&new_file, serde_json::to_vec(started)?)?;

        fs::rename(new_file, self.started_file())
    }

    fn started_file(&self) -> PathBuf {
        self.folder.join("run.json")
    }

    fn script(&self) -> PathBuf {
        self.folder.join("install.sh")
    }

    fn log(&self) -> PathBuf {
        self.folder.join("output.log")
    }
}

fn read_if_exists(path: &Path) -> io::Result<Option<String>> {
    match fs::read(path) {
        Ok(bytes) => Ok(Some(String::from_utf8_lossy(&bytes).into_owned())),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

/// Keeps the end of a long output, and only the last state of a line that a program
/// wrote over again and again to show progress.
pub fn readable(output: &str) -> String {
    let mut text = String::with_capacity(output.len());
    for line in output.split_inclusive('\n') {
        let line = line.trim_end_matches(['\r', '\n']);
        text.push_str(line.rsplit('\r').next().unwrap_or_default());
        text.push('\n');
    }
    if text.len() <= MAX_OUTPUT_BYTES {
        return text;
    }

    let mut start = text.len() - MAX_OUTPUT_BYTES;
    while !text.is_char_boundary(start) {
        start += 1;
    }
    let end = &text[start..];
    let first_line_end = end.find('\n').map_or(0, |index| index + 1);

    format!("{CUT_NOTICE}{}", &end[first_line_end..])
}
