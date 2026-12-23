use axum::Router;

use crate::AppState;

/// Served under `/api/storage`.
pub fn routes() -> Router<AppState> {
    Router::new()
}
