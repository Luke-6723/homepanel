//! The unprivileged half of homepanel: HTTP, the browser's rules and the frontend.

mod agent_client;
mod api;
mod assets;
mod client_address;
mod config;
mod cookie;
mod error;
mod guard;

use std::{io, net::SocketAddr, path::Path, sync::Arc};

use axum::{Router, middleware};
use homepanel_protocol::SOCKET_PATH;
use tokio::{
    net::TcpListener,
    signal::unix::{SignalKind, signal},
};

pub use crate::{
    agent_client::AgentClient,
    config::{Config, ConfigError},
};

#[derive(Clone)]
struct AppState {
    agent: AgentClient,
    origin: Arc<str>,
}

#[derive(Debug, thiserror::Error)]
pub enum StartError {
    #[error("{0}")]
    Config(#[from] ConfigError),
    #[error("could not serve HTTP: {0}")]
    Http(#[from] io::Error),
}

pub fn router(agent: AgentClient, origin: &str) -> Router {
    let state = AppState {
        agent,
        origin: origin.into(),
    };

    Router::new()
        .nest("/api", api::routes())
        .fallback(assets::serve)
        .layer(middleware::from_fn_with_state(
            state.clone(),
            guard::check_origin,
        ))
        .layer(middleware::from_fn(guard::add_security_headers))
        .with_state(state)
}

pub async fn run() -> Result<(), StartError> {
    let config = Config::from_environment()?;
    let app = router(AgentClient::new(Path::new(SOCKET_PATH)), &config.origin);
    let listener = TcpListener::bind(config.listen).await?;
    let mut terminate = signal(SignalKind::terminate())?;

    tracing::info!("web ready on {} for {}", config.listen, config.origin);

    axum::serve(
        listener,
        app.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .with_graceful_shutdown(async move {
        terminate.recv().await;
    })
    .await?;

    Ok(())
}
