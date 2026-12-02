use axum::{Json, Router, middleware::from_fn_with_state, routing::{any, get}};
use http::StatusCode;
use metrics_exporter_prometheus::PrometheusHandle;
use serde_json::json;
use tower_http::trace::TraceLayer;

use crate::state::AppState;
use crate::middleware::auth::auth_middleware;
use crate::middleware::cors::cors_middleware;
use crate::middleware::timezone::timezone_middleware;

pub fn build_router(state: AppState, prometheus: PrometheusHandle) -> Router {
    let mut gateway_routes = Router::new();

    let placeholder_handler = || async {
        (
            StatusCode::NOT_IMPLEMENTED,
            Json(json!({ "message": "Proxy not implemented yet" })),
        )
    };

    for service in &state.config.routing.rest_services {
        let api_route = format!("/{service}/api/v1/{{*rest}}");
        let openapi_root = format!("/{service}/v3/api-docs");
        let openapi_sub = format!("/{service}/v3/api-docs/{{*rest}}");

        gateway_routes = gateway_routes
            .route(&api_route, any(placeholder_handler))
            .route(&openapi_root, get(placeholder_handler))
            .route(&openapi_sub, get(placeholder_handler));
    }

    for ws_service in &state.config.routing.websocket_services {
        let prefix = ws_service.path_prefix.trim_end_matches('/');
        let ws_root = prefix.to_string();
        let ws_sub = format!("{prefix}/{{*rest}}");
        let service_id = ws_service.service_id.clone();

        let root_id = service_id.clone();
        let sub_id = service_id;

        gateway_routes = gateway_routes
            .route(&ws_root, any(placeholder_handler))
            .route(&ws_sub, any(placeholder_handler));
    }

    let protected_gateway = gateway_routes
        .layer(from_fn_with_state(state.clone(), auth_middleware))
        .layer(axum::middleware::from_fn(timezone_middleware))
        .layer(from_fn_with_state(state.clone(), cors_middleware))
        .with_state(state);

    Router::new()
        .route("/health", 
            get(|| async { (StatusCode::OK, Json(json!({ "status": "UP" }))) })
        )
        .route("/metrics", get(move || async move { prometheus.render() }))
        .merge(protected_gateway)
    .layer(TraceLayer::new_for_http())
}