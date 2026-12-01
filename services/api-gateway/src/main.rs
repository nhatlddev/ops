mod config;
mod routes;

use std::net::SocketAddr;
use std::sync::Arc;
use anyhow::Result;
use tokio::net::TcpListener;

use crate::config::AppConfig;
use crate::routes::build_router;

#[tokio::main]
async fn main() -> Result<()> {
    dotenvy::dotenv().ok();
    
    let config = Arc::new(AppConfig::load()?);
    let app = build_router();

    let addr = SocketAddr::from(([0, 0, 0, 0], config.server_port));
    tracing::info!(%addr, "Starting ops api-gateway");

    let listener = TcpListener::bind(addr).await?;
    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown_signal())
        .await?;

    Ok(())
}

async fn shutdown_signal() {
    let _ = tokio::signal::ctrl_c().await;
    tracing::info!("Shutdown signal received");
}
