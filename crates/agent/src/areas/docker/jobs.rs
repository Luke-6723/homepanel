//! Work that takes minutes, such as pulling images. It goes on without a browser, and
//! keeps the end of its output for whoever looks later.

use std::{
    io::{BufRead, BufReader},
    path::Path,
    process::{Command, Stdio},
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    thread,
};

use homepanel_protocol::{
    AgentError,
    areas::docker::{Job, JobStatus, JobSummary},
};
use tokio::sync::watch;

use crate::service::unix_time;

const MAX_OUTPUT_BYTES: usize = 64 * 1024;
const MAX_FINISHED: usize = 20;
/// Ends a tool that hangs, because nothing else can be done with its stack meanwhile.
const TIME_LIMIT: &str = "2h";
const TIME_LIMIT_EXIT_CODE: i32 = 124;

#[derive(Default)]
pub struct Jobs {
    known: Mutex<Vec<Arc<watch::Sender<Job>>>>,
}

/// Where a job writes what the user sees.
pub struct JobOutput {
    job: Arc<watch::Sender<Job>>,
    hide: Box<dyn Fn(&str) -> String + Send>,
}

impl Jobs {
    /// Starts `work` on a thread of its own. `finished` learns whether it worked.
    pub fn start(
        &self,
        title: String,
        stack: &str,
        hide: Box<dyn Fn(&str) -> String + Send>,
        work: impl FnOnce(&JobOutput) -> Result<(), String> + Send + 'static,
        finished: impl FnOnce(bool) + Send + 'static,
    ) -> Result<u64, AgentError> {
        let mut known = self.lock();
        let is_busy = known.iter().any(|job| {
            let summary = &job.borrow().summary;
            summary.status == JobStatus::Running && summary.stack.as_deref() == Some(stack)
        });
        if is_busy {
            return Err(AgentError::InvalidInput(format!(
                "Something else is still being done with {stack}. Wait until it has finished."
            )));
        }

        let id = known.last().map_or(1, |job| job.borrow().summary.id + 1);
        let job = Arc::new(watch::Sender::new(Job {
            summary: JobSummary {
                id,
                title,
                stack: Some(stack.to_owned()),
                status: JobStatus::Running,
                started_at: unix_time(),
            },
            output: String::new(),
        }));
        known.push(Arc::clone(&job));
        forget_oldest(&mut known);
        drop(known);

        let output = JobOutput { job, hide };
        thread::spawn(move || {
            let result = work(&output);
            let is_success = result.is_ok();
            if let Err(message) = result {
                output.line(&message);
            }
            output.finish(is_success);
            finished(is_success);
        });

        Ok(id)
    }

    pub fn summaries(&self) -> Vec<JobSummary> {
        self.lock()
            .iter()
            .map(|job| job.borrow().summary.clone())
            .collect()
    }

    pub fn follow(&self, id: u64) -> Option<watch::Receiver<Job>> {
        self.lock()
            .iter()
            .find(|job| job.borrow().summary.id == id)
            .map(|job| job.subscribe())
    }

    fn lock(&self) -> MutexGuard<'_, Vec<Arc<watch::Sender<Job>>>> {
        self.known.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

fn forget_oldest(known: &mut Vec<Arc<watch::Sender<Job>>>) {
    let is_finished =
        |job: &Arc<watch::Sender<Job>>| job.borrow().summary.status != JobStatus::Running;
    if known.iter().filter(|job| is_finished(job)).count() <= MAX_FINISHED {
        return;
    }

    if let Some(oldest) = known.iter().position(is_finished) {
        known.remove(oldest);
    }
}

impl JobOutput {
    pub fn line(&self, line: &str) {
        let line = (self.hide)(line);

        self.job.send_modify(|job| {
            job.output.push_str(line.trim_end());
            job.output.push('\n');
            let excess = job.output.len().saturating_sub(MAX_OUTPUT_BYTES);
            if excess > 0 {
                let cut = job.output.as_bytes()[excess..]
                    .iter()
                    .position(|byte| *byte == b'\n')
                    .map_or(job.output.len(), |end| excess + end + 1);
                job.output.drain(..cut);
            }
        });
    }

    /// Runs a tool without a shell and passes on every line as it comes.
    pub fn run(&self, program: &Path, arguments: &[String], folder: &Path) -> Result<(), String> {
        let describe = |error: std::io::Error| format!("{}: {error}", program.display());
        let (reader, writer) = std::io::pipe().map_err(describe)?;
        let mut command = Command::new("timeout");
        command
            .arg("--kill-after=30s")
            .arg(TIME_LIMIT)
            .arg(program)
            .args(arguments)
            .current_dir(folder)
            .env("LC_ALL", "C.UTF-8")
            .stdin(Stdio::null())
            .stdout(writer.try_clone().map_err(describe)?)
            .stderr(writer);
        let mut child = command.spawn().map_err(describe)?;
        // Closes this end of the pipe, so that reading stops with the tool.
        drop(command);

        for line in BufReader::new(reader).split(b'\n') {
            let line = line.map_err(describe)?;
            self.line(&String::from_utf8_lossy(&line));
        }
        let status = child.wait().map_err(describe)?;

        if status.success() {
            return Ok(());
        }
        if status.code() == Some(TIME_LIMIT_EXIT_CODE) {
            return Err(format!(
                "Stopped, because it took longer than {TIME_LIMIT}."
            ));
        }
        Err(format!("It failed ({status})."))
    }

    fn finish(&self, is_success: bool) {
        self.job.send_modify(|job| {
            job.summary.status = JobStatus::Failed;
            if is_success {
                job.summary.status = JobStatus::Succeeded;
            }
        });
    }
}
