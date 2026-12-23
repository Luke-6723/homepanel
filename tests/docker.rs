#![allow(clippy::unwrap_used)]

use std::{
    collections::HashMap,
    fs::{self, Permissions},
    io::{Read, Write},
    os::unix::{
        fs::{MetadataExt, PermissionsExt, symlink},
        net::{UnixListener, UnixStream},
    },
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    thread,
    time::{Duration, Instant},
};

use homepanel_agent::{
    areas::{
        Context, Dependencies,
        docker::{Docker, Tools},
    },
    audit::{self, Actor},
    database::Database,
    problems::ProblemBoard,
    stream::StreamChannel,
};
use homepanel_protocol::{
    AgentError, AuditResult, ProblemKind, SecretText, StreamMessage,
    areas::docker::{
        ContainerChange, Engine, Job, JobStatus, LogMessage, Overview, Request, Response,
        StackAction, StreamRequest, Variable,
    },
    read_frame,
};
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use tempfile::TempDir;
use tokio::time;

const PASSWORD: &str = "hunter2hunter2";

/// Answers the Docker API from a table, and keeps the events connections open.
#[derive(Default)]
struct Daemon {
    answers: Mutex<HashMap<String, (u16, Vec<u8>)>>,
    requests: Mutex<Vec<String>>,
    followers: Mutex<Vec<UnixStream>>,
}

impl Daemon {
    fn listen(self: &Arc<Self>, socket: &Path) {
        let listener = UnixListener::bind(socket).unwrap();
        let daemon = Arc::clone(self);
        thread::spawn(move || {
            for stream in listener.incoming() {
                daemon.answer(stream.unwrap());
            }
        });
    }

    fn answer(&self, mut stream: UnixStream) {
        let mut request = Vec::new();
        while !request.ends_with(b"\r\n\r\n") {
            let mut byte = [0];
            if stream.read(&mut byte).unwrap_or(0) == 0 {
                return;
            }
            request.push(byte[0]);
        }
        let request = String::from_utf8(request).unwrap();
        let mut parts = request.split(' ');
        let method = parts.next().unwrap();
        let path = parts.next().unwrap().trim_start_matches("/v1.43");
        let key = format!("{method} {}", path.split('?').next().unwrap());
        self.requests.lock().unwrap().push(key.clone());

        if key == "GET /events" {
            stream.write_all(b"HTTP/1.0 200 OK\r\n\r\n").unwrap();
            self.followers.lock().unwrap().push(stream);
            return;
        }
        let missing = (404, br#"{"message": "no such thing"}"#.to_vec());
        let answers = self.answers.lock().unwrap();
        let (status, body) = answers.get(&key).unwrap_or(&missing);
        stream
            .write_all(format!("HTTP/1.0 {status} X\r\n\r\n").as_bytes())
            .unwrap();
        stream.write_all(body).unwrap();
    }

    fn set(&self, key: &str, status: u16, body: &Value) {
        self.set_bytes(key, status, body.to_string().into_bytes());
    }

    fn set_bytes(&self, key: &str, status: u16, body: Vec<u8>) {
        self.answers
            .lock()
            .unwrap()
            .insert(key.to_owned(), (status, body));
    }

    fn set_containers(&self, containers: &[(Value, Value)]) {
        let listed: Vec<_> = containers.iter().map(|(listed, _)| listed).collect();
        self.set("GET /containers/json", 200, &json!(listed));
        for (listed, inspected) in containers {
            let id = listed["Id"].as_str().unwrap();
            self.set(&format!("GET /containers/{id}/json"), 200, inspected);
        }
    }

    fn send_event(&self, action: &str, id: &str) {
        let event = json!({"Type": "container", "Action": action, "Actor": {"ID": id}});
        for follower in self.followers.lock().unwrap().iter_mut() {
            writeln!(follower, "{event}").unwrap();
        }
    }

    fn has_request(&self, request: &str) -> bool {
        self.requests
            .lock()
            .unwrap()
            .iter()
            .any(|known| known == request)
    }
}

/// A container of the stack "media", and what inspecting it says.
fn container(name: &str, policy: &str, state: Value) -> (Value, Value) {
    let listed = json!({
        "Id": format!("{name}-id"),
        "Names": [format!("/{name}")],
        "Image": "example:1",
        "ImageID": "sha256:used",
        "Ports": [
            {"IP": "0.0.0.0", "PrivatePort": 80, "PublicPort": 8080, "Type": "tcp"},
            {"IP": "::", "PrivatePort": 80, "PublicPort": 8080, "Type": "tcp"},
            {"PrivatePort": 443, "Type": "tcp"},
        ],
        "Labels": {
            "com.docker.compose.project": "media",
            "com.docker.compose.project.config_files": "/srv/elsewhere/compose.yaml",
        },
        "Mounts": [
            {"Type": "volume", "Name": "anonymous"},
            {"Type": "volume", "Name": "external"},
            {"Type": "bind"},
        ],
        "NetworkSettings": {"Networks": {"media_default": {}}},
    });
    let mut full_state = json!({
        "Status": "running",
        "ExitCode": 0,
        "Error": "",
        "StartedAt": "2026-01-02T03:04:05Z",
        "FinishedAt": "0001-01-01T00:00:00Z",
    });
    for (key, value) in state.as_object().unwrap() {
        full_state[key] = value.clone();
    }
    let inspected = json!({
        "State": full_state,
        "RestartCount": 5,
        "HostConfig": {"RestartPolicy": {"Name": policy, "MaximumRetryCount": 5}},
        "Config": {"Tty": false},
    });

    (listed, inspected)
}

struct Fixture {
    folder: TempDir,
    dependencies: Dependencies,
    daemon: Arc<Daemon>,
    docker: Arc<Docker>,
    database: Arc<Database>,
    problems: Arc<ProblemBoard>,
}

impl Fixture {
    fn new() -> Self {
        let folder = TempDir::new().unwrap();
        let daemon = Arc::new(Daemon::default());
        daemon.listen(&folder.path().join("docker.sock"));
        daemon.set_containers(&[]);
        daemon.set("GET /images/json", 200, &json!([]));
        daemon.set("GET /volumes", 200, &json!({"Volumes": null}));
        daemon.set("GET /networks", 200, &json!([]));

        Self::with_program(folder, daemon, "tests/fixtures/fake-docker")
    }

