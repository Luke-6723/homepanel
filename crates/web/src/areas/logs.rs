use axum::{
    Json, Router,
    extract::{
        Query,
        rejection::QueryRejection,
        ws::{WebSocketUpgrade, rejection::WebSocketUpgradeRejection},
    },
    response::Response as HttpResponse,
    routing::get,
};
use homepanel_protocol::areas::{
    AreaStreamRequest,
    logs::{LogFilter, LogPage, PageResult, Priority, StreamRequest},
};
use serde::Deserialize;

use crate::{AppState, caller::Caller, error::ApiError};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct LogQuery {
    unit: Option<String>,
    priority: Option<Priority>,
    since: Option<i64>,
    until: Option<i64>,
    text: Option<String>,
    /// The cursor of the entry to continue from, not included.
    from: Option<String>,
}

impl LogQuery {
    fn into_parts(self) -> (LogFilter, Option<String>) {
        let filter = LogFilter {
            unit: self.unit,
            priority: self.priority,
            since: self.since,
            until: self.until,
            text: self.text,
        };

        (filter, self.from)
    }
}

/// Served under `/api/logs`.
pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/", get(read_page))
        .route("/live", get(follow))
}

async fn read_page(
    caller: Caller,
    query: Result<Query<LogQuery>, QueryRejection>,
) -> Result<Json<LogPage>, ApiError> {
    let Query(query) = query?;
    let (filter, before) = query.into_parts();
    let request = AreaStreamRequest::Logs(StreamRequest::Page { filter, before });
    let page: PageResult = caller.first_message(request).await?;

    Ok(Json(page?))
}

async fn follow(
    caller: Caller,
    query: Result<Query<LogQuery>, QueryRejection>,
    upgrade: Result<WebSocketUpgrade, WebSocketUpgradeRejection>,
) -> Result<HttpResponse, ApiError> {
    let Query(query) = query?;
    let (filter, after) = query.into_parts();
    let request = AreaStreamRequest::Logs(StreamRequest::Follow { filter, after });

    caller.stream(upgrade?, request).await
}
