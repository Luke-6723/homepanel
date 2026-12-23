use axum::{
    Json, Router,
    extract::rejection::JsonRejection,
    http::StatusCode,
    response::{IntoResponse, Response as HttpResponse},
    routing::{get, post, put},
};
use homepanel_protocol::{
    Password,
    areas::{
        AreaRequest, AreaResponse,
        shares::{ExportSettings, Request, Response, ShareSettings, ShareStore},
    },
};
use serde::Deserialize;

use crate::{AppState, caller::Caller, error::ApiError};

type Body<T> = Result<Json<T>, JsonRejection>;

#[derive(Deserialize)]
struct NewShare {
    revision: String,
    name: String,
    settings: ShareSettings,
}

#[derive(Deserialize)]
struct ChangedShare {
    store: ShareStore,
    revision: String,
    name: String,
    settings: ShareSettings,
}

#[derive(Deserialize)]
struct RemovedShare {
    store: ShareStore,
    revision: String,
    name: String,
}

#[derive(Deserialize)]
struct UsedRegistry {
    revision: String,
}

#[derive(Deserialize)]
struct NewPassword {
    username: String,
    password: Password,
}

#[derive(Deserialize)]
struct NewExport {
    revision: String,
    export: ExportSettings,
}

#[derive(Deserialize)]
struct ChangedExport {
    revision: String,
    line: usize,
    export: ExportSettings,
}

#[derive(Deserialize)]
struct RemovedExport {
    revision: String,
    line: usize,
}

/// Served under `/api/shares`. The name of a share can have any character, so it is in
/// the body and not in the address.
pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/", get(overview))
        .route(
            "/samba",
            post(create_share).put(change_share).delete(remove_share),
        )
        .route("/samba/registry", post(use_registry))
        .route("/samba/password", put(set_password))
        .route(
            "/nfs",
            post(create_export).put(change_export).delete(remove_export),
        )
}

async fn overview(caller: Caller) -> Result<HttpResponse, ApiError> {
    call(caller, Request::Overview).await
}

async fn create_share(caller: Caller, body: Body<NewShare>) -> Result<HttpResponse, ApiError> {
    let Json(NewShare {
        revision,
        name,
        settings,
    }) = body?;
    let request = Request::CreateShare {
        revision,
        name,
        settings,
    };

    call(caller, request).await
}

async fn change_share(caller: Caller, body: Body<ChangedShare>) -> Result<HttpResponse, ApiError> {
    let Json(ChangedShare {
        store,
        revision,
        name,
        settings,
    }) = body?;
    let request = Request::ChangeShare {
        store,
        revision,
        name,
        settings,
    };

    call(caller, request).await
}

async fn remove_share(caller: Caller, body: Body<RemovedShare>) -> Result<HttpResponse, ApiError> {
    let Json(RemovedShare {
        store,
        revision,
        name,
    }) = body?;
    let request = Request::RemoveShare {
        store,
        revision,
        name,
    };

    call(caller, request).await
}

async fn use_registry(caller: Caller, body: Body<UsedRegistry>) -> Result<HttpResponse, ApiError> {
    let Json(UsedRegistry { revision }) = body?;

    call(caller, Request::UseRegistry { revision }).await
}

async fn set_password(caller: Caller, body: Body<NewPassword>) -> Result<HttpResponse, ApiError> {
    let Json(NewPassword { username, password }) = body?;

    call(caller, Request::SetPassword { username, password }).await
}

async fn create_export(caller: Caller, body: Body<NewExport>) -> Result<HttpResponse, ApiError> {
    let Json(NewExport { revision, export }) = body?;

    call(caller, Request::CreateExport { revision, export }).await
}

async fn change_export(
    caller: Caller,
    body: Body<ChangedExport>,
) -> Result<HttpResponse, ApiError> {
    let Json(ChangedExport {
        revision,
        line,
        export,
    }) = body?;
    let request = Request::ChangeExport {
        revision,
        line,
        export,
    };

    call(caller, request).await
}

async fn remove_export(
    caller: Caller,
    body: Body<RemovedExport>,
) -> Result<HttpResponse, ApiError> {
    let Json(RemovedExport { revision, line }) = body?;

    call(caller, Request::RemoveExport { revision, line }).await
}

async fn call(caller: Caller, request: Request) -> Result<HttpResponse, ApiError> {
    match caller.call_area(AreaRequest::Shares(request)).await? {
        AreaResponse::Shares(Response::Overview(overview)) => Ok(Json(overview).into_response()),
        AreaResponse::Shares(Response::Done) => Ok(StatusCode::NO_CONTENT.into_response()),
        _ => Err(ApiError::unexpected_answer()),
    }
}
