use std::{io, net::IpAddr, path::Path, sync::Arc, time::Duration};

use homepanel_protocol::{
    AgentError, FrameError, Reply, Request, RequestEnvelope, Response, SessionToken, read_frame,
    write_frame,
};
use tokio::{net::UnixStream, time};

const TIMEOUT: Duration = Duration::from_secs(30);

#[derive(Debug, thiserror::Error)]
pub enum CallError {
    #[error("the agent refused the request: {0:?}")]
    Agent(AgentError),
    #[error("the agent cannot be reached: {0}")]
    Unreachable(#[from] FrameError),
}

#[derive(Clone)]
pub struct AgentClient {
    socket: Arc<Path>,
}

impl AgentClient {
    pub fn new(socket: &Path) -> Self {
        Self {
            socket: socket.into(),
        }
    }

    pub(crate) async fn call(
        &self,
        session: Option<SessionToken>,
        client_address: IpAddr,
        request: Request,
    ) -> Result<Response, CallError> {
        let envelope = RequestEnvelope {
            session,
            client_address,
            request,
        };
        let reply = time::timeout(TIMEOUT, self.exchange(&envelope))
            .await
            .map_err(|error| FrameError::Io(io::Error::from(error)))??;

        match reply {
            Reply::Ok(response) => Ok(response),
            Reply::Error(error) => Err(CallError::Agent(error)),
        }
    }

    async fn exchange(&self, envelope: &RequestEnvelope) -> Result<Reply, FrameError> {
        let mut stream = UnixStream::connect(&*self.socket).await?;
        write_frame(&mut stream, envelope).await?;

        read_frame(&mut stream).await
    }
}
