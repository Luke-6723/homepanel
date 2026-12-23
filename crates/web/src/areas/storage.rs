use axum::{
    Json, Router,
    extract::rejection::JsonRejection,
    http::StatusCode,
    response::{IntoResponse, Response as HttpResponse},
    routing::{get, post},
};
use homepanel_protocol::areas::{
    AreaRequest, AreaResponse,
    storage::{Acknowledgement, PoolChange, PrepareDisk, Request, Response},
};
use serde::Deserialize;

use crate::{AppState, caller::Caller, error::ApiError};

/// A pool or a member of one is a path, so these go in the body instead of the address.
#[derive(Deserialize)]
struct PoolPath {
    pool: String,
    path: String,
}

#[derive(Deserialize)]
struct PoolSettings {
    pool: String,
    change: PoolChange,
}

/// Served under `/api/storage`.
pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/", get(overview))
        .route("/check", post(check_disks))
        .route("/locate", post(locate))
        .route("/pool", post(change_pool))
        .route("/pool/add", post(add_member))
        .route("/pool/remove", post(remove_member))
        .route("/prepare", post(prepare_disk))
        .route("/acknowledge", post(acknowledge))
}

async fn overview(caller: Caller) -> Result<HttpResponse, ApiError> {
    call(caller, Request::Overview).await
}

async fn check_disks(caller: Caller) -> Result<HttpResponse, ApiError> {
    call(caller, Request::CheckDisks).await
}

async fn locate(
    caller: Caller,
    body: Result<Json<PoolPath>, JsonRejection>,
) -> Result<HttpResponse, ApiError> {
    let Json(PoolPath { pool, path }) = body?;

    call(caller, Request::Locate { pool, path }).await
}

async fn change_pool(
    caller: Caller,
    body: Result<Json<PoolSettings>, JsonRejection>,
) -> Result<HttpResponse, ApiError> {
    let Json(PoolSettings { pool, change }) = body?;

    call(caller, Request::ChangePool { pool, change }).await
}

async fn add_member(
    caller: Caller,
    body: Result<Json<PoolPath>, JsonRejection>,
) -> Result<HttpResponse, ApiError> {
    let Json(PoolPath { pool, path }) = body?;

    call(caller, Request::AddMember { pool, path }).await
}

async fn remove_member(
    caller: Caller,
    body: Result<Json<PoolPath>, JsonRejection>,
) -> Result<HttpResponse, ApiError> {
    let Json(PoolPath { pool, path }) = body?;

    call(caller, Request::RemoveMember { pool, path }).await
}

async fn prepare_disk(
    caller: Caller,
    body: Result<Json<PrepareDisk>, JsonRejection>,
) -> Result<HttpResponse, ApiError> {
    let Json(request) = body?;

    call(caller, Request::PrepareDisk(request)).await
}

async fn acknowledge(
    caller: Caller,
    body: Result<Json<Acknowledgement>, JsonRejection>,
) -> Result<HttpResponse, ApiError> {
    let Json(acknowledgement) = body?;

    call(caller, Request::Acknowledge(acknowledgement)).await
}

async fn call(caller: Caller, request: Request) -> Result<HttpResponse, ApiError> {
    match caller.call_area(AreaRequest::Storage(request)).await? {
        AreaResponse::Storage(Response::Overview(overview)) => Ok(Json(overview).into_response()),
        AreaResponse::Storage(Response::Locations(locations)) => {
            Ok(Json(locations).into_response())
        }
        AreaResponse::Storage(Response::Done) => Ok(StatusCode::NO_CONTENT.into_response()),
        _ => Err(ApiError::unexpected_answer()),
    }
}
