#![allow(clippy::unwrap_used)]

use std::{net::IpAddr, path::PathBuf, sync::Arc, time::Duration};

use homepanel_agent::{
    accounts::{Accounts, PasswordCheck},
    areas::{Areas, Dependencies},
    database::Database,
    problems::ProblemBoard,
    service::Service,
    socket,
};
use homepanel_protocol::{
    AgentError, FrameError, Password, Problem, ProblemKind, Reply, Request, RequestEnvelope,
    Response, SessionToken, Severity, StreamMessage,
    areas::{AreaStreamRequest, metrics::StreamRequest},
    read_frame, write_frame,
};
use nix::unistd::Uid;
use tempfile::TempDir;
use tokio::{net::UnixStream, time};

struct EveryoneIsAdmin;

impl Accounts for EveryoneIsAdmin {
    fn exists(&self, _: &str) -> bool {
        true
    }

    fn check_password(&self, _: &str, _: &Password, _: IpAddr) -> PasswordCheck {
        PasswordCheck::Accepted
    }

    fn is_admin(&self, _: &str) -> bool {
        true
    }
}

struct Panel {
    _folder: TempDir,
    socket_path: PathBuf,
    problems: Arc<ProblemBoard>,
}

impl Panel {
    fn start() -> Self {
        let folder = TempDir::new().unwrap();
        let socket_path = folder.path().join("agent.sock");
        let database = Arc::new(Database::open(&folder.path().join("test.db")).unwrap());
        let dependencies = Dependencies::new(Arc::clone(&database), folder.path());
        let problems = Arc::clone(&dependencies.problems);
        let areas = Areas::new(dependencies);
        let service = Service::new(database, Box::new(EveryoneIsAdmin), areas);
        let listener = socket::listen(&socket_path, Uid::current()).unwrap();
        tokio::spawn(socket::serve(listener, Arc::new(service), Uid::current()));

        Self {
            _folder: folder,
            socket_path,
            problems,
        }
    }

    async fn send(&self, session: Option<SessionToken>, request: Request) -> (Reply, UnixStream) {
        let mut stream = UnixStream::connect(&self.socket_path).await.unwrap();
        let envelope = RequestEnvelope {
            session,
            client_address: [192, 0, 2, 1].into(),
            is_background: false,
            request,
        };
        write_frame(&mut stream, &envelope).await.unwrap();

        (read_frame(&mut stream).await.unwrap(), stream)
    }

    async fn sign_in(&self) -> SessionToken {
        let request = Request::SignIn {
            username: "alice".to_owned(),
            password: Password::new("any".to_owned()),
        };
        let (Reply::Ok(Response::SignedIn { token, .. }), _) = self.send(None, request).await
        else {
            panic!("expected to be signed in");
        };

        token
    }
}

fn open_problems() -> Request {
    Request::OpenStream(AreaStreamRequest::Metrics(StreamRequest::Problems))
}

async fn next_problems(stream: &mut UnixStream) -> Vec<Problem> {
    let StreamMessage::Text(text) = read_frame(stream).await.unwrap() else {
        panic!("expected text");
    };

    serde_json::from_str(&text).unwrap()
}

#[tokio::test]
async fn a_stream_sends_the_current_problems_and_every_change() {
    let panel = Panel::start();
    let token = panel.sign_in().await;
    let problem = Problem {
        kind: ProblemKind::FailedUnit,
        subject: "example.service".to_owned(),
        severity: Severity::Failed,
        title: "example.service failed".to_owned(),
        detail: String::new(),
    };

    let (reply, mut stream) = panel.send(Some(token), open_problems()).await;
    assert!(matches!(reply, Reply::Ok(Response::StreamOpened)));
    assert_eq!(next_problems(&mut stream).await, []);
    panel.problems.publish("services", vec![problem.clone()]);

    assert_eq!(next_problems(&mut stream).await, [problem]);
}

#[tokio::test]
async fn a_stream_needs_a_session_and_stops_with_it() {
    let panel = Panel::start();
    let (refused, _) = panel.send(None, open_problems()).await;
    assert!(matches!(refused, Reply::Error(AgentError::SessionRequired)));

    let token = panel.sign_in().await;
    let (_, mut stream) = panel.send(Some(token.clone()), open_problems()).await;
    next_problems(&mut stream).await;
    panel.send(Some(token), Request::SignOut).await;

    let next: Result<StreamMessage, FrameError> =
        time::timeout(Duration::from_secs(5), read_frame(&mut stream))
            .await
            .unwrap();
    assert!(next.is_err());
}
