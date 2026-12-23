use axum::Router;

use crate::AppState;

/// Served under `/api/alerts`.
pub fn routes() -> Router<AppState> {
    Router::new()
}
