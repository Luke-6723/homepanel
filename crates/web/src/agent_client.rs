use std::{io, net::IpAddr, path::Path, sync::Arc, time::Duration};

use homepanel_protocol::{
    AgentError, FrameError, Reply, Request, RequestEnvelope, Response, SessionToken, StreamMessage,
    areas::AreaStreamRequest, read_frame, write_frame,
};
use tokio::{net::UnixStream, sync::mpsc, time};

/// Long enough for a slow change such as restarting a service.
const TIMEOUT: Duration = Duration::from_secs(120);
const STREAM_BUFFER: usize = 32;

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
        is_background: bool,
        request: Request,
    ) -> Result<Response, CallError> {
        let envelope = RequestEnvelope {
            session,
            client_address,
            is_background,
            request,
        };
        let (response, _) = self.exchange(&envelope).await?;

        Ok(response)
    }

    pub(crate) async fn open_stream(
        &self,
        session: Option<SessionToken>,
        client_address: IpAddr,
        is_background: bool,
        request: AreaStreamRequest,
    ) -> Result<AgentStream, CallError> {
        let envelope = RequestEnvelope {
            session,
            client_address,
            is_background,
            request: Request::OpenStream(request),
        };
        let (_, stream) = self.exchange(&envelope).await?;

        Ok(AgentStream::start(stream))
    }

    async fn exchange(
        &self,
        envelope: &RequestEnvelope,
    ) -> Result<(Response, UnixStream), CallError> {
        let exchange = async {
            let mut stream = UnixStream::connect(&*self.socket).await?;
            write_frame(&mut stream, envelope).await?;
            let reply = read_frame(&mut stream).await?;
            Ok::<_, FrameError>((reply, stream))
        };
        let (reply, stream) = time::timeout(TIMEOUT, exchange)
            .await
            .map_err(|error| FrameError::Io(io::Error::from(error)))??;

        match reply {
            Reply::Ok(response) => Ok((response, stream)),
            Reply::Error(error) => Err(CallError::Agent(error)),
        }
    }
}

/// An open stream. Each direction has its own task, because reading or writing a
/// frame must not be cancelled halfway. Dropping this closes the stream.
pub(crate) struct AgentStream {
    pub from_agent: mpsc::Receiver<StreamMessage>,
    pub to_agent: mpsc::Sender<StreamMessage>,
}

impl AgentStream {
    fn start(stream: UnixStream) -> Self {
        let (mut reader, mut writer) = stream.into_split();
        let (from_agent_sender, from_agent) = mpsc::channel(STREAM_BUFFER);
        let (to_agent, mut to_agent_receiver) = mpsc::channel(STREAM_BUFFER);

        tokio::spawn(async move {
            loop {
                let message = tokio::select! {
                    message = read_frame(&mut reader) => message,
                    () = from_agent_sender.closed() => return,
                };
                let Ok(message) = message else {
                    return;
                };
                if from_agent_sender.send(message).await.is_err() {
                    return;
                }
            }
        });
        tokio::spawn(async move {
            while let Some(message) = to_agent_receiver.recv().await {
                if write_frame(&mut writer, &message).await.is_err() {
                    return;
                }
            }
        });

        Self {
            from_agent,
            to_agent,
        }
    }
}
