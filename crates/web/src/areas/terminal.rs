use axum::{
    Json, Router,
    extract::{
        Path, Query,
        rejection::{JsonRejection, PathRejection, QueryRejection},
        ws::{WebSocketUpgrade, rejection::WebSocketUpgradeRejection},
    },
    http::StatusCode,
    response::Response as HttpResponse,
    routing::{delete, get, post},
};
use homepanel_protocol::areas::{
    AreaRequest, AreaResponse, AreaStreamRequest,
    terminal::{Request, Response, StreamRequest, TerminalSize},
};
use serde::Serialize;

use crate::{AppState, caller::Caller, error::ApiError};

#[derive(Serialize)]
struct OpenedTerminal {
    id: String,
}

/// Served under `/api/terminal`.
pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/", post(open))
        .route("/{id}", delete(close))
        .route("/{id}/live", get(attach))
}

async fn open(
    caller: Caller,
    size: Result<Json<TerminalSize>, JsonRejection>,
) -> Result<Json<OpenedTerminal>, ApiError> {
    let Json(size) = size?;
    let request = AreaRequest::Terminal(Request::Open(size));

    match caller.call_area(request).await? {
        AreaResponse::Terminal(Response::Opened { id }) => Ok(Json(OpenedTerminal { id })),
        _ => Err(ApiError::unexpected_answer()),
    }
}

async fn close(
    caller: Caller,
    id: Result<Path<String>, PathRejection>,
) -> Result<StatusCode, ApiError> {
    let Path(id) = id?;
    let request = AreaRequest::Terminal(Request::Close { id });

    match caller.call_area(request).await? {
        AreaResponse::Terminal(Response::Closed) => Ok(StatusCode::NO_CONTENT),
        _ => Err(ApiError::unexpected_answer()),
    }
}

async fn attach(
    caller: Caller,
    id: Result<Path<String>, PathRejection>,
    size: Result<Query<TerminalSize>, QueryRejection>,
    upgrade: Result<WebSocketUpgrade, WebSocketUpgradeRejection>,
) -> Result<HttpResponse, ApiError> {
    let Path(id) = id?;
    let Query(size) = size?;
    let request = AreaStreamRequest::Terminal(StreamRequest::Attach { id, size });

    caller.stream(upgrade?, request).await
}
