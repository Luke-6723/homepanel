use axum::{
    Json, Router,
    extract::{
        rejection::JsonRejection,
        ws::{WebSocketUpgrade, rejection::WebSocketUpgradeRejection},
    },
    http::StatusCode,
    response::{IntoResponse, Response as HttpResponse},
    routing::{get, post},
};
use homepanel_protocol::areas::{
    AreaRequest, AreaResponse, AreaStreamRequest,
    updates::{Request, Response, Scope, Software, StreamRequest},
};
use serde::Deserialize;

use crate::{AppState, caller::Caller, error::ApiError};

#[derive(Deserialize)]
struct InstallBody {
    scope: Scope,
}

#[derive(Deserialize)]
struct SoftwareBody {
    software: Software,
}

/// Served under `/api/updates`.
pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/", get(overview))
        .route("/refresh", post(refresh))
        .route("/install", post(install))
        .route("/software", post(install_software))
        .route("/reboot", post(reboot))
        .route("/run/live", get(stream_run))
}

async fn overview(caller: Caller) -> Result<HttpResponse, ApiError> {
    call(caller, Request::Overview).await
}

async fn refresh(caller: Caller) -> Result<HttpResponse, ApiError> {
    call(caller, Request::Refresh).await
}

async fn install(
    caller: Caller,
    body: Result<Json<InstallBody>, JsonRejection>,
) -> Result<HttpResponse, ApiError> {
    let Json(InstallBody { scope }) = body?;

    call(caller, Request::Install(scope)).await
}

async fn install_software(
    caller: Caller,
    body: Result<Json<SoftwareBody>, JsonRejection>,
) -> Result<HttpResponse, ApiError> {
    let Json(SoftwareBody { software }) = body?;

    call(caller, Request::InstallSoftware(software)).await
}

async fn reboot(caller: Caller) -> Result<HttpResponse, ApiError> {
    call(caller, Request::Reboot).await
}

async fn stream_run(
    caller: Caller,
    upgrade: Result<WebSocketUpgrade, WebSocketUpgradeRejection>,
) -> Result<HttpResponse, ApiError> {
    let request = AreaStreamRequest::Updates(StreamRequest::Run);

    caller.stream(upgrade?, request).await
}

async fn call(caller: Caller, request: Request) -> Result<HttpResponse, ApiError> {
    match caller.call_area(AreaRequest::Updates(request)).await? {
        AreaResponse::Updates(Response::Overview(overview)) => Ok(Json(overview).into_response()),
        AreaResponse::Updates(Response::Done) => Ok(StatusCode::NO_CONTENT.into_response()),
        _ => Err(ApiError::unexpected_answer()),
    }
}
