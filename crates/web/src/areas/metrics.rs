use axum::{
    Json, Router,
    extract::ws::{WebSocketUpgrade, rejection::WebSocketUpgradeRejection},
    response::{IntoResponse, Response as HttpResponse},
    routing::get,
};
use homepanel_protocol::areas::{
    AreaRequest, AreaResponse, AreaStreamRequest,
    metrics::{Request, Response, StreamRequest},
};

use crate::{AppState, caller::Caller, error::ApiError};

/// Served under `/api/metrics`.
pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/problems", get(list_problems))
        .route("/problems/live", get(stream_problems))
}

async fn list_problems(caller: Caller) -> Result<HttpResponse, ApiError> {
    respond(
        caller
            .call_area(AreaRequest::Metrics(Request::Problems))
            .await?,
    )
}

async fn stream_problems(
    caller: Caller,
    upgrade: Result<WebSocketUpgrade, WebSocketUpgradeRejection>,
) -> Result<HttpResponse, ApiError> {
    let request = AreaStreamRequest::Metrics(StreamRequest::Problems);

    caller.stream(upgrade?, request).await
}

fn respond(response: AreaResponse) -> Result<HttpResponse, ApiError> {
    match response {
        AreaResponse::Metrics(Response::Problems(problems)) => Ok(Json(problems).into_response()),
        _ => Err(ApiError::unexpected_answer()),
    }
}
