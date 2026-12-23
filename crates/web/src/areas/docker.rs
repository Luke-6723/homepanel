use axum::{
    Json, Router,
    extract::{
        DefaultBodyLimit, Path,
        rejection::{JsonRejection, PathRejection},
        ws::{WebSocketUpgrade, rejection::WebSocketUpgradeRejection},
    },
    http::StatusCode,
    response::{IntoResponse, Response as HttpResponse},
    routing::{get, post, put},
};
use homepanel_protocol::{
    SecretText,
    areas::{
        AreaRequest, AreaResponse, AreaStreamRequest,
        docker::{ContainerChange, Request, Response, StackAction, StreamRequest, Variable},
    },
};
use serde::Deserialize;

use crate::{AppState, caller::Caller, error::ApiError};

/// Room for a compose file twice: as it was and as it should be.
const MAX_BODY_BYTES: usize = 512 * 1024;

#[derive(Deserialize)]
struct ContainerChangeBody {
    change: ContainerChange,
}

#[derive(Deserialize)]
struct Confirmation {
    typed: String,
}

#[derive(Deserialize)]
struct NewStack {
    name: String,
    text: SecretText,
    variables: Vec<Variable>,
}

#[derive(Deserialize)]
struct PathBody {
    path: String,
}

#[derive(Deserialize)]
struct ComposeChange {
    original: SecretText,
    text: SecretText,
}

#[derive(Deserialize)]
struct VariablesChange {
    original: Option<SecretText>,
    variables: Vec<Variable>,
}

#[derive(Deserialize)]
struct StackRun {
    action: StackAction,
}

#[derive(Deserialize)]
struct StackRemoval {
    volumes: Vec<String>,
    typed: String,
}

type Name = Result<Path<String>, PathRejection>;
type Body<T> = Result<Json<T>, JsonRejection>;
type Upgrade = Result<WebSocketUpgrade, WebSocketUpgradeRejection>;
type Answer = Result<HttpResponse, ApiError>;

/// Served under `/api/docker`.
pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/live", get(stream_overview))
        .route("/containers/{name}", post(change_container))
        .route("/containers/{name}/remove", post(remove_container))
        .route("/containers/{name}/logs", get(stream_logs))
        .route("/images/{id}/remove", post(remove_image))
        .route("/volumes/{name}/remove", post(remove_volume))
        .route("/networks/{name}/remove", post(remove_network))
        .route("/stacks", post(create_stack))
        .route("/stacks/import", post(import_stack))
        .route("/stacks/{name}", get(get_stack))
        .route("/stacks/{name}/files", get(get_stack_files))
        .route("/stacks/{name}/compose", put(save_compose))
        .route("/stacks/{name}/variables", put(save_variables))
        .route("/stacks/{name}/run", post(run_stack))
        .route("/stacks/{name}/remove", post(remove_stack))
        .route("/stacks/{name}/forget", post(forget_stack))
        .route("/stacks-folder", put(set_stacks_folder))
        .route("/jobs/{id}/live", get(stream_job))
        .layer(DefaultBodyLimit::max(MAX_BODY_BYTES))
}

async fn stream_overview(caller: Caller, upgrade: Upgrade) -> Answer {
    stream(caller, upgrade, StreamRequest::Overview).await
}

async fn stream_logs(caller: Caller, name: Name, upgrade: Upgrade) -> Answer {
    let Path(container) = name?;

    stream(caller, upgrade, StreamRequest::Logs { container }).await
}

async fn stream_job(
    caller: Caller,
    id: Result<Path<u64>, PathRejection>,
    upgrade: Upgrade,
) -> Answer {
    let Path(id) = id?;

    stream(caller, upgrade, StreamRequest::Job { id }).await
}

async fn change_container(caller: Caller, name: Name, body: Body<ContainerChangeBody>) -> Answer {
    let Path(name) = name?;
    let Json(ContainerChangeBody { change }) = body?;

    call(caller, Request::ChangeContainer { name, change }).await
}