    fn with_program(folder: TempDir, daemon: Arc<Daemon>, program: &str) -> Self {
        let database = Arc::new(Database::open(&folder.path().join("test.db")).unwrap());
        let mut dependencies = Dependencies::new(Arc::clone(&database), folder.path());
        dependencies.docker_tools = Tools {
            socket: folder.path().join("docker.sock"),
            program: Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../..")
                .join(program),
        };
        let fixture = Self {
            daemon,
            docker: Arc::new(Docker::new(&dependencies)),
            problems: Arc::clone(&dependencies.problems),
            dependencies,
            database,
            folder,
        };
        let path = fixture.path("stacks").display().to_string();
        fixture.call(Request::SetStacksFolder { path }).unwrap();

        fixture
    }

    fn restart_agent(&mut self) {
        self.docker = Arc::new(Docker::new(&self.dependencies));
    }

    /// A stack whose next step takes until `release`.
    fn create_held(&self, name: &str) {
        self.create(name, "services: {} # hold\n").unwrap();
    }

    fn release(&self, name: &str) {
        let file = self.path("stacks").join(name).join("compose.yaml");
        fs::write(file, "services: {}\n").unwrap();
    }

    fn remove_stack(&self, volumes: &[&str], typed: &str) -> Result<Response, AgentError> {
        self.call(Request::RemoveStack {
            name: "media".to_owned(),
            volumes: volumes.iter().map(|&volume| volume.to_owned()).collect(),
            typed: typed.to_owned(),
        })
    }

    /// The newest first.
    fn audit(&self) -> Vec<(String, AuditResult)> {
        let page = audit::list(&self.database.lock(), None, 0).unwrap();
        let entries = page.entries.into_iter();

        entries.map(|entry| (entry.target, entry.result)).collect()
    }

    fn path(&self, rest: &str) -> PathBuf {
        fs::canonicalize(self.folder.path()).unwrap().join(rest)
    }

    fn call(&self, request: Request) -> Result<Response, AgentError> {
        let actor = Actor {
            username: Some("alice".to_owned()),
            client_address: "192.0.2.1".to_owned(),
        };

        self.docker
            .handle(&Context::new(&actor, "alice", 1, &self.database), request)
    }

    fn create(&self, name: &str, text: &str) -> Result<Response, AgentError> {
        self.call(Request::CreateStack {
            name: name.to_owned(),
            text: SecretText::new(text.to_owned()),
            variables: vec![variable("PASS", PASSWORD)],
        })
    }

    fn import(&self, path: &Path) -> Result<Response, AgentError> {
        self.call(Request::ImportStack {
            path: path.display().to_string(),
        })
    }

    async fn open(&self, request: StreamRequest) -> tokio::net::UnixStream {
        let (ours, theirs) = tokio::net::UnixStream::pair().unwrap();
        let docker = Arc::clone(&self.docker);
        tokio::spawn(async move {
            docker
                .stream("alice", request, StreamChannel::new(theirs))
                .await
        });

        ours
    }

    async fn overview(&self) -> Overview {
        next(&mut self.open(StreamRequest::Overview).await).await
    }

