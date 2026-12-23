use axum::{
    extract::{
        FromRequestParts, WebSocketUpgrade,
        ws::{Message, WebSocket},
    },
    http::request::Parts,
    response::Response as HttpResponse,
};
use homepanel_protocol::{
    Request, Response, SessionToken, StreamMessage,
    areas::{AreaRequest, AreaResponse, AreaStreamRequest},
};
use tokio::time::{self, Duration};

use crate::{
    AppState,
    agent_client::{AgentStream, CallError},
    client_address::ClientAddress,
    cookie,
    error::ApiError,
};

/// The page sends this with requests that the user did not make.
const BACKGROUND_HEADER: &str = "x-homepanel-background";
/// Keeps a quiet WebSocket open through the reverse proxy.
const PING_INTERVAL: Duration = Duration::from_secs(25);

/// The agent on behalf of one browser request.
pub struct Caller {
    state: AppState,
    session: Option<SessionToken>,
    client_address: ClientAddress,
    is_background: bool,
}

impl FromRequestParts<AppState> for Caller {
    type Rejection = ApiError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let Ok(client_address) = ClientAddress::from_request_parts(parts, state).await;

        Ok(Self {
            state: state.clone(),
            session: cookie::read(&parts.headers),
            client_address,
            is_background: parts.headers.contains_key(BACKGROUND_HEADER),
        })
    }
}

impl Caller {
    pub async fn call(self, request: Request) -> Result<Response, ApiError> {
        let has_cookie = self.session.is_some();
        let result = self
            .state
            .agent
            .call(
                self.session,
                self.client_address.0,
                self.is_background,
                request,
            )
            .await;

        result.map_err(|error| to_api_error(error, has_cookie))
    }

    pub async fn call_area(self, request: AreaRequest) -> Result<AreaResponse, ApiError> {
        let Response::Area(response) = self.call(Request::Area(request)).await? else {
            return Err(ApiError::unexpected_answer());
        };

        Ok(response)
    }

    /// Connects a WebSocket to a stream of the agent. Text and binary messages pass
    /// unchanged in both directions. An open stream is not use of the session.
    pub async fn stream(
        self,
        upgrade: WebSocketUpgrade,
        request: AreaStreamRequest,
    ) -> Result<HttpResponse, ApiError> {
        let has_cookie = self.session.is_some();
        let stream = self
            .state
            .agent
            .open_stream(self.session, self.client_address.0, request)
            .await
            .map_err(|error| to_api_error(error, has_cookie))?;

        Ok(upgrade.on_upgrade(move |socket| pass_messages(socket, stream)))
    }
}

fn to_api_error(error: CallError, has_cookie: bool) -> ApiError {
    let error = ApiError::from(error);
    if has_cookie {
        return error.for_request_with_cookie();
    }

    error
}

async fn pass_messages(mut socket: WebSocket, stream: AgentStream) {
    let AgentStream {
        mut from_agent,
        to_agent,
    } = stream;
    let mut ping = time::interval(PING_INTERVAL);

    loop {
        let is_passed = tokio::select! {
            message = from_agent.recv() => match message {
                Some(message) => socket.send(to_browser(message)).await.is_ok(),
                None => false,
            },
            message = socket.recv() => match message {
                Some(Ok(Message::Text(text))) => {
                    to_agent.send(StreamMessage::Text(text.to_string())).await.is_ok()
                }
                Some(Ok(Message::Binary(bytes))) => {
                    to_agent.send(StreamMessage::Binary(bytes.to_vec())).await.is_ok()
                }
                Some(Ok(Message::Ping(_) | Message::Pong(_))) => true,
                Some(Ok(Message::Close(_)) | Err(_)) | None => false,
            },
            _ = ping.tick() => socket.send(Message::Ping(Vec::new().into())).await.is_ok(),
        };
        if !is_passed {
            return;
        }
    }
}

fn to_browser(message: StreamMessage) -> Message {
    match message {
        StreamMessage::Text(text) => Message::Text(text.into()),
        StreamMessage::Binary(bytes) => Message::Binary(bytes.into()),
    }
}
