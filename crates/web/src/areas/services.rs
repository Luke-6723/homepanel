use axum::{
    Json, Router,
    extract::{
        Path,
        rejection::{JsonRejection, PathRejection},
        ws::{WebSocketUpgrade, rejection::WebSocketUpgradeRejection},
    },
    response::Response as HttpResponse,
    routing::{get, post},
};
use homepanel_protocol::areas::{
    AreaRequest, AreaResponse, AreaStreamRequest,
    services::{ChangeOutcome, Request, Response, StreamRequest, UnitAction, UnitChange},
};
use serde::{Deserialize, Serialize};

use crate::{AppState, caller::Caller, error::ApiError};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ChangeBody {
    action: UnitAction,
    #[serde(default)]
    is_access_risk_accepted: bool,
}

#[derive(Serialize)]
struct ChangeAnswer {
    outcome: ChangeOutcome,
}

/// Served under `/api/services`.
pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/live", get(stream_units))
        .route("/units/{unit}/change", post(change_unit))
}

async fn stream_units(
    caller: Caller,
    upgrade: Result<WebSocketUpgrade, WebSocketUpgradeRejection>,
) -> Result<HttpResponse, ApiError> {
    let request = AreaStreamRequest::Services(StreamRequest::Units);

    caller.stream(upgrade?, request).await
}

async fn change_unit(
    caller: Caller,
    unit: Result<Path<String>, PathRejection>,
    body: Result<Json<ChangeBody>, JsonRejection>,
) -> Result<Json<ChangeAnswer>, ApiError> {
    let Path(unit) = unit?;
    let Json(body) = body?;
    let request = Request::Change(UnitChange {
        unit,
        action: body.action,
        is_access_risk_accepted: body.is_access_risk_accepted,
    });

    match caller.call_area(AreaRequest::Services(request)).await? {
        AreaResponse::Services(Response::Changed(outcome)) => Ok(Json(ChangeAnswer { outcome })),
        _ => Err(ApiError::unexpected_answer()),
    }
}