    async fn finished_job(&self, response: Response) -> Job {
        let Response::JobStarted(started) = response else {
            panic!("expected a job, got {response:?}");
        };
        let mut stream = self.open(StreamRequest::Job { id: started.job }).await;

        loop {
            let job: Job = next(&mut stream).await;
            if job.summary.status != JobStatus::Running {
                return job;
            }
        }
    }

    fn last_audit(&self) -> (String, AuditResult) {
        self.audit().remove(0)
    }

    fn assert_no_secret_recorded(&self) {
        let page = audit::list(&self.database.lock(), None, 0).unwrap();

        assert!(!format!("{:?}", page.entries).contains(PASSWORD));
    }
}

async fn next<T: DeserializeOwned>(stream: &mut tokio::net::UnixStream) -> T {
    let message = time::timeout(Duration::from_secs(10), read_frame(stream))
        .await
        .unwrap()
        .unwrap();
    let StreamMessage::Text(text) = message else {
        panic!("expected text");
    };

    serde_json::from_str(&text).unwrap()
}

fn variable(name: &str, value: &str) -> Variable {
    Variable {
        name: name.to_owned(),
        value: SecretText::new(value.to_owned()),
    }
}

fn secret(text: &str) -> SecretText {
    SecretText::new(text.to_owned())
}

fn mode(path: &Path) -> u32 {
    fs::metadata(path).unwrap().mode() & 0o777
}

async fn wait_until(is_met: impl Fn() -> bool) {
    let started = Instant::now();
    while !is_met() {
        assert!(
            started.elapsed() < Duration::from_secs(10),
            "waited too long"
        );
        time::sleep(Duration::from_millis(20)).await;
    }
}

#[tokio::test]
async fn the_overview_lists_everything_and_what_uses_it() {
    let fixture = Fixture::new();
    fixture.daemon.set_containers(&[container(
        "web",
        "always",
        json!({"Health": {"Status": "unhealthy"}}),
    )]);
    fixture.daemon.set(
        "GET /images/json",
        200,
        &json!([
            {"Id": "sha256:used", "RepoTags": ["example:1"], "Size": 1000, "Created": 1},
            {"Id": "sha256:free", "RepoTags": ["<none>:<none>"], "Size": 5, "Created": 2},
        ]),
    );
    fixture.daemon.set(
        "GET /volumes",
        200,
        &json!({"Volumes": [{"Name": "external", "Labels": null}]}),
    );
    fixture.daemon.set(
        "GET /networks",
        200,
        &json!([
            {"Name": "host", "Driver": "host", "IPAM": {"Config": null}},
            {"Name": "media_default", "Driver": "bridge",
             "IPAM": {"Config": [{"Subnet": "198.51.100.0/24"}]}},
        ]),
    );

    let overview = fixture.overview().await;

    assert_eq!(overview.engine, Engine::Ready);
    let web = &overview.containers[0];
    assert_eq!(web.name, "web");
    assert_eq!(web.ports, ["443/tcp", "8080 to 80/tcp"]);
    assert!(web.is_unhealthy);
    assert_eq!(web.finished_at, None);
    assert_eq!(overview.images[0].tags, [""; 0]);
    assert_eq!(overview.images[1].used_by, ["web"]);
    assert_eq!(overview.volumes[0].used_by, ["web"]);
    assert!(overview.networks[0].is_built_in);
    assert_eq!(overview.networks[1].used_by, ["web"]);
    assert_eq!(overview.networks[1].subnets, ["198.51.100.0/24"]);
    let stack = &overview.stacks[0];
    assert_eq!((stack.name.as_str(), stack.is_managed), ("media", false));
}

#[tokio::test]
async fn docker_that_is_missing_or_stopped_is_told_apart() {
    let absent = Arc::new(Daemon::default());
    let stopped = Fixture::with_program(
        TempDir::new().unwrap(),
        Arc::clone(&absent),
        "tests/fixtures/fake-docker",
    );
    let missing = Fixture::with_program(TempDir::new().unwrap(), absent, "tests/no-docker");

    assert_eq!(stopped.overview().await.engine, Engine::Stopped);
    assert_eq!(missing.overview().await.engine, Engine::Missing);
}

#[test]
fn a_container_is_changed_through_the_api_and_recorded() {
    let fixture = Fixture::new();
    fixture
        .daemon
        .set("POST /containers/web/restart", 204, &Value::Null);
    let restart = |name: &str| {
        fixture.call(Request::ChangeContainer {
            name: name.to_owned(),
            change: ContainerChange::Restart,
        })
    };

    restart("web").unwrap();
    assert_eq!(
        fixture.last_audit(),
        ("restart container web".to_owned(), AuditResult::Succeeded)
    );

    assert!(matches!(restart("gone"), Err(AgentError::NotFound(_))));
    assert_eq!(fixture.last_audit().1, AuditResult::Failed);
    for name in ["../volumes/x", "a?force=1", "-x", ""] {
        assert!(matches!(restart(name), Err(AgentError::InvalidInput(_))));
    }
}

#[test]
fn removing_data_needs_its_name() {
    let fixture = Fixture::new();
    fixture
        .daemon
        .set("DELETE /volumes/data", 204, &Value::Null);
    fixture.daemon.set(
        "DELETE /containers/web",
        409,
        &json!({"message": "it is running"}),
    );
    let remove_volume = |typed: &str| {
        fixture.call(Request::RemoveVolume {
            name: "data".to_owned(),
            typed: typed.to_owned(),
        })
    };

    assert!(remove_volume("dat").is_err());
    assert!(!fixture.daemon.has_request("DELETE /volumes/data"));
    remove_volume("data").unwrap();
    assert!(fixture.daemon.has_request("DELETE /volumes/data"));
    let audit = fixture.audit();
    assert_eq!(audit[0].0, "remove volume data");
    assert_eq!(audit[1].0, "begin removing volume data");
    assert_eq!(audit[2].1, AuditResult::Failed);

    let refused = fixture.call(Request::RemoveContainer {
        name: "web".to_owned(),
        typed: "web".to_owned(),
    });
    assert_eq!(
        refused.unwrap_err(),
        AgentError::ToolFailed {
            message: "Docker could not do this.".to_owned(),
            detail: "it is running".to_owned(),
        }
    );
}

#[test]
fn an_image_in_use_stays_and_a_free_one_loses_every_tag() {
    let fixture = Fixture::new();
    fixture
        .daemon
        .set_containers(&[container("web", "no", json!({}))]);
    fixture.daemon.set(
        "GET /images/json",
        200,
        &json!([
            {"Id": "sha256:used", "RepoTags": ["example:1"], "Size": 1, "Created": 1},
            {"Id": "sha256:free", "RepoTags": ["free:1", "free:2"], "Size": 1, "Created": 1},
        ]),
    );
    fixture.daemon.set("DELETE /images/free:1", 200, &json!([]));
    fixture.daemon.set("DELETE /images/free:2", 200, &json!([]));
    let remove = |id: &str| fixture.call(Request::RemoveImage { id: id.to_owned() });

    assert!(matches!(
        remove("sha256:used"),
        Err(AgentError::InvalidInput(_))
    ));
    remove("sha256:free").unwrap();

    assert!(!fixture.daemon.has_request("DELETE /images/example:1"));
    assert!(fixture.daemon.has_request("DELETE /images/free:2"));
}

#[test]
fn a_new_stack_gets_private_files() {
    let fixture = Fixture::new();

    fixture.create("media", "services: {}\n").unwrap();

    let folder = fixture.path("stacks/media");
    assert_eq!(
        fs::read_to_string(folder.join("compose.yaml")).unwrap(),
        "services: {}\n"
    );
    assert_eq!(
        fs::read_to_string(folder.join(".env")).unwrap(),
        format!("PASS={PASSWORD}\n")
    );
    assert_eq!(mode(&folder.join("compose.yaml")), 0o600);
    assert_eq!(mode(&folder.join(".env")), 0o600);
    assert_eq!(mode(&folder), 0o700);
    assert_eq!(fixture.last_audit().0, "create stack media");
    fixture.assert_no_secret_recorded();
}

#[test]
fn a_new_stack_that_is_not_valid_leaves_nothing_behind() {
    let fixture = Fixture::new();
    let text = format!("environment:\n  PASS: broken {PASSWORD}\n");

    let error = fixture.create("media", &text).unwrap_err();

    assert!(format!("{error:?}").contains("(hidden)"));
    assert!(!format!("{error:?}").contains(PASSWORD));
    assert!(!fixture.path("stacks/media").exists());
    fixture.create("media", "services: {}\n").unwrap();
}

#[test]
fn a_new_stack_never_takes_over_a_folder_or_name() {
    let fixture = Fixture::new();
    fs::create_dir_all(fixture.path("stacks/taken")).unwrap();
    fs::write(fixture.path("stacks/taken/.env"), "KEEP=1\n").unwrap();
    fixture
        .daemon
        .set_containers(&[container("web", "always", json!({}))]);

    assert!(fixture.create("taken", "services: {}\n").is_err());
    assert_eq!(
        fs::read_to_string(fixture.path("stacks/taken/.env")).unwrap(),
        "KEEP=1\n"
    );
    assert!(fixture.create("media", "services: {}\n").is_err());
    for name in ["../up", "Upper", "-x", "", "a/b"] {
        assert!(matches!(
            fixture.create(name, "services: {}\n"),
            Err(AgentError::InvalidInput(_))
        ));
    }
}

#[test]
fn an_import_leaves_the_file_as_it_is() {
    let fixture = Fixture::new();
    let path = fixture.path("compose.yml");
    fs::write(&path, "services: {} # mine\n").unwrap();
    fs::set_permissions(&path, Permissions::from_mode(0o644)).unwrap();
    let before = fs::metadata(&path).unwrap();

    let Response::StackSaved(saved) = fixture.import(&path).unwrap() else {
        panic!("expected the stack's name");
    };

    assert_eq!(saved.name, "media");
    let after = fs::metadata(&path).unwrap();
    assert_eq!(fs::read_to_string(&path).unwrap(), "services: {} # mine\n");
    assert_eq!(before.ino(), after.ino());
    assert_eq!(before.mtime_nsec(), after.mtime_nsec());
    assert_eq!(before.mode(), after.mode());
    assert!(fixture.import(&path).is_err());
}

#[test]
fn an_import_refuses_paths_that_are_not_what_they_seem() {
    let fixture = Fixture::new();
    fs::write(fixture.path("secret.txt"), PASSWORD).unwrap();
    symlink(fixture.path("secret.txt"), fixture.path("link.yaml")).unwrap();
    fs::create_dir(fixture.path("folder.yaml")).unwrap();
    fs::write(fixture.path("large.yaml"), vec![b' '; 200 * 1024]).unwrap();

    for path in [
        "link.yaml",
        "folder.yaml",
        "large.yaml",
        "missing.yaml",
        "x/../link.yaml",
    ] {
        let error = fixture.import(&fixture.path(path)).unwrap_err();
        assert!(
            matches!(error, AgentError::InvalidInput(_)),
            "{path}: {error:?}"
        );
    }
    assert!(fixture.import(Path::new("compose.yaml")).is_err());
}

#[test]
fn an_import_does_not_take_the_name_of_another_running_stack() {
    let fixture = Fixture::new();
    fixture
        .daemon
        .set_containers(&[container("web", "always", json!({}))]);
    let path = fixture.path("compose.yaml");
    fs::write(&path, "services: {}\n").unwrap();

    let error = fixture.import(&path).unwrap_err();

    assert!(format!("{error:?}").contains("/srv/elsewhere/compose.yaml"));
}

#[test]
fn a_link_put_in_place_of_a_stack_is_not_followed() {
    let fixture = Fixture::new();
    fixture.create("media", "services: {}\n").unwrap();
    let compose = fixture.path("stacks/media/compose.yaml");
    let victim = fixture.path("victim");
    fs::write(&victim, PASSWORD).unwrap();
    fs::remove_file(&compose).unwrap();
    symlink(&victim, &compose).unwrap();

    let name = "media".to_owned();
    assert!(
        fixture
            .call(Request::StackFiles { name: name.clone() })
            .is_err()
    );
    let saved = fixture.call(Request::SaveCompose {
        name,
        original: secret(PASSWORD),
        text: secret("services: {}\n"),
    });

    assert!(saved.is_err());
    assert_eq!(fs::read_to_string(&victim).unwrap(), PASSWORD);

    fs::rename(fixture.path("stacks/media"), fixture.path("moved")).unwrap();
    fs::remove_file(fixture.path("moved/compose.yaml")).unwrap();
    fs::write(fixture.path("moved/compose.yaml"), "services: {}\n").unwrap();
    symlink(fixture.path("moved"), fixture.path("stacks/media")).unwrap();
    let name = "media".to_owned();
    assert!(fixture.call(Request::StackFiles { name }).is_err());
}

#[test]
fn a_compose_file_is_checked_before_it_is_saved() {
    let fixture = Fixture::new();
    fixture.create("media", "services: {}\n").unwrap();
    let compose = fixture.path("stacks/media/compose.yaml");
    let save = |original: &str, text: &str| {
        fixture.call(Request::SaveCompose {
            name: "media".to_owned(),
            original: secret(original),
            text: secret(text),
        })
    };

    let broken = format!("environment:\n  PASS: broken {PASSWORD}\n");
    let error = save("services: {}\n", &broken).unwrap_err();
    assert!(matches!(error, AgentError::ChangeFailed { .. }));
    assert!(!format!("{error:?}").contains(PASSWORD));
    assert_eq!(fs::read_to_string(&compose).unwrap(), "services: {}\n");

    save("services: {}\n", "services: {} # new\n").unwrap();
    assert_eq!(
        fs::read_to_string(&compose).unwrap(),
        "services: {} # new\n"
    );

    fs::write(&compose, format!("environment:\n  PASS: {PASSWORD}\n")).unwrap();
    let error = save("services: {} # new\n", "services: {}\n").unwrap_err();
    let AgentError::ChangedOutside { difference, .. } = error else {
        panic!("expected a conflict, got {error:?}");
    };
    assert!(difference.contains("+  PASS: (hidden)"));
    fixture.assert_no_secret_recorded();
}

#[test]
fn values_are_hidden_until_asked_for_and_can_be_changed() {
    let fixture = Fixture::new();
    let text = format!("environment:\n  PASS: {PASSWORD}\n");
    fixture.create("media", &text).unwrap();
    let name = || "media".to_owned();

    let Response::Stack(detail) = fixture.call(Request::Stack { name: name() }).unwrap() else {
        panic!("expected a stack");
    };
    assert!(!format!("{detail:?}").contains(PASSWORD));
    assert_eq!(detail.variable_names, ["PASS"]);
    let Response::StackFiles(files) = fixture.call(Request::StackFiles { name: name() }).unwrap()
    else {
        panic!("expected the files");
    };
    assert_eq!(files.variables[0].value.expose(), PASSWORD);
    assert!(!format!("{files:?}").contains(PASSWORD));

    let save = |variables: Vec<Variable>| {
        fixture.call(Request::SaveVariables {
            name: name(),
            original: files.variables_text.clone(),
            variables,
        })
    };
    assert!(save(vec![variable("A", "1"), variable("A", "2")]).is_err());
    assert!(save(vec![variable("not a name", "1")]).is_err());
    save(vec![variable("PASS", "it's new"), variable("MORE", "1")]).unwrap();
    assert_eq!(
        fs::read_to_string(fixture.path("stacks/media/.env")).unwrap(),
        "PASS=\"it's new\"\nMORE=1\n"
    );
    assert!(matches!(
        save(Vec::new()),
        Err(AgentError::ChangedOutside { .. })
    ));
    fixture.assert_no_secret_recorded();
}

#[tokio::test]
async fn a_stack_starts_in_the_background_and_hides_values_in_its_output() {
    let fixture = Fixture::new();
    fixture.create("media", "services: {}\n").unwrap();

    let started = fixture.call(Request::RunStack {
        name: "media".to_owned(),
        action: StackAction::Update,
    });
    let job = fixture.finished_job(started.unwrap()).await;

    assert_eq!(job.summary.status, JobStatus::Succeeded);
    assert!(job.output.contains("Container started with PASS=(hidden)"));
    let calls = fs::read_to_string(fixture.path("stacks/media.calls")).unwrap();
    let steps: Vec<_> = calls
        .lines()
        .filter_map(|call| call.split_once("compose.yaml "))
        .map(|(_, step)| step)
        .collect();
    assert_eq!(steps, ["pull --ignore-buildable", "up --detach --build"]);
    wait_until(|| fixture.last_audit().0 == "update stack media").await;
    assert_eq!(fixture.last_audit().1, AuditResult::Succeeded);
}

#[tokio::test]
async fn a_failed_job_says_so() {
    let fixture = Fixture::new();
    fixture.create("media", "services: {}\n").unwrap();
    fs::write(fixture.path("stacks/media/compose.yaml"), "broken: yes\n").unwrap();

    let started = fixture.call(Request::RunStack {
        name: "media".to_owned(),
        action: StackAction::Start,
    });
    let job = fixture.finished_job(started.unwrap()).await;

    assert_eq!(job.summary.status, JobStatus::Failed);
    assert!(job.output.contains("broken: yes"));
    wait_until(|| fixture.last_audit() == ("start stack media".to_owned(), AuditResult::Failed))
        .await;
}

#[tokio::test]
async fn removing_a_stack_keeps_its_volumes_unless_each_is_named() {
    let fixture = Fixture::new();
    fixture.create("media", "services: {}\n").unwrap();
    fixture
        .daemon
        .set_containers(&[container("web", "always", json!({}))]);
    fixture.daemon.set(
        "GET /volumes",
        200,
        &json!({"Volumes": [
            {"Name": "media_data", "Labels": {"com.docker.compose.project": "media"}},
            {"Name": "anonymous", "Labels": {"com.docker.volume.anonymous": ""}},
            {"Name": "external", "Labels": null},
            {"Name": "other_data", "Labels": {"com.docker.compose.project": "other"}},
        ]}),
    );
    fixture
        .daemon
        .set("DELETE /volumes/media_data", 204, &Value::Null);
    fixture
        .daemon
        .set("DELETE /volumes/anonymous", 204, &Value::Null);
    let remove = |volumes: &[&str], typed: &str| fixture.remove_stack(volumes, typed);

    let Response::Stack(detail) = fixture
        .call(Request::Stack {
            name: "media".to_owned(),
        })
        .unwrap()
    else {
        panic!("expected a stack");
    };
    assert_eq!(detail.volumes, ["anonymous", "media_data"]);
    assert!(remove(&["anonymous", "media_data"], "").is_err());
    assert!(remove(&["media_data"], "media").is_err());
    assert!(!fixture.daemon.has_request("DELETE /volumes/media_data"));

    let job = fixture.finished_job(remove(&[], "media").unwrap()).await;
    assert_eq!(job.summary.status, JobStatus::Succeeded);
    assert!(!fixture.daemon.has_request("DELETE /volumes/media_data"));
    assert!(fixture.path("stacks/media/compose.yaml").exists());

    fixture.daemon.set_containers(&[]);
    fixture
        .import(&fixture.path("stacks/media/compose.yaml"))
        .unwrap();
    fixture
        .daemon
        .set_containers(&[container("web", "always", json!({}))]);
    let all = ["anonymous", "media_data"];
    let job = fixture.finished_job(remove(&all, "media").unwrap()).await;
    assert_eq!(job.summary.status, JobStatus::Succeeded);
    assert!(fixture.daemon.has_request("DELETE /volumes/media_data"));
    assert!(fixture.daemon.has_request("DELETE /volumes/anonymous"));
    assert!(!fixture.daemon.has_request("DELETE /volumes/external"));
}

#[test]
fn a_stack_without_volumes_needs_its_name_too() {
    let fixture = Fixture::new();
    fixture.create("media", "services: {}\n").unwrap();

    for typed in ["", "Media", "media "] {
        let refused = fixture.remove_stack(&[], typed);
        assert!(matches!(refused, Err(AgentError::InvalidInput(_))));
        assert_eq!(
            fixture.last_audit(),
            ("remove stack media".to_owned(), AuditResult::Failed)
        );
    }

    let calls = fs::read_to_string(fixture.path("stacks/media.calls")).unwrap();
    assert!(!calls.contains(" down"));
}

#[tokio::test]
async fn a_running_job_keeps_restarts_away_and_is_recorded_first() {
    let fixture = Fixture::new();
    fixture.create_held("media");
    let work = &fixture.dependencies.work;

    let started = fixture.remove_stack(&[], "media").unwrap();
    let AgentError::InvalidInput(message) = work
        .begin_disruptive("restarting the server")
        .err()
        .unwrap()
    else {
        panic!("expected the reason");
    };
    assert!(message.contains("removing stack media"));
    wait_until(|| fixture.last_audit().0 == "begin removing stack media").await;

    fixture.release("media");
    let job = fixture.finished_job(started).await;
    assert_eq!(job.summary.status, JobStatus::Succeeded);
    assert_eq!(
        fixture.last_audit(),
        (
            "remove stack media and keep its volumes".to_owned(),
            AuditResult::Succeeded
        )
    );
    assert!(work.begin_disruptive("restarting the server").is_ok());
}

#[tokio::test]
async fn no_job_starts_while_the_agent_may_be_restarted() {
    let fixture = Fixture::new();
    fixture.create("media", "services: {}\n").unwrap();
    let installation = fixture
        .dependencies
        .work
        .begin_disruptive("installing packages")
        .unwrap();
    let start = || {
        fixture.call(Request::RunStack {
            name: "media".to_owned(),
            action: StackAction::Start,
        })
    };

    let Err(AgentError::InvalidInput(message)) = start() else {
        panic!("expected a refusal");
    };
    assert!(message.contains("installing packages"));
    assert_eq!(
        fixture.last_audit(),
        ("start stack media".to_owned(), AuditResult::Failed)
    );
    assert!(fixture.remove_stack(&[], "media").is_err());

    drop(installation);
    fixture.finished_job(start().unwrap()).await;
}

#[tokio::test]
async fn a_job_that_ended_with_the_agent_is_called_interrupted() {
    let mut fixture = Fixture::new();
    let start = |fixture: &Fixture| {
        let request = Request::RunStack {
            name: "media".to_owned(),
            action: StackAction::Start,
        };
        fixture.call(request).unwrap()
    };
    fixture.create_held("media");
    start(&fixture);

    fixture.restart_agent();
    fixture.restart_agent();

    let jobs = fixture.overview().await.jobs;
    assert_eq!(jobs.len(), 1);
    assert_eq!(jobs[0].status, JobStatus::Interrupted);
    assert_eq!(jobs[0].stack.as_deref(), Some("media"));
    assert_eq!(jobs[0].title, "start stack media");
    let audit = fixture.audit();
    assert_eq!(
        audit[0],
        ("start stack media".to_owned(), AuditResult::Failed)
    );
    assert_eq!(audit[1].0, "create stack media", "recorded once");

    fixture.release("media");
    let again = start(&fixture);
    fixture.finished_job(again).await;
    fixture.restart_agent();
    assert!(fixture.overview().await.jobs.is_empty());
}

#[tokio::test]
async fn a_log_is_cut_into_clean_lines() {
    let fixture = Fixture::new();
    let (_, inspected) = container("web", "no", json!({}));
    fixture
        .daemon
        .set("GET /containers/web/json", 200, &inspected);
    let mut log = Vec::new();
    for part in ["\u{1b}[31mred\u{1b}[0m\nhalf", " line\nlast"] {
        log.extend([1, 0, 0, 0]);
        log.extend(u32::try_from(part.len()).unwrap().to_be_bytes());
        log.extend(part.as_bytes());
    }
    fixture
        .daemon
        .set_bytes("GET /containers/web/logs", 200, log);
    let mut stream = fixture
        .open(StreamRequest::Logs {
            container: "web".to_owned(),
        })
        .await;

    let mut lines = Vec::new();
    while lines.len() < 3 {
        let LogMessage::Lines(more) = next(&mut stream).await else {
            panic!("expected lines");
        };
        lines.extend(more);
    }

    assert_eq!(lines, ["red", "half line", "last"]);
}

#[tokio::test]
async fn only_containers_that_should_run_are_problems() {
    let fixture = Fixture::new();
    let mut running = container("running", "always", json!({}));
    running.1["RestartCount"] = json!(0);
    let exited = |code: i64| json!({"Status": "exited", "ExitCode": code});
    fixture.daemon.set_containers(&[
        container(
            "crashing",
            "always",
            json!({"Status": "restarting", "ExitCode": 1}),
        ),
        container("gave-up", "on-failure", exited(1)),
        container("finished", "on-failure", exited(0)),
        container("stopped", "always", exited(137)),
        container("once", "no", exited(1)),
        running,
        container(
            "refused",
            "unless-stopped",
            json!({"Status": "created", "Error": "port is taken"}),
        ),
    ]);
    fixture.docker.start();

    wait_until(|| !fixture.problems.all().is_empty()).await;

    let problems = fixture.problems.all();
    let subjects: Vec<_> = problems
        .iter()
        .map(|problem| problem.subject.as_str())
        .collect();
    assert_eq!(subjects, ["crashing", "gave-up", "refused"]);
    assert!(
        problems
            .iter()
            .all(|problem| problem.kind == ProblemKind::StoppedContainer)
    );
}

#[tokio::test]
async fn an_event_updates_the_problems_unless_the_user_stopped_it() {
    let fixture = Fixture::new();
    fixture.docker.start();
    wait_until(|| fixture.daemon.has_request("GET /containers/json")).await;
    let gave_up = json!({"Status": "exited", "ExitCode": 143});
    fixture
        .daemon
        .set_containers(&[container("web", "on-failure", gave_up)]);

    fixture.daemon.send_event("die", "web-id");
    wait_until(|| fixture.problems.all().len() == 1).await;

    fixture.daemon.send_event("stop", "web-id");
    wait_until(|| fixture.problems.all().is_empty()).await;
}

#[tokio::test]
async fn a_container_that_keeps_stopping_is_a_problem_while_it_runs() {
    let fixture = Fixture::new();
    let mut looping = container("web", "always", json!({}));
    fixture.daemon.set_containers(&[looping.clone()]);
    fixture.docker.start();
    wait_until(|| fixture.daemon.has_request("GET /containers/web-id/json")).await;
    // Nobody knows yet whether it is fine, so an older problem must not end.
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(fixture.problems.by_area().is_empty());

    looping.1["RestartCount"] = json!(6);
    fixture.daemon.set_containers(&[looping]);
    fixture.daemon.send_event("die", "web-id");

    wait_until(|| fixture.problems.all().len() == 1).await;
}

#[tokio::test]
async fn an_update_does_not_end_a_problem_at_once() {
    let fixture = Fixture::new();
    let failing = container(
        "web",
        "always",
        json!({"Status": "restarting", "ExitCode": 1}),
    );
    fixture.daemon.set_containers(&[failing]);
    fixture.docker.start();
    wait_until(|| fixture.problems.all().len() == 1).await;

    let mut updated = container("web", "always", json!({}));
    updated.0["Id"] = json!("new-id");
    updated.1["RestartCount"] = json!(0);
    fixture.daemon.set_containers(&[updated]);
    fixture.daemon.send_event("start", "new-id");
    wait_until(|| fixture.daemon.has_request("GET /containers/new-id/json")).await;
    tokio::time::sleep(Duration::from_millis(300)).await;

    assert_eq!(fixture.problems.all().len(), 1);
}
