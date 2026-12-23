use axum::Router;

use crate::AppState;

/// Served under `/api/services`.
pub fn routes() -> Router<AppState> {
    Router::new()
}
