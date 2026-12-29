//! One module per area of the panel. This file only connects them.

mod alerts;
mod cooling;
mod docker;
mod graphics;
mod lights;
mod logs;
mod metrics;
mod remote_access;
mod runners;
mod services;
mod shares;
mod storage;
mod terminal;
mod updates;

use axum::Router;

use crate::AppState;

pub fn routes() -> Router<AppState> {
    Router::new()
        .nest("/metrics", metrics::routes())
        .nest("/services", services::routes())
        .nest("/logs", logs::routes())
        .nest("/terminal", terminal::routes())
        .nest("/storage", storage::routes())
        .nest("/cooling", cooling::routes())
        .nest("/graphics", graphics::routes())
        .nest("/lights", lights::routes())
        .nest("/runners", runners::routes())
        .nest("/docker", docker::routes())
        .nest("/shares", shares::routes())
        .nest("/updates", updates::routes())
        .nest("/alerts", alerts::routes())
        .nest("/remote-access", remote_access::routes())
}
