use std::{net::SocketAddr, time::Duration};
use std::sync::Arc;
use anyhow::Result;
use api_gateway::domain::cors::CorsOriginCache;
use api_gateway::domain::public_endpoints::PublicEndpointMatcher;
use api_gateway::state::AppState;
use metrics_exporter_prometheus::PrometheusBuilder;
use ops_common::jwt::JwtValidator;
use sqlx::postgres::PgPoolOptions;
use tokio::net::TcpListener;

use api_gateway::config::AppConfig;
use api_gateway::routes::build_router;
use tracing_subscriber::{EnvFilter, fmt};

#[tokio::main]
async fn main() -> Result<()> {
    dotenvy::dotenv().ok();

    fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| EnvFilter::new("info,api_gateway=debug")),
        )
        .init();
    
    let config = Arc::new(AppConfig::load()?);

    let pg_pool = PgPoolOptions::new()
        .max_connections(5)
        .acquire_timeout(Duration::from_secs(3))
        .connect_lazy(&config.database_url)?;

    let cors_origins = Arc::new(CorsOriginCache::new(pg_pool, config.cors_cache_ttl_secs));
    cors_origins.refresh_from_db().await;

    let http_client = reqwest::Client::builder()
        .pool_idle_timeout(Duration::from_secs(90))
        .build()?;

    let state = AppState {
        config: Arc::clone(&config),
        http_client,
        jwt: Arc::new(JwtValidator::new(&config.jwt_secret)),
        public_endpoints: Arc::new(PublicEndpointMatcher::with_defaults()),
        cors_origins,
    };

    let prometheus = PrometheusBuilder::new().install_recorder()?;

    let app = build_router(state, prometheus);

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
