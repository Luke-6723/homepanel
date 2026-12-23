use axum::{
    Json, Router,
    extract::{
        Path,
        rejection::{JsonRejection, PathRejection},
    },
    http::StatusCode,
    response::{IntoResponse, Response as HttpResponse},
    routing::{delete, get, post, put},
};
use homepanel_protocol::areas::{
    AreaRequest, AreaResponse,
    remote_access::{NewDevice, PublicEndpoint, Request, Response},
};
use serde::{Deserialize, Serialize};

use crate::{AppState, caller::Caller, error::ApiError};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Switch {
    is_enabled: bool,
}

#[derive(Serialize)]
struct PublicAddress {
    address: String,
}

/// Served under `/api/remote-access`.
pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/", get(overview))
        .route("/setup", post(set_up).put(change_endpoint))
        .route("/enabled", put(set_enabled))
        .route("/repair", post(repair))
        .route("/public-address", post(find_public_address))
        .route("/devices", post(add_device))
        .route("/devices/{id}", delete(revoke_device))
}

async fn overview(caller: Caller) -> Result<HttpResponse, ApiError> {
    ask(caller, Request::Overview).await
}

async fn set_up(
    caller: Caller,
    endpoint: Result<Json<PublicEndpoint>, JsonRejection>,
) -> Result<HttpResponse, ApiError> {
    let Json(endpoint) = endpoint?;

    ask(caller, Request::SetUp(endpoint)).await
}

async fn change_endpoint(
    caller: Caller,
    endpoint: Result<Json<PublicEndpoint>, JsonRejection>,
) -> Result<HttpResponse, ApiError> {
    let Json(endpoint) = endpoint?;

    ask(caller, Request::ChangeEndpoint(endpoint)).await
}

async fn set_enabled(
    caller: Caller,
    switch: Result<Json<Switch>, JsonRejection>,
) -> Result<HttpResponse, ApiError> {
    let Json(Switch { is_enabled }) = switch?;

    ask(caller, Request::SetEnabled(is_enabled)).await
}

async fn repair(caller: Caller) -> Result<HttpResponse, ApiError> {
    ask(caller, Request::Repair).await
}

async fn find_public_address(caller: Caller) -> Result<HttpResponse, ApiError> {
    ask(caller, Request::FindPublicAddress).await
}

async fn add_device(
    caller: Caller,
    device: Result<Json<NewDevice>, JsonRejection>,
) -> Result<HttpResponse, ApiError> {
    let Json(device) = device?;

    ask(caller, Request::AddDevice(device)).await
}

async fn revoke_device(
    caller: Caller,
    id: Result<Path<i64>, PathRejection>,
) -> Result<HttpResponse, ApiError> {
    let Path(id) = id?;

    ask(caller, Request::RevokeDevice { id }).await
}

async fn ask(caller: Caller, request: Request) -> Result<HttpResponse, ApiError> {
    let response = caller.call_area(AreaRequest::RemoteAccess(request)).await?;
    let AreaResponse::RemoteAccess(response) = response else {
        return Err(ApiError::unexpected_answer());
    };

    match response {
        Response::Overview(overview) => Ok(Json(overview).into_response()),
        Response::PublicAddress(address) => Ok(Json(PublicAddress { address }).into_response()),
        Response::DeviceConfig(config) => Ok(Json(config).into_response()),
        Response::Done => Ok(StatusCode::NO_CONTENT.into_response()),
    }
}
