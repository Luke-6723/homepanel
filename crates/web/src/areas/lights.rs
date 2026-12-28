use axum::{
    Json, Router,
    extract::rejection::JsonRejection,
    response::{IntoResponse, Response as HttpResponse},
    routing::get,
};
use homepanel_protocol::areas::{
    AreaRequest, AreaResponse,
    lights::{Choice, Request, Response},
};

use crate::{AppState, caller::Caller, error::ApiError};

/// Served under `/api/lights`.
pub fn routes() -> Router<AppState> {
    Router::new().route("/", get(load_state).put(change))
}

async fn load_state(caller: Caller) -> Result<HttpResponse, ApiError> {
    call(caller, Request::State).await
}

async fn change(
    caller: Caller,
    choice: Result<Json<Choice>, JsonRejection>,
) -> Result<HttpResponse, ApiError> {
    let Json(choice) = choice?;

    call(caller, Request::Change(choice)).await
}

async fn call(caller: Caller, request: Request) -> Result<HttpResponse, ApiError> {
    let response = caller.call_area(AreaRequest::Lights(request)).await?;

    match response {
        AreaResponse::Lights(Response::State(state)) => Ok(Json(state).into_response()),
        AreaResponse::Lights(Response::Changed(choice)) => Ok(Json(choice).into_response()),
        _ => Err(ApiError::unexpected_answer()),
    }
}
