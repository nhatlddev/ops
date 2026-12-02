use axum::{extract::{Request, State}, middleware::Next, response::Response};
use http::{HeaderName, HeaderValue, Method, Uri, header};
use ops_common::{error::AppError, headers::{HEADER_ACTOR_ID, HEADER_IS_IMPERSONATED, HEADER_SESSION_ID, HEADER_USER_ID, TOKEN_QUERY_PARAM, WEBSOCKET_PATH_PREFIXES}};

use crate::state::AppState;

pub async fn auth_middleware(State(state): State<AppState>, mut req: Request, next: Next) -> Result<Response, AppError> {
    if req.method() == Method::OPTIONS {
        return Ok(next.run(req).await);
    }

    let path = req.uri().path().to_string();
    if state.public_endpoints.is_public(req.method(), &path) {
        return  Ok(next.run(req).await);
    }

    let is_ws = WEBSOCKET_PATH_PREFIXES
        .iter()
        .any(|prefix| path.starts_with(prefix));

    let mut token = extract_bear_token(&req);
    let mut token_from_query = false;

    if token.as_deref().is_none_or(str::is_empty) && is_ws {
        token = extract_query_param(req.uri(), TOKEN_QUERY_PARAM);
        token_from_query = token.is_some();
    }

    let token = token
        .filter(|t| !t.trim().is_empty())
        .ok_or(AppError::Unauthorized)?;

    let claims = state.jwt.validate_and_decode(&token)?;

    let headers = req.headers_mut();
    for name in [
        HEADER_USER_ID,
        HEADER_ACTOR_ID,
        HEADER_IS_IMPERSONATED,
        HEADER_SESSION_ID,
    ] {
        headers.remove(name);
    }

    insert_header(headers, HEADER_USER_ID, &claims.sub)?;

    if claims.is_impersonated == Some(true) {
        insert_header(headers, HEADER_IS_IMPERSONATED, "true")?;

        if let Some(session_id) = claims.session_id.as_deref().filter(|s| !s.trim().is_empty()) {
            insert_header(headers, HEADER_SESSION_ID, session_id)?;
        }

        if let Some(actor_id) = claims.act.as_ref().and_then(|a| a.sub_as_string()) {
            insert_header(headers, HEADER_ACTOR_ID, &actor_id)?;
        }
    } else {
        insert_header(headers, HEADER_IS_IMPERSONATED, "false")?;
    }

    if is_ws && token_from_query {
        if let Some(stripped_uri) = strip_query_param(req.uri(), TOKEN_QUERY_PARAM) {
            *req.uri_mut() = stripped_uri;
        }

        let bearer = format!("Bearer {token}");
        if let Ok(val) = HeaderValue::from_str(&bearer) {
            req.headers_mut().insert(header::AUTHORIZATION, val);
        }
    }

    Ok(next.run(req).await)
}

fn extract_bear_token(req: &Request) -> Option<String> {
    let raw = req.headers().get(header::AUTHORIZATION)?.to_str().ok()?;
    raw.strip_prefix("Bearer ").map(str::to_string)
}

fn extract_query_param(uri: &Uri, key: &str) -> Option<String> {
    let query = uri.query()?;
    for pair in query.split('&') {
        let (k, v) = pair.split_once('=')?;
        if k == key {
            return Some(v.to_string());
        }
    }

    None
}

fn insert_header(headers: &mut axum::http::HeaderMap, name: &'static str, value: &str) -> Result<(), AppError> {
    let header_name = HeaderName::from_bytes(name.as_bytes())
        .map_err(|e| AppError::Internal(format!("Invalid header name {name}: {e}")))?;

    let header_value = HeaderValue::from_str(value)
        .map_err(|e| AppError::Internal(format!("Invalid header value for {name}: {e}")))?;

    headers.insert(header_name, header_value);
    
    Ok(())
}

fn strip_query_param(uri: &Uri, key: &str) -> Option<Uri> {
    let query = uri.query()?;
    let remaining: Vec<&str> = query
        .split('&')
        .filter(|pair| {
            pair.split_once('=')
                .map(|(k, _)| k != key)
                .unwrap_or(false)
        })
        .collect();

    let path_and_query = if remaining.is_empty() {
        uri.path().to_string()
    } else {
        format!("{}?{}", uri.path(), remaining.join("&"))
    };

    path_and_query.parse::<Uri>().ok()
}