async fn remove_container(caller: Caller, name: Name, body: Body<Confirmation>) -> Answer {
    let Path(name) = name?;
    let Json(Confirmation { typed }) = body?;

    call(caller, Request::RemoveContainer { name, typed }).await
}

async fn remove_image(caller: Caller, id: Name) -> Answer {
    let Path(id) = id?;

    call(caller, Request::RemoveImage { id }).await
}

async fn remove_volume(caller: Caller, name: Name, body: Body<Confirmation>) -> Answer {
    let Path(name) = name?;
    let Json(Confirmation { typed }) = body?;

    call(caller, Request::RemoveVolume { name, typed }).await
}

async fn remove_network(caller: Caller, name: Name) -> Answer {
    let Path(name) = name?;

    call(caller, Request::RemoveNetwork { name }).await
}

async fn create_stack(caller: Caller, body: Body<NewStack>) -> Answer {
    let Json(NewStack {
        name,
        text,
        variables,
    }) = body?;

    call(
        caller,
        Request::CreateStack {
            name,
            text,
            variables,
        },
    )
    .await
}

async fn import_stack(caller: Caller, body: Body<PathBody>) -> Answer {
    let Json(PathBody { path }) = body?;

    call(caller, Request::ImportStack { path }).await
}

async fn get_stack(caller: Caller, name: Name) -> Answer {
    let Path(name) = name?;

    call(caller, Request::Stack { name }).await
}

async fn get_stack_files(caller: Caller, name: Name) -> Answer {
    let Path(name) = name?;

    call(caller, Request::StackFiles { name }).await
}

async fn save_compose(caller: Caller, name: Name, body: Body<ComposeChange>) -> Answer {
    let Path(name) = name?;
    let Json(ComposeChange { original, text }) = body?;

    call(
        caller,
        Request::SaveCompose {
            name,
            original,
            text,
        },
    )
    .await
}

async fn save_variables(caller: Caller, name: Name, body: Body<VariablesChange>) -> Answer {
    let Path(name) = name?;
    let Json(VariablesChange {
        original,
        variables,
    }) = body?;

    call(
        caller,
        Request::SaveVariables {
            name,
            original,
            variables,
        },
    )
    .await
}

async fn run_stack(caller: Caller, name: Name, body: Body<StackRun>) -> Answer {
    let Path(name) = name?;
    let Json(StackRun { action }) = body?;

    call(caller, Request::RunStack { name, action }).await
}

async fn remove_stack(caller: Caller, name: Name, body: Body<StackRemoval>) -> Answer {
    let Path(name) = name?;
    let Json(StackRemoval { volumes, typed }) = body?;

    call(
        caller,
        Request::RemoveStack {
            name,
            volumes,
            typed,
        },
    )
    .await
}

async fn forget_stack(caller: Caller, name: Name) -> Answer {
    let Path(name) = name?;

    call(caller, Request::ForgetStack { name }).await
}

async fn set_stacks_folder(caller: Caller, body: Body<PathBody>) -> Answer {
    let Json(PathBody { path }) = body?;

    call(caller, Request::SetStacksFolder { path }).await
}

async fn stream(caller: Caller, upgrade: Upgrade, request: StreamRequest) -> Answer {
    caller
        .stream(upgrade?, AreaStreamRequest::Docker(request))
        .await
}

async fn call(caller: Caller, request: Request) -> Answer {
    let AreaResponse::Docker(response) = caller.call_area(AreaRequest::Docker(request)).await?
    else {
        return Err(ApiError::unexpected_answer());
    };

    Ok(match response {
        Response::Done => StatusCode::NO_CONTENT.into_response(),
        Response::JobStarted(started) => (StatusCode::ACCEPTED, Json(started)).into_response(),
        Response::StackSaved(saved) => Json(saved).into_response(),
        Response::Stack(stack) => Json(stack).into_response(),
        Response::StackFiles(files) => Json(files).into_response(),
    })
}
