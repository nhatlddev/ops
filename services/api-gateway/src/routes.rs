use axum::{Json, Router, extract::State, middleware::from_fn_with_state, routing::{any, get}};
use http::StatusCode;
use metrics_exporter_prometheus::PrometheusHandle;
use serde_json::json;
use tower_http::trace::TraceLayer;

use crate::{proxy::ws_proxy::proxy_ws_or_sockjs, state::AppState};
use crate::middleware::auth::auth_middleware;
use crate::middleware::cors::cors_middleware;
use crate::middleware::timezone::timezone_middleware;
use crate::proxy::http_proxy::proxy_rest_request;
use crate::proxy::http_proxy::proxy_openapi_request;

pub fn build_router(state: AppState, prometheus: PrometheusHandle) -> Router {
    let mut gateway_routes = Router::new();

    for service in &state.config.routing.rest_services {
        let api_route = format!("/{service}/api/v1/{{*rest}}");
        let openapi_root = format!("/{service}/v3/api-docs");
        let openapi_sub = format!("/{service}/v3/api-docs/{{*rest}}");

        gateway_routes = gateway_routes
            .route(&api_route, any(proxy_rest_request))
            .route(&openapi_root, get(proxy_openapi_request))
            .route(&openapi_sub, get(proxy_openapi_request));
    }

    for ws_service in &state.config.routing.websocket_services {
        let prefix = ws_service.path_prefix.trim_end_matches('/');
        let ws_root = prefix.to_string();
        let ws_sub = format!("{prefix}/{{*rest}}");
        let service_id = ws_service.service_id.clone();

        let root_id = service_id.clone();
        let sub_id = service_id;

        gateway_routes = gateway_routes
            .route(&ws_root, any(move | State(st): State<AppState>, req | {
                proxy_ws_or_sockjs(st, root_id.clone(), req)
            }))
            .route(&ws_sub, any(move | State(st): State<AppState>, req | {
                proxy_ws_or_sockjs(st, sub_id.clone(), req)
            }));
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