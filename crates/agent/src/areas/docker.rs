//! Containers, images, volumes, networks and compose stacks.

mod api;
pub mod dotenv;
mod engine;
mod files;
pub mod hidden_values;
mod job_records;
mod jobs;
mod logs;
mod monitor;
mod stacks;

use std::{
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use homepanel_protocol::{
    AgentError,
    areas::docker::{
        ContainerChange, Engine, JobStarted, Overview, Request, Response, Stack, StackAction,
        StackDetail, StackSaved, StreamRequest,
    },
};
use tokio::{sync::watch, task, time};

use self::{
    api::{Api, ApiError},
    engine::KnownContainer,
    job_records::JobRecords,
    jobs::{JobOutput, Jobs, NewJob},
    stacks::Stacks,
};
use super::{Context, Dependencies, require_confirmation};
use crate::{
    command,
    database::Database,
    problems::ProblemBoard,
    stream::{StreamChannel, StreamError, StreamSender},
    work::WorkBoard,
};

const VERSION_TIMEOUT: Duration = Duration::from_secs(10);
/// Changes that come together are sent as one.
const UPDATE_DELAY: Duration = Duration::from_millis(300);
const MAX_NAME_BYTES: usize = 255;

/// Where Docker is. Tests put their own in its place.
#[derive(Clone)]
pub struct Tools {
    pub socket: PathBuf,
    pub program: PathBuf,
}

impl Default for Tools {
    fn default() -> Self {
        Self {
            socket: "/var/run/docker.sock".into(),
            program: "/usr/bin/docker".into(),
        }
    }
}

pub struct Docker {
    api: Api,
    program: PathBuf,
    /// `None` if the database refused, which every request then reports.
    stacks: Option<Arc<Stacks>>,
    jobs: Jobs,
    database: Arc<Database>,
    problems: Arc<ProblemBoard>,
    work: WorkBoard,
    has_compose: AtomicBool,
    changes: Arc<watch::Sender<()>>,
}

impl Docker {
    pub fn new(dependencies: &Dependencies) -> Self {
        let Tools { socket, program } = dependencies.docker_tools.clone();
        let stacks = Stacks::new(
            Arc::clone(&dependencies.database),
            Arc::clone(&dependencies.config_writer),
            program.clone(),
        )
        .inspect_err(|error| tracing::error!("could not prepare the Docker tables: {error}"));

        Self {
            api: Api::new(&socket),
            program,
            stacks: stacks.ok().map(Arc::new),
            jobs: Jobs::new(JobRecords::new(Arc::clone(&dependencies.database))),
            database: Arc::clone(&dependencies.database),
            problems: Arc::clone(&dependencies.problems),
            work: dependencies.work.clone(),
            has_compose: AtomicBool::new(false),
            changes: Arc::default(),
        }
    }

    /// Starts background work. Called once, inside the async runtime.
    pub fn start(self: &Arc<Self>) {
        tokio::spawn(monitor::run(Arc::clone(self)));
    }

    /// Runs on a thread that may block.
    pub fn handle(&self, context: &Context<'_>, request: Request) -> Result<Response, AgentError> {
        match request {
            Request::ChangeContainer { name, change } => {
                self.change_container(context, &name, change)
            }
            Request::RemoveContainer { name, typed } => {
                check_name(&name)?;
                self.destroy(context, "container", &name, &typed)
            }
            Request::RemoveImage { id } => self.remove_image(context, &id),
            Request::RemoveVolume { name, typed } => {
                check_name(&name)?;
                self.destroy(context, "volume", &name, &typed)
            }
            Request::RemoveNetwork { name } => {
                check_name(&name)?;
                self.perform(context, &format!("remove network {name}"), || {
                    Ok(self.api.delete(&format!("/networks/{name}"))?)
                })
            }
            Request::Stack { name } => self.describe_stack(name).map(Response::Stack),
            Request::StackFiles { name } => {
                self.stacks()?.read_files(&name).map(Response::StackFiles)
            }
            Request::CreateStack {
                name,
                text,
                variables,
            } => {
                let created = self.refuse_if_in_use(&name).and_then(|()| {
                    self.stacks()?
                        .create(context.actor, &name, &text, &variables)
                });
                context.record(&format!("create stack {name}"), &created);
                self.changed();
                created.map(|()| Response::StackSaved(StackSaved { name }))
            }
            Request::ImportStack { path } => self.import(context, &path),
            Request::SaveCompose {
                name,
                original,
                text,
            } => {
                self.stacks()?
                    .save_compose(context.actor, &name, &original, &text)?;
                self.changed();
                Ok(Response::Done)
            }
            Request::SaveVariables {
                name,
                original,
                variables,
            } => {
                self.stacks()?.save_variables(
                    context.actor,
                    &name,
                    original.as_ref(),
                    &variables,
                )?;
                self.changed();
                Ok(Response::Done)
            }
            Request::RunStack { name, action } => self.run_stack(context, &name, action),
            Request::RemoveStack {
                name,
                volumes,
                typed,
            } => self.remove_stack(context, &name, volumes, &typed),
            Request::ForgetStack { name } => {
                self.perform(context, &format!("stop managing stack {name}"), || {
                    self.stacks()?.path(&name)?;
                    Ok(self.stacks()?.forget(&name)?)
                })
            }
            Request::SetStacksFolder { path } => {
                self.perform(context, &format!("put new stacks in {path}"), || {
                    self.stacks()?.set_folder(&path)
                })
            }
        }
    }

    /// Dropped as soon as the browser leaves or the session ends.
    pub async fn stream(
        self: &Arc<Self>,
        _username: &str,
        request: StreamRequest,
        channel: StreamChannel,
    ) -> Result<(), StreamError> {
        let StreamChannel {
            mut sender,
            receiver,
        } = channel;
        let work = async {
            match request {
                StreamRequest::Overview => self.stream_overview(&mut sender).await,
                StreamRequest::Logs { container } => {
                    if check_name(&container).is_err() {
                        return Ok(());
                    }
                    logs::follow(&self.api, &container, &mut sender).await
                }
                StreamRequest::Job { id } => self.stream_job(id, &mut sender).await,
            }
        };

        tokio::select! {
            () = receiver.closed() => Ok(()),
            result = work => result,
        }
    }

    async fn stream_overview(
        self: &Arc<Self>,
        sender: &mut StreamSender,
    ) -> Result<(), StreamError> {
        let mut changes = self.changes.subscribe();

        loop {
            changes.borrow_and_update();
            let docker = Arc::clone(self);
            let overview = task::spawn_blocking(move || docker.overview()).await;
            let Ok(Ok(overview)) = overview else {
                return Ok(());
            };
            sender.send_json(&overview).await?;

            if changes.changed().await.is_err() {
                return Ok(());
            }
            time::sleep(UPDATE_DELAY).await;
        }
    }

    async fn stream_job(&self, id: u64, sender: &mut StreamSender) -> Result<(), StreamError> {
        let Some(mut job) = self.jobs.follow(id) else {
            return Ok(());
        };

        loop {
            let state = job.borrow_and_update().clone();
            sender.send_json(&state).await?;
            if job.changed().await.is_err() {
                return Ok(());
            }
            time::sleep(UPDATE_DELAY).await;
        }
    }

    /// Tells open pages to load everything again.
    fn changed(&self) {
        self.changes.send_replace(());
    }

    fn stacks(&self) -> Result<&Arc<Stacks>, AgentError> {
        self.stacks.as_ref().ok_or(AgentError::Internal)
    }

    /// Makes a change, records it and shows it to open pages.
    fn perform(
        &self,
        context: &Context<'_>,
        phrase: &str,
        change: impl FnOnce() -> Result<(), AgentError>,
    ) -> Result<Response, AgentError> {
        let outcome = change();
        context.record(phrase, &outcome);
        self.changed();

        outcome.map(|()| Response::Done)
    }

    /// Removes a container or a volume, whose data is lost with it.
    fn destroy(
        &self,
        context: &Context<'_>,
        kind: &str,
        name: &str,
        typed: &str,
    ) -> Result<Response, AgentError> {
        self.perform(context, &format!("remove {kind} {name}"), || {
            require_confirmation(typed, name)?;
            let activity = format!("removing {kind} {name}");
            let _guard = self.work.begin(&activity)?;
            record_beginning(context, &activity);

            Ok(self.api.delete(&format!("/{kind}s/{name}"))?)
        })
    }

    fn change_container(
        &self,
        context: &Context<'_>,
        name: &str,
        change: ContainerChange,
    ) -> Result<Response, AgentError> {
        check_name(name)?;
        let verb = match change {
            ContainerChange::Start => "start",
            ContainerChange::Stop => "stop",
            ContainerChange::Restart => "restart",
        };

        self.perform(context, &format!("{verb} container {name}"), || {
            Ok(self.api.post(&format!("/containers/{name}/{verb}"))?)
        })
    }

    /// Removes every tag, because Docker refuses to remove an image with several.
    fn remove_image(&self, context: &Context<'_>, id: &str) -> Result<Response, AgentError> {
        let containers = engine::containers(&self.api)?;
        let image = engine::images(&self.api, &containers)?
            .into_iter()
            .find(|image| image.id == id)
            .ok_or_else(|| AgentError::NotFound("Docker no longer has this image.".to_owned()))?;
        let mut names = image.tags;
        if names.is_empty() {
            names.push(image.id);
        }

        self.perform(context, &format!("remove image {}", names[0]), || {
            if let Some(container) = image.used_by.first() {
                return Err(AgentError::InvalidInput(format!(
                    "Container {container} uses this image. Remove the container first."
                )));
            }
            for name in &names {
                self.api.delete(&format!("/images/{name}"))?;
            }
            Ok(())
        })
    }

    fn engine(&self) -> Engine {
        if self.api.is_reachable() {
            return Engine::Ready;
        }
        if self.program.exists() {
            return Engine::Stopped;
        }

        Engine::Missing
    }

    fn has_compose(&self) -> bool {
        if self.has_compose.load(Ordering::Relaxed) {
            return true;
        }
        let program = self.program.to_string_lossy();
        let has_compose = command::run(&program, &["compose", "version"], VERSION_TIMEOUT).is_ok();
        self.has_compose.store(has_compose, Ordering::Relaxed);

        has_compose
    }

    fn overview(&self) -> Result<Overview, AgentError> {
        let mut overview = Overview {
            engine: self.engine(),
            has_compose: self.has_compose(),
            stacks_folder: self.stacks()?.folder()?,
            containers: Vec::new(),
            images: Vec::new(),
            volumes: Vec::new(),
            networks: Vec::new(),
            stacks: self.stacks()?.managed()?,
            jobs: self.jobs.summaries(),
        };

        if overview.engine == Engine::Ready
            && let Err(error) = self.add_engine_state(&mut overview)
        {
            tracing::warn!("could not read the state of Docker: {error}");
            overview.engine = Engine::Stopped;
        }
        Ok(overview)
    }

    fn add_engine_state(&self, overview: &mut Overview) -> Result<(), ApiError> {
        let containers = engine::containers(&self.api)?;
        overview.images = engine::images(&self.api, &containers)?;
        overview.volumes = engine::volumes(&self.api, &containers)?;
        overview.networks = engine::networks(&self.api, &containers)?;
        add_other_stacks(&mut overview.stacks, &containers);
        overview.containers = containers
            .into_iter()
            .map(|container| container.shown)
            .collect();

        Ok(())
    }

    fn describe_stack(&self, name: String) -> Result<StackDetail, AgentError> {
        let stacks = self.stacks()?;
        let path = stacks.path(&name)?;
        let (text, has_hidden_values) = hidden_values::mask(&files::read(&path)?);
        let variables = files::read(&files::variables_file(&path)).unwrap_or_default();
        let mut volumes = Vec::new();
        if self.engine() == Engine::Ready {
            volumes = engine::stack_volumes(&self.api, &name)?;
        }

        Ok(StackDetail {
            name,
            path: path.display().to_string(),
            text,
            has_hidden_values,
            variable_names: dotenv::read(&variables)
                .into_iter()
                .map(|(name, _)| name)
                .collect(),
            volumes,
        })
    }

    /// Two stacks with one name would replace each other's containers.
    fn refuse_if_in_use(&self, stack: &str) -> Result<(), AgentError> {
        let containers = engine::containers(&self.api)?;
        if !engine::projects(&containers).contains_key(stack) {
            return Ok(());
        }

        Err(AgentError::InvalidInput(format!(
            "There already is a stack called {stack}. Import it, or choose another name."
        )))
    }

    fn import(&self, context: &Context<'_>, typed: &str) -> Result<Response, AgentError> {
        let imported = self.find_and_import(typed);
        context.record(&format!("import the stack in {}", typed.trim()), &imported);
        self.changed();

        imported.map(|name| Response::StackSaved(StackSaved { name }))
    }

    fn find_and_import(&self, typed: &str) -> Result<String, AgentError> {
        let compose_file = files::find_compose_file(typed)?;
        let mut name = self.stacks()?.identify(&compose_file)?;
        let path = compose_file.to_string_lossy();
        let projects = engine::projects(&engine::containers(&self.api)?);

        // The containers can have been started under another name than the file gives.
        let started_as = projects
            .iter()
            .find(|(_, files)| files.as_deref() == Some(&*path));
        if let Some((started_as, _)) = started_as {
            name.clone_from(started_as);
        } else if let Some(Some(other)) = projects.get(&name) {
            return Err(AgentError::InvalidInput(format!(
                "The stack {name} is running from {other}. homepanel can only import that, and \
                 only if it is a single file."
            )));
        }

        self.stacks()?.import(&name, &compose_file)?;
        Ok(name)
    }

    fn run_stack(
        &self,
        context: &Context<'_>,
        name: &str,
        action: StackAction,
    ) -> Result<Response, AgentError> {
        let (verb, activity, steps): (_, _, &[&[&str]]) = match action {
            StackAction::Start => ("start", "starting", &[&["up", "--detach"]]),
            StackAction::Update => (
                "update",
                "updating",
                &[
                    &["pull", "--ignore-buildable"],
                    &["up", "--detach", "--build"],
                ],
            ),
            StackAction::Stop => ("stop", "stopping", &[&["stop"]]),
        };
        let path = self.stacks()?.path(name)?;
        if action != StackAction::Stop {
            files::read(&path)?;
        }
        let compose = Compose::new(&self.program, name, &path);

        self.start_job(
            context,
            StackJob {
                stack: name,
                phrase: format!("{verb} stack {name}"),
                activity: format!("{activity} stack {name}"),
                destroys_data: false,
            },
            move |output| {
                for step in steps {
                    compose.run(output, step)?;
                }
                Ok(())
            },
        )
    }

    fn remove_stack(
        &self,
        context: &Context<'_>,
        name: &str,
        volumes: Vec<String>,
        typed: &str,
    ) -> Result<Response, AgentError> {
        let stacks = Arc::clone(self.stacks()?);
        let path = stacks.path(name)?;
        let checked = self.check_removal(name, &volumes, typed);
        if checked.is_err() {
            context.record(&format!("remove stack {name}"), &checked);
        }
        checked?;

        let mut extent = "and keep its volumes".to_owned();
        if !volumes.is_empty() {
            extent = format!("with volumes {}", volumes.join(", "));
        }
        let job = StackJob {
            stack: name,
            phrase: format!("remove stack {name} {extent}"),
            activity: format!("removing stack {name}"),
            destroys_data: true,
        };
        let compose = Compose::new(&self.program, name, &path);
        let api = self.api.clone();
        let stack = name.to_owned();

        self.start_job(context, job, move |output| {
            compose.run(output, &["down"])?;
            for volume in &volumes {
                match api.delete(&format!("/volumes/{volume}")) {
                    Err(error) if !error.is_not_found() => return Err(error.to_string()),
                    _ => output.line(&format!("Volume {volume} removed")),
                }
            }
            stacks.forget(&stack).map_err(|error| {
                tracing::error!("could not forget a stack: {error}");
                "homepanel could not take the stack off its list.".to_owned()
            })
        })
    }

    /// Even without its volumes, a stack takes the other files in its containers with it.
    fn check_removal(&self, name: &str, volumes: &[String], typed: &str) -> Result<(), AgentError> {
        require_confirmation(typed, name)?;
        if !volumes.is_empty() && engine::stack_volumes(&self.api, name)? != volumes {
            return Err(AgentError::InvalidInput(
                "The volumes of this stack have changed. Look at the list again.".to_owned(),
            ));
        }

        Ok(())
    }

    fn start_job(
        &self,
        context: &Context<'_>,
        job: StackJob<'_>,
        work: impl FnOnce(&JobOutput) -> Result<(), String> + Send + 'static,
    ) -> Result<Response, AgentError> {
        let started = self.try_start_job(context, &job, work);
        if started.is_err() {
            context.record(&job.phrase, &started);
        }
        self.changed();

        started.map(|job| Response::JobStarted(JobStarted { job }))
    }

    fn try_start_job(
        &self,
        context: &Context<'_>,
        job: &StackJob<'_>,
        work: impl FnOnce(&JobOutput) -> Result<(), String> + Send + 'static,
    ) -> Result<u64, AgentError> {
        let guard = self.work.begin(&job.activity)?;
        let hidden = self.stacks()?.hidden_values(job.stack);
        let actor = context.actor.clone();
        let username = context.username.to_owned();
        let session_id = context.session_id;
        let database = Arc::clone(&self.database);
        let changes = Arc::clone(&self.changes);
        let phrase = job.phrase.clone();
        let activity = job.activity.clone();
        let destroys_data = job.destroys_data;

        self.jobs.start(
            &NewJob {
                title: &job.phrase,
                stack: job.stack,
                actor: context.actor,
            },
            Box::new(move |line| hidden.hide(line)),
            move |output| {
                let _guard = guard;
                let context = Context::new(&actor, &username, session_id, &database);
                if destroys_data {
                    record_beginning(&context, &activity);
                }
                let result = work(output);
                context.record(&phrase, &result.clone().map_err(|_| AgentError::Internal));

                result
            },
            move || {
                changes.send_replace(());
            },
        )
    }
}

struct StackJob<'a> {
    stack: &'a str,
    /// Completes "asked to".
    phrase: String,
    /// Completes "The server is busy: ".
    activity: String,
    destroys_data: bool,
}

