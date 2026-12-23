use axum::Router;

use crate::AppState;

/// Served under `/api/logs`.
pub fn routes() -> Router<AppState> {
    Router::new()
}
