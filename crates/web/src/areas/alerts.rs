use axum::{
    Json, Router,
    extract::{
        Path, Query, State,
        rejection::{JsonRejection, PathRejection, QueryRejection},
    },
    response::{IntoResponse, Response as HttpResponse},
    routing::{get, post, put},
};
use homepanel_protocol::{
    SecretText,
    areas::{
        AreaRequest, AreaResponse,
        alerts::{Channel, DiscordAppChange, EmailChange, Request, Response, RulesChange},
    },
};
use serde::{Deserialize, Serialize};

use crate::{AppState, caller::Caller, error::ApiError};

/// The page that Discord returns to. The user enters this address in the Discord app.
const DISCORD_RETURN_PATH: &str = "/alerts/discord";

#[derive(Deserialize)]
struct Webhook {
    webhook: SecretText,
}

#[derive(Deserialize)]
struct DiscordAnswer {
    code: SecretText,
    state: String,
}

#[derive(Serialize)]
struct SignIn {
    address: String,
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
        .route(
            "/channels/discord",
            put(save_discord).delete(|caller: Caller| remove_channel(caller, Channel::Discord)),
        )
        .route(
            "/channels/discord_app",
            put(save_discord_app)
                .delete(|caller: Caller| remove_channel(caller, Channel::DiscordApp)),
        )
        .route("/channels/discord_app/sign-in", post(begin_discord_sign_in))
        .route(
            "/channels/discord_app/recipient",
            put(finish_discord_sign_in),
        )
        .route(
            "/channels/email",
            put(save_email).delete(|caller: Caller| remove_channel(caller, Channel::Email)),
        )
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

async fn save_discord_app(
    caller: Caller,
    change: Result<Json<DiscordAppChange>, JsonRejection>,
) -> Result<HttpResponse, ApiError> {
    let Json(change) = change?;

    send(caller, Request::SaveDiscordApp(change)).await
}

async fn begin_discord_sign_in(
    State(state): State<AppState>,
    caller: Caller,
) -> Result<HttpResponse, ApiError> {
    let return_address = format!("{}{DISCORD_RETURN_PATH}", state.origin);

    send(caller, Request::BeginDiscordSignIn { return_address }).await
}

async fn finish_discord_sign_in(
    caller: Caller,
    answer: Result<Json<DiscordAnswer>, JsonRejection>,
) -> Result<HttpResponse, ApiError> {
    let Json(DiscordAnswer { code, state }) = answer?;

    send(caller, Request::FinishDiscordSignIn { code, state }).await
}

async fn save_email(
    caller: Caller,
    change: Result<Json<EmailChange>, JsonRejection>,
) -> Result<HttpResponse, ApiError> {
    let Json(change) = change?;

    send(caller, Request::SaveEmail(change)).await
}

async fn remove_channel(caller: Caller, channel: Channel) -> Result<HttpResponse, ApiError> {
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
        AreaResponse::Alerts(Response::SignInAddress(address)) => {
            Ok(Json(SignIn { address }).into_response())
        }
        AreaResponse::Alerts(Response::Tested(error)) => {
            Ok(Json(TestResult { error }).into_response())
        }
        _ => Err(ApiError::unexpected_answer()),
    }
}
