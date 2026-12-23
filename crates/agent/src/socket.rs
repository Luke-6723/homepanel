use std::{
    fs::{self, Permissions},
    io,
    os::unix::fs::{PermissionsExt, chown},
    path::Path,
    sync::Arc,
    time::Duration,
};

use homepanel_protocol::{AgentError, FrameError, Reply, RequestEnvelope, read_frame, write_frame};
use nix::unistd::Uid;
use tokio::{
    net::{UnixListener, UnixStream},
    sync::Semaphore,
    task, time,
};

use crate::service::Service;

const MAX_CONNECTIONS: usize = 64;
const READ_TIMEOUT: Duration = Duration::from_secs(10);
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
    let reply = task::spawn_blocking(move || service.handle(envelope))
        .await
        .unwrap_or_else(|error| {
            tracing::error!("request failed: {error}");
            Err(AgentError::Internal)
        });

    write_frame(&mut stream, &to_reply(reply)).await
}

fn to_reply(result: Result<homepanel_protocol::Response, AgentError>) -> Reply {
    match result {
        Ok(response) => Reply::Ok(response),
        Err(error) => Reply::Error(error),
    }
}
