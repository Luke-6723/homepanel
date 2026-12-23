#![allow(clippy::unwrap_used)]

use std::{os::unix::fs::PermissionsExt, path::PathBuf, sync::Arc};

use homepanel_agent::{
    accounts::LinuxAccounts,
    areas::{Areas, Dependencies},
    database::Database,
    service::Service,
    socket,
};
use homepanel_protocol::{
    AgentError, FrameError, Reply, Request, RequestEnvelope, read_frame, write_frame,
};
use nix::unistd::Uid;
use tempfile::TempDir;
use tokio::net::UnixStream;

fn start_agent(allowed_user: Uid) -> (TempDir, PathBuf) {
    let folder = TempDir::new().unwrap();
    let socket_path = folder.path().join("agent.sock");
    let database = Arc::new(Database::open(&folder.path().join("test.db")).unwrap());
    let areas = Areas::new(Dependencies::new(Arc::clone(&database), folder.path()));
    let service = Arc::new(Service::new(
        Arc::clone(&database),
        Box::new(LinuxAccounts),
        areas,
    ));
    let listener = socket::listen(&socket_path, Uid::current()).unwrap();
    tokio::spawn(socket::serve(listener, service, allowed_user));

    (folder, socket_path)
}

async fn ask(socket_path: &PathBuf) -> Result<Reply, FrameError> {
    let mut stream = UnixStream::connect(socket_path).await?;
    let envelope = RequestEnvelope {
        session: None,
        client_address: [192, 0, 2, 1].into(),
        is_background: false,
        request: Request::GetSettings,
    };
    write_frame(&mut stream, &envelope).await?;

    read_frame(&mut stream).await
}

#[tokio::test]
async fn the_socket_is_private_and_asks_for_a_session() {
    let (_folder, socket_path) = start_agent(Uid::current());

    let mode = socket_path.metadata().unwrap().permissions().mode();
    let reply = ask(&socket_path).await.unwrap();

    assert_eq!(mode & 0o777, 0o600);
    assert!(matches!(reply, Reply::Error(AgentError::SessionRequired)));
}

#[tokio::test]
async fn another_user_gets_no_answer() {
    let other_user = Uid::from_raw(Uid::current().as_raw() + 1);
    let (_folder, socket_path) = start_agent(other_user);

    assert!(ask(&socket_path).await.is_err());
}
