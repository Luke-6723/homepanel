use axum::Router;

use crate::AppState;

/// Served under `/api/terminal`.
pub fn routes() -> Router<AppState> {
    Router::new()
}
