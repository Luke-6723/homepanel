use axum::{
    Json, Router,
    extract::{
        Query,
        rejection::{JsonRejection, QueryRejection},
        ws::{WebSocketUpgrade, rejection::WebSocketUpgradeRejection},
    },
    response::{IntoResponse, Response as HttpResponse},
    routing::{get, put},
};
use homepanel_protocol::areas::{
    AreaRequest, AreaResponse, AreaStreamRequest,
    cooling::{HistoryRange, Plan, Request, Response, StreamRequest},
};
use serde::Deserialize;

use crate::{AppState, caller::Caller, error::ApiError};

#[derive(Deserialize)]
struct HistoryQuery {
    range: HistoryRange,
}

/// Served under `/api/cooling`.
pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/live", get(stream_live))
        .route("/history", get(load_history))
        .route("/plan", put(change_plan))
}

async fn stream_live(
    caller: Caller,
    upgrade: Result<WebSocketUpgrade, WebSocketUpgradeRejection>,
) -> Result<HttpResponse, ApiError> {
    let request = AreaStreamRequest::Cooling(StreamRequest::Live);

    caller.stream(upgrade?, request).await
}

async fn load_history(
    caller: Caller,
    query: Result<Query<HistoryQuery>, QueryRejection>,
) -> Result<HttpResponse, ApiError> {
    let Query(HistoryQuery { range }) = query?;

    call(caller, Request::History { range }).await
}

async fn change_plan(
    caller: Caller,
    plan: Result<Json<Plan>, JsonRejection>,
) -> Result<HttpResponse, ApiError> {
    let Json(plan) = plan?;

    call(caller, Request::ChangePlan(plan)).await
}

async fn call(caller: Caller, request: Request) -> Result<HttpResponse, ApiError> {
    let response = caller.call_area(AreaRequest::Cooling(request)).await?;

    match response {
        AreaResponse::Cooling(Response::History(history)) => Ok(Json(history).into_response()),
        AreaResponse::Cooling(Response::Plan(plan)) => Ok(Json(plan).into_response()),
        _ => Err(ApiError::unexpected_answer()),
    }
}
