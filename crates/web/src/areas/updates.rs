use axum::Router;

use crate::AppState;

/// Served under `/api/updates`.
pub fn routes() -> Router<AppState> {
    Router::new()
}
