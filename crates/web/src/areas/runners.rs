use axum::{
    Router,
    extract::ws::{WebSocketUpgrade, rejection::WebSocketUpgradeRejection},
    response::Response as HttpResponse,
    routing::get,
};
use homepanel_protocol::areas::{AreaStreamRequest, runners::StreamRequest};

use crate::{AppState, caller::Caller, error::ApiError};

/// Served under `/api/runners`.
pub fn routes() -> Router<AppState> {
    Router::new().route("/live", get(stream_live))
}

async fn stream_live(
    caller: Caller,
    upgrade: Result<WebSocketUpgrade, WebSocketUpgradeRejection>,
) -> Result<HttpResponse, ApiError> {
    let request = AreaStreamRequest::Runners(StreamRequest::Live);

    caller.stream(upgrade?, request).await
}
