use std::{collections::HashMap, fs};

use anyhow::{Context, Result};
use serde::Deserialize;

#[derive(Debug, Clone, Deserialize)]
pub struct RoutingConfig {
    #[serde(default = "default_service_port")]
    pub default_port: u16,

    #[serde(default)]
    pub public_prefix: String,

    #[serde(default)]
    pub rest_services: Vec<String>,

    #[serde(default)]
    pub websocket_services: Vec<WebSocketServiceConfig>,

    #[serde(default)]
    pub service_urls: HashMap<String, String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct WebSocketServiceConfig {
    pub service_id: String,
    pub path_prefix: String,
}

impl RoutingConfig {
    /// Resolves upstream base URL for HTTP (`is_ws = false`) or WebSocket (`is_ws = true`).
    pub fn resolve_target_uri(&self, service_id: &str, is_ws: bool) -> String {
        if let Some(custom_url) = self.service_urls.get(service_id) {
            if is_ws {
                return custom_url
                    .replacen("https://", "wss://", 1)
                    .replacen("http://", "ws://", 1);
            }

            return custom_url.clone();
        }

        let schema = if is_ws { "ws" } else { "http" };
        format!("{schema}://{service_id}:{}", self.default_port)
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct AppConfig {
    pub server_port: u16,
    pub database_url: String,
    pub jwt_secret: String,
    pub cors_cache_ttl_secs: u64,
    pub routing: RoutingConfig,
}

impl AppConfig {
    pub fn load() -> Result<Self> {
        let server_port = std::env::var("SERVER_PORT")
            .ok()
            .and_then(|v| v.parse::<u16>().ok())
            .unwrap_or(8080);

        let database_url = std::env::var("DATABASE_URL")
            .context("DATABASE_URL environment variable is required")?;

        let jwt_secret = std::env::var("JWT_SECRET")
            .context("JWT_SECRET environment variable is required")?;

        let cors_cache_ttl_secs = std::env::var("CORS_CACHE_TTL_SECS")
            .ok()
            .and_then(|v| v.parse::<u64>().ok())
            .unwrap_or(60);

        let routes_path = std::env::var("ROUTES_CONFIG_PATH")
            .unwrap_or_else(|_| "services/api-gateway/config/routes.toml".to_string());

        let raw_toml = fs::read_to_string(&routes_path)
            .with_context(|| format!("Failed to read routes config at {routes_path}"))?;

        let mut routing: RoutingConfig = toml::from_str(&raw_toml).context("Failed to parse routes.toml")?;

        if let Ok(prefix_overwrite) = std::env::var("APP_PUBLIC_PREFIX") {
            routing.public_prefix = prefix_overwrite;
        }

        Ok(Self {
            server_port,
            database_url,
            jwt_secret,
            cors_cache_ttl_secs,
            routing,
        })
    }
}

fn default_service_port() -> u16 {
    8080
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_routing() -> RoutingConfig {
        let mut service_urls = HashMap::new();
        service_urls.insert("auth-service".to_string(), "http://localhost:8081".to_string());
        service_urls.insert("secure-ws".to_string(), "https://ws.internal".to_string());

        RoutingConfig {
            default_port: 8080,
            public_prefix: "/api".to_string(),
            rest_services: vec!["efs-service".to_string()],
            websocket_services: vec![],
            service_urls,
        }
    }

    #[test]
    fn resolves_default_k8s_http_and_ws_uris() {
        let routing = sample_routing();

        assert_eq!(
            routing.resolve_target_uri("efs-service", false),
            "http://efs-service:8080"
        );
        
        assert_eq!(
            routing.resolve_target_uri("efs-service", true),
            "ws://efs-service:8080"
        );
    }

    #[test]
    fn resolves_custom_service_url_overrides_for_http_and_ws() {
        let routing = sample_routing();

        assert_eq!(
            routing.resolve_target_uri("auth-service", false),
            "http://localhost:8081"
        );

        assert_eq!(
            routing.resolve_target_uri("auth-service", true),
            "ws://localhost:8081"
        );

        assert_eq!(
            routing.resolve_target_uri("secure-ws", true),
            "wss://ws.internal"
        );
    }
}