/// Before the first step that cannot be undone, so that the audit log has it even if the
/// agent does not live to record the result.
fn record_beginning(context: &Context<'_>, activity: &str) {
    context.record(&format!("begin {activity}"), &Ok(()));
}

/// `docker compose` for one stack.
struct Compose {
    program: PathBuf,
    arguments: Vec<String>,
    folder: PathBuf,
}

impl Compose {
    /// Without a usable file, compose finds the containers of the stack by its name.
    /// That is enough to stop or remove it.
    fn new(program: &Path, stack: &str, path: &Path) -> Self {
        let mut arguments: Vec<_> = [
            "compose",
            "--ansi",
            "never",
            "--progress",
            "plain",
            "--project-name",
            stack,
        ]
        .map(str::to_owned)
        .into();
        let mut folder = Path::new("/");
        if files::read(path).is_ok() {
            arguments.extend(["--file".to_owned(), path.display().to_string()]);
            folder = files::folder_of(path);
        }

        Self {
            program: program.to_owned(),
            arguments,
            folder: folder.to_owned(),
        }
    }

    fn run(&self, output: &JobOutput, step: &[&str]) -> Result<(), String> {
        let mut arguments = self.arguments.clone();
        arguments.extend(step.iter().map(|&part| part.to_owned()));

        output.run(&self.program, &arguments, &self.folder)
    }
}

fn add_other_stacks(stacks: &mut Vec<Stack>, containers: &[KnownContainer]) {
    for (name, config_files) in engine::projects(containers) {
        if stacks.iter().any(|stack| stack.name == name) {
            continue;
        }
        stacks.push(Stack {
            name,
            path: config_files.filter(|path| path.starts_with('/') && !path.contains(',')),
            is_managed: false,
            file_error: None,
        });
    }
    stacks.sort_by(|first, second| first.name.cmp(&second.name));
}

/// Docker's own rule for names. It also keeps them from changing the API's address.
fn check_name(name: &str) -> Result<(), AgentError> {
    let starts_well = name.starts_with(|first: char| first.is_ascii_alphanumeric());
    let is_plain = name
        .chars()
        .all(|next| next.is_ascii_alphanumeric() || "_.-".contains(next));
    if starts_well && is_plain && name.len() <= MAX_NAME_BYTES {
        return Ok(());
    }

    Err(AgentError::InvalidInput(
        "This is not a name that Docker uses.".to_owned(),
    ))
}
