use axum::{
    Json, Router,
    extract::{
        Path, Query,
        rejection::{JsonRejection, PathRejection, QueryRejection},
    },
    response::{IntoResponse, Response as HttpResponse},
    routing::{delete, get, post, put},
};
use homepanel_protocol::{
    SecretText,
    areas::{
        AreaRequest, AreaResponse,
        alerts::{Channel, EmailChange, Request, Response, RulesChange},
    },
};
use serde::{Deserialize, Serialize};

use crate::{AppState, caller::Caller, error::ApiError};

#[derive(Deserialize)]
struct Webhook {
    webhook: SecretText,
}

#[derive(Deserialize)]
struct HistoryQuery {
    before: Option<i64>,
}

#[derive(Serialize)]
struct TestResult {
    error: Option<String>,
}

/// Served under `/api/alerts`.
pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/setup", get(show_setup))
        .route("/rules", put(save_rules))
        .route("/channels/discord", put(save_discord))
        .route("/channels/email", put(save_email))
        .route("/channels/{channel}", delete(remove_channel))
        .route("/channels/{channel}/test", post(test_channel))
        .route("/history", get(show_history))
}

async fn show_setup(caller: Caller) -> Result<HttpResponse, ApiError> {
    send(caller, Request::Setup).await
}

async fn save_rules(
    caller: Caller,
    change: Result<Json<RulesChange>, JsonRejection>,
) -> Result<HttpResponse, ApiError> {
    let Json(change) = change?;

    send(caller, Request::SaveRules(change)).await
}

async fn save_discord(
    caller: Caller,
    change: Result<Json<Webhook>, JsonRejection>,
) -> Result<HttpResponse, ApiError> {
    let Json(Webhook { webhook }) = change?;

    send(caller, Request::SaveDiscord { webhook }).await
}

async fn save_email(
    caller: Caller,
    change: Result<Json<EmailChange>, JsonRejection>,
) -> Result<HttpResponse, ApiError> {
    let Json(change) = change?;

    send(caller, Request::SaveEmail(change)).await
}

async fn remove_channel(
    caller: Caller,
    channel: Result<Path<Channel>, PathRejection>,
) -> Result<HttpResponse, ApiError> {
    let Path(channel) = channel?;

    send(caller, Request::RemoveChannel(channel)).await
}

async fn test_channel(
    caller: Caller,
    channel: Result<Path<Channel>, PathRejection>,
) -> Result<HttpResponse, ApiError> {
    let Path(channel) = channel?;

    send(caller, Request::Test(channel)).await
}

async fn show_history(
    caller: Caller,
    query: Result<Query<HistoryQuery>, QueryRejection>,
) -> Result<HttpResponse, ApiError> {
    let Query(HistoryQuery { before }) = query?;

    send(caller, Request::History { before }).await
}

async fn send(caller: Caller, request: Request) -> Result<HttpResponse, ApiError> {
    match caller.call_area(AreaRequest::Alerts(request)).await? {
        AreaResponse::Alerts(Response::Setup(setup)) => Ok(Json(setup).into_response()),
        AreaResponse::Alerts(Response::History(page)) => Ok(Json(page).into_response()),
        AreaResponse::Alerts(Response::Tested(error)) => {
            Ok(Json(TestResult { error }).into_response())
        }
        _ => Err(ApiError::unexpected_answer()),
    }
}
