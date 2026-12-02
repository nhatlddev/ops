use std::sync::Arc;

use ops_common::jwt::JwtValidator;

use crate::config::AppConfig;
use crate::domain::cors::CorsOriginCache;
use crate::domain::public_endpoints::PublicEndpointMatcher;

#[derive(Clone)]
pub struct AppState {
    pub config: Arc<AppConfig>,
    pub http_client: reqwest::Client,
    pub jwt: Arc<JwtValidator>,
    pub public_endpoints: Arc<PublicEndpointMatcher>,
    pub cors_origins: Arc<CorsOriginCache>,
}