use std::{
    fs::{self, Permissions},
    io,
    os::unix::fs::{PermissionsExt, chown},
    path::Path,
    sync::Arc,
    time::Duration,
};

use homepanel_protocol::{
    AgentError, FrameError, Reply, Request, RequestEnvelope, Response, SessionToken,
    areas::AreaStreamRequest, read_frame, write_frame,
};
use nix::unistd::Uid;
use tokio::{
    net::{UnixListener, UnixStream},
    sync::Semaphore,
    task, time,
};

use crate::{service::Service, sessions::Session, stream::StreamChannel};

const MAX_CONNECTIONS: usize = 256;
const READ_TIMEOUT: Duration = Duration::from_secs(10);
/// How soon an open stream stops after its session ends.
const SESSION_CHECK_INTERVAL: Duration = Duration::from_secs(2);
const ACCEPT_RETRY_DELAY: Duration = Duration::from_millis(100);

/// Opens the socket so that only `allowed_user` can connect. The service manager
/// must run this with a umask of 0077, so that it is never open to others.
pub fn listen(path: &Path, allowed_user: Uid) -> io::Result<UnixListener> {
    if path.exists() {
        fs::remove_file(path)?;
    }

    let listener = UnixListener::bind(path)?;
    fs::set_permissions(path, Permissions::from_mode(0o600))?;
    chown(path, Some(allowed_user.as_raw()), None)?;

    Ok(listener)
}

pub async fn serve(listener: UnixListener, service: Arc<Service>, allowed_user: Uid) {
    let slots = Arc::new(Semaphore::new(MAX_CONNECTIONS));

    loop {
        let Ok(slot) = Arc::clone(&slots).acquire_owned().await else {
            return;
        };
        let stream = match listener.accept().await {
            Ok((stream, _)) => stream,
            Err(error) => {
                tracing::error!("could not accept a connection: {error}");
                time::sleep(ACCEPT_RETRY_DELAY).await;
                continue;
            }
        };
        let service = Arc::clone(&service);

        tokio::spawn(async move {
            if let Err(error) = answer(stream, service, allowed_user).await {
                tracing::warn!("connection dropped: {error}");
            }
            drop(slot);
        });
    }
}

async fn answer(
    mut stream: UnixStream,
    service: Arc<Service>,
    allowed_user: Uid,
) -> Result<(), FrameError> {
    let caller = stream.peer_cred()?.uid();
    if caller != allowed_user.as_raw() {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            format!("user {caller} may not use the agent"),
        )
        .into());
    }

    let envelope: RequestEnvelope = time::timeout(READ_TIMEOUT, read_frame(&mut stream))
        .await
        .map_err(io::Error::from)??;
    if let Request::OpenStream(request) = envelope.request {
        return stream_until_closed(
            stream,
            service,
            envelope.session,
            envelope.is_background,
            request,
        )
        .await;
    }
    let reply = run_blocking(move || service.handle(envelope)).await;

    write_frame(&mut stream, &to_reply(reply)).await
}

async fn stream_until_closed(
    mut stream: UnixStream,
    service: Arc<Service>,
    token: Option<SessionToken>,
    is_background: bool,
    request: AreaStreamRequest,
) -> Result<(), FrameError> {
    let authorizer = Arc::clone(&service);
    let session =
        match run_blocking(move || authorizer.authorize(token.as_ref(), is_background)).await {
            Ok(session) => session,
            Err(error) => return write_frame(&mut stream, &Reply::Error(error)).await,
        };
    write_frame(&mut stream, &Reply::Ok(Response::StreamOpened)).await?;
    let channel = StreamChannel::new(stream);

    tokio::select! {
        result = service.areas().stream(&session.username, request, channel) => {
            // The browser leaving is how most streams end.
            if let Err(error) = result {
                tracing::debug!("stream ended: {error}");
            }
        }
        () = session_ended(&service, &session) => {}
    }

    Ok(())
}

async fn session_ended(service: &Arc<Service>, session: &Session) {
    loop {
        time::sleep(SESSION_CHECK_INTERVAL).await;
        let service = Arc::clone(service);
        let session = session.clone();
        let is_open = task::spawn_blocking(move || service.is_session_open(&session)).await;
        if !is_open.unwrap_or(false) {
            return;
        }
    }
}

async fn run_blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, AgentError> + Send + 'static,
) -> Result<T, AgentError> {
    task::spawn_blocking(work).await.unwrap_or_else(|error| {
        tracing::error!("request failed: {error}");
        Err(AgentError::Internal)
    })
}

fn to_reply(result: Result<Response, AgentError>) -> Reply {
    match result {
        Ok(response) => Reply::Ok(response),
        Err(error) => Reply::Error(error),
    }
}
