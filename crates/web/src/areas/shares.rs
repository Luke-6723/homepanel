use axum::Router;

use crate::AppState;

/// Served under `/api/shares`.
pub fn routes() -> Router<AppState> {
    Router::new()
}
