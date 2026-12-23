use axum::Router;

use crate::AppState;

/// Served under `/api/docker`.
pub fn routes() -> Router<AppState> {
    Router::new()
}
