use axum::{
    Json, Router,
    extract::{
        Query,
        rejection::{JsonRejection, QueryRejection},
        ws::{WebSocketUpgrade, rejection::WebSocketUpgradeRejection},
    },
    response::{IntoResponse, Response as HttpResponse},
    routing::get,
};
use homepanel_protocol::areas::{
    AreaRequest, AreaResponse, AreaStreamRequest,
    metrics::{HistoryRange, Request, Response, StreamRequest},
};
use serde::Deserialize;

use crate::{AppState, caller::Caller, error::ApiError};

#[derive(Deserialize)]
struct HistoryQuery {
    range: HistoryRange,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RetentionChange {
    days: u32,
    confirmation: Option<String>,
}

/// Served under `/api/metrics`.
pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/problems", get(list_problems))
        .route("/problems/live", get(stream_problems))
        .route("/live", get(stream_live))
        .route("/history", get(load_history))
        .route("/retention", get(get_retention).put(change_retention))
}

async fn list_problems(caller: Caller) -> Result<HttpResponse, ApiError> {
    call(caller, Request::Problems).await
}

async fn stream_problems(
    caller: Caller,
    upgrade: Result<WebSocketUpgrade, WebSocketUpgradeRejection>,
) -> Result<HttpResponse, ApiError> {
    let request = AreaStreamRequest::Metrics(StreamRequest::Problems);

    caller.stream(upgrade?, request).await
}

async fn stream_live(
    caller: Caller,
    upgrade: Result<WebSocketUpgrade, WebSocketUpgradeRejection>,
) -> Result<HttpResponse, ApiError> {
    let request = AreaStreamRequest::Metrics(StreamRequest::Live);

    caller.stream(upgrade?, request).await
}

async fn load_history(
    caller: Caller,
    query: Result<Query<HistoryQuery>, QueryRejection>,
) -> Result<HttpResponse, ApiError> {
    let Query(HistoryQuery { range }) = query?;

    call(caller, Request::History { range }).await
}

async fn get_retention(caller: Caller) -> Result<HttpResponse, ApiError> {
    call(caller, Request::Retention).await
}

async fn change_retention(
    caller: Caller,
    change: Result<Json<RetentionChange>, JsonRejection>,
) -> Result<HttpResponse, ApiError> {
    let Json(RetentionChange { days, confirmation }) = change?;

    call(caller, Request::ChangeRetention { days, confirmation }).await
}

async fn call(caller: Caller, request: Request) -> Result<HttpResponse, ApiError> {
    let response = caller.call_area(AreaRequest::Metrics(request)).await?;

    match response {
        AreaResponse::Metrics(Response::Problems(problems)) => Ok(Json(problems).into_response()),
        AreaResponse::Metrics(Response::History(history)) => Ok(Json(history).into_response()),
        AreaResponse::Metrics(Response::Retention(retention)) => {
            Ok(Json(retention).into_response())
        }
        _ => Err(ApiError::unexpected_answer()),
    }
}
