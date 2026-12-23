use axum::Router;

use crate::AppState;

/// Served under `/api/remote-access`.
pub fn routes() -> Router<AppState> {
    Router::new()
}
