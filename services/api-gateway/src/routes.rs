use axum::{Json, Router, routing::get};
use http::StatusCode;
use serde_json::json;
use tower_http::trace::TraceLayer;



pub fn build_router() -> Router {
    Router::new()
        .route("/health", 
            get(|| async { (StatusCode::OK, Json(json!({ "status": "UP" }))) })
        )
    .layer(TraceLayer::new_for_http())
}