use axum::{
    Json, Router,
    extract::{
        DefaultBodyLimit, Path, Query, State,
        rejection::{JsonRejection, PathRejection, QueryRejection},
    },
    http::{StatusCode, header},
    response::{IntoResponse, Response as HttpResponse},
    routing::{delete, get, post},
};
use homepanel_protocol::{Password, Request, Response, SettingsChange};
use serde::Deserialize;

use crate::{
    AppState, areas, caller::Caller, client_address::ClientAddress, cookie, error::ApiError,
};

const MAX_BODY_BYTES: usize = 16 * 1024;

#[derive(Deserialize)]
struct Credentials {
    username: String,
    password: Password,
}

#[derive(Deserialize)]
struct AuditQuery {
    before: Option<i64>,
}

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/session", get(current_session))
        .route("/sign-in", post(sign_in))
        .route("/sign-out", post(sign_out))
        .route("/sessions", get(list_sessions))
        .route("/sessions/{id}", delete(end_session))
        .route("/settings", get(get_settings).patch(change_settings))
        .route("/audit", get(list_audit))
        .merge(areas::routes())
        .layer(DefaultBodyLimit::max(MAX_BODY_BYTES))
}

async fn sign_in(
    State(state): State<AppState>,
    client_address: ClientAddress,
    credentials: Result<Json<Credentials>, JsonRejection>,
) -> Result<HttpResponse, ApiError> {
    let Json(Credentials { username, password }) = credentials?;

    let response = state
        .agent
        .call(
            None,
            client_address.0,
            false,
            Request::SignIn { username, password },
        )
        .await?;
    let Response::SignedIn { token, session } = response else {
        return Err(ApiError::unexpected_answer());
    };
    let cookie = cookie::set(&token).ok_or_else(ApiError::unexpected_answer)?;

    Ok(([(header::SET_COOKIE, cookie)], Json(session)).into_response())
}

async fn sign_out(caller: Caller) -> Result<HttpResponse, ApiError> {
    caller.call(Request::SignOut).await?;

    Ok((
        StatusCode::NO_CONTENT,
        [(header::SET_COOKIE, cookie::clear())],
    )
        .into_response())
}

async fn current_session(caller: Caller) -> Result<HttpResponse, ApiError> {
    respond(caller.call(Request::CurrentSession).await?)
}

async fn list_sessions(caller: Caller) -> Result<HttpResponse, ApiError> {
    respond(caller.call(Request::ListSessions).await?)
}

async fn end_session(
    caller: Caller,
    id: Result<Path<i64>, PathRejection>,
) -> Result<HttpResponse, ApiError> {
    let Path(id) = id?;

    respond(caller.call(Request::EndSession { id }).await?)
}

async fn get_settings(caller: Caller) -> Result<HttpResponse, ApiError> {
    respond(caller.call(Request::GetSettings).await?)
}

async fn change_settings(
    caller: Caller,
    change: Result<Json<SettingsChange>, JsonRejection>,
) -> Result<HttpResponse, ApiError> {
    let Json(change) = change?;

    respond(caller.call(Request::ChangeSettings(change)).await?)
}

async fn list_audit(
    caller: Caller,
    query: Result<Query<AuditQuery>, QueryRejection>,
) -> Result<HttpResponse, ApiError> {
    let Query(AuditQuery { before }) = query?;

    respond(caller.call(Request::ListAudit { before }).await?)
}

fn respond(response: Response) -> Result<HttpResponse, ApiError> {
    match response {
        Response::Session(session) => Ok(Json(session).into_response()),
        Response::Sessions(sessions) => Ok(Json(sessions).into_response()),
        Response::Settings(settings) => Ok(Json(settings).into_response()),
        Response::Audit(page) => Ok(Json(page).into_response()),
        Response::Done => Ok(StatusCode::NO_CONTENT.into_response()),
        Response::SignedIn { .. } | Response::Area(_) | Response::StreamOpened => {
            Err(ApiError::unexpected_answer())
        }
    }
}
