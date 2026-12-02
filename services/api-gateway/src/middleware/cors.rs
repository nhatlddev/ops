use axum::{extract::{Request, State}, middleware::Next, response::{IntoResponse, Response}};
use http::{HeaderValue, Method, StatusCode, header};
use ops_common::headers::WEBSOCKET_PATH_PREFIXES;

use crate::state::AppState;

pub async fn cors_middleware(State(state): State<AppState>, req: Request, next: Next) -> Response {
    let path = req.uri().path();
    let is_ws = WEBSOCKET_PATH_PREFIXES
        .iter()
        .any(|prefix| path.starts_with(prefix));

    if is_ws {
        return next.run(req).await;
    }

    let request_origin = req
        .headers()
        .get(header::ORIGIN)
        .and_then(|v| v.to_str().ok())
        .map(str::to_string);

    let allowed_origin = state
        .cors_origins
        .resolve_allow_origin(request_origin.as_deref())
        .await;

    let is_preflight = req.method() == Method::OPTIONS;
    let mut response = if is_preflight {
        StatusCode::OK.into_response()
    } else {
        next.run(req).await
    };

    let headers = response.headers_mut();
    if !headers.contains_key(header::ACCESS_CONTROL_ALLOW_ORIGIN) {
        if let Ok(val) = HeaderValue::from_str(&allowed_origin) {
            headers.insert(header::ACCESS_CONTROL_ALLOW_ORIGIN, val);
        }
    }

    headers.insert(
        header::ACCESS_CONTROL_ALLOW_METHODS,
        HeaderValue::from_static("GET, POST, PUT, DELETE, OPTIONS"),
    );

    headers.insert(
        header::ACCESS_CONTROL_ALLOW_HEADERS,
        HeaderValue::from_static(
            "Authorization, Content-Type, Accept-Language, X-Timezone, ngsw-bypass",
        ),
    );

    headers.insert(
        header::ACCESS_CONTROL_MAX_AGE,
        HeaderValue::from_static("3600"),
    );

    headers.insert(
        header::ACCESS_CONTROL_ALLOW_CREDENTIALS,
        HeaderValue::from_static("true"),
    );

    response
}