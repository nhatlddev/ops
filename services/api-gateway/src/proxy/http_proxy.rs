use std::sync::LazyLock;

use axum::{body::Body, extract::{Request, State}, response::Response};
use futures_util::TryStreamExt;
use http::{HeaderMap, HeaderValue, StatusCode, header};
use ops_common::error::AppError;
use regex::Regex;

use crate::state::AppState;

static SERVERS_REGEX: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#""servers":\s*\[\s*\{[^}]*\}\s*\]"#).expect("valid OpenAPI servers regex")
});

pub async fn proxy_rest_request(State(state): State<AppState>, req: Request) -> Result<Response, AppError> {
    proxy_stripped(state, req, false).await
}

pub async fn proxy_openapi_request(State(state): State<AppState>, req: Request) -> Result<Response, AppError> {
    proxy_stripped(state, req, true).await
}

pub async fn proxy_stripped(state: AppState, req: Request, rewrite_openapi: bool) -> Result<Response, AppError> {
    let (service_name, stripped_path) = split_service_prefix(req.uri().path())?;
    let target_base = state.config.routing.resolve_target_uri(&service_name, false);

    let upstream_url = match req.uri().query() {
        Some(q) => format!("{target_base}{stripped_path}?{q}"),
        None => format!("{target_base}{stripped_path}"),
    };

    let original_headers = req.headers().clone();
    let method = req.method().clone();
    let body_stream = req.into_body().into_data_stream();

    let mut upstream_req = state
        .http_client
        .request(method, &upstream_url)
        .body(reqwest::Body::wrap_stream(body_stream));

    for (name, value) in &original_headers {
        if !is_hop_by_hop_header(name.as_str()) && name != header::HOST {
            upstream_req = upstream_req.header(name, value);
        }
    }

    let upstream_resp = upstream_req
        .send()
        .await
        .map_err(|err| AppError::BadGateway(format!("Upstream {service_name} error: {err}")))?;

    let status = StatusCode::from_u16(upstream_resp.status().as_u16())
        .unwrap_or(StatusCode::BAD_GATEWAY);
    
    let resp_headers = upstream_resp.headers().clone();

    if rewrite_openapi {
        let body_text = upstream_resp
            .text()
            .await
            .map_err(|err| AppError::BadGateway(format!("Failed reading OpenAPI spec: {err}")))?;

        let rewritten = rewrite_openapi_servers(&body_text, &original_headers, &state.config.routing.public_prefix, &service_name);

        let mut response = Response::new(Body::from(rewritten));
        *response.status_mut() = status;

        copy_response_headers(&resp_headers, response.headers_mut(), true);
        return Ok(response);
    }

    let stream = upstream_resp
        .bytes_stream()
        .map_err(std::io::Error::other);

    let mut response = Response::new(Body::from_stream(stream));
    *response.status_mut() = status;

    copy_response_headers(&resp_headers, response.headers_mut(), false);

    Ok(response)
}

pub fn split_service_prefix(path: &str) -> Result<(String, String), AppError> {
    let trimmed = path.strip_prefix('/').unwrap_or(path);
    match trimmed.split_once('/') {
        Some((service, rest)) => Ok((service.to_string(), format!("/{rest}"))),
        None if !trimmed.is_empty() => Ok((trimmed.to_string(), "/".to_string())),
        None => Err(AppError::BadGateway("Missing service prefix in path".into())),
    }
}

fn is_hop_by_hop_header(name: &str) -> bool {
    matches!(
        name.to_ascii_lowercase().as_str(),
        "connection"
            | "keep-alive"
            | "proxy-authenticate"
            | "proxy-authorization"
            | "te"
            | "trailers"
            | "transfer-encoding"
            | "upgrade"
    )
}

fn rewrite_openapi_servers(body: &str, req_headers: &HeaderMap, public_prefix: &str, service_name: &str,) -> String {
    let scheme = req_headers
        .get("x-forwarded-proto")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("http");

    let host = req_headers
        .get(header::HOST)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("localhost:8080");

    let base_url = format!("{scheme}://{host}{public_prefix}/{service_name}");
    
    let replacement = format!(r#""servers": [{{"url": "{base_url}", "description": "Via API Gateway"}}]"#);

    SERVERS_REGEX.replace_all(body, replacement).into_owned()
}

fn copy_response_headers(src: &HeaderMap, dst: &mut HeaderMap, drop_content_length: bool) {
    for (name, value) in src {
        let lower = name.as_str();
        if is_hop_by_hop_header(lower) || lower.starts_with("access-control-") {
            continue;
        }

        if drop_content_length && name == header::CONTENT_LENGTH {
            continue;
        }

        if let Ok(cloned) = HeaderValue::from_bytes(value.as_bytes()) {
            dst.append(name.clone(), cloned);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn split_service_prefix_correctly() {
        assert_eq!(
            split_service_prefix("/auth-service/api/v1/sign-in").unwrap(),
            ("auth-service".to_string(), "/api/v1/sign-in".to_string())
        );

        assert_eq!(
            split_service_prefix("/efs-service").unwrap(),
            ("efs-service".to_string(), "/".to_string())
        );

        assert!(matches!(split_service_prefix("/"), Err(AppError::BadGateway(_))));
    }

    #[test]
    fn rewrites_openapi_servers_preserving_forwarded_proto_and_host() {
        let mut headers = HeaderMap::new();
        headers.insert("x-forwarded-proto", HeaderValue::from_static("https"));
        headers.insert(header::HOST, HeaderValue::from_static("efs.upbd.net"));

        let spec = r#"{"openapi":"3.0.1","servers":[{"url":"http://localhost:8080","description":"Generated"}]}"#;
        let rewritten = rewrite_openapi_servers(spec, &headers, "/api", "efs-service");

        assert!(rewritten.contains(r#""url": "https://efs.upbd.net/api/efs-service""#));
        assert!(!rewritten.contains("localhost:8080"));
    }

    #[test]
    fn identifies_hop_by_hop_headers_case_insensitively() {
        assert!(is_hop_by_hop_header("Connection"));
        assert!(is_hop_by_hop_header("TRANSFER-ENCODING"));
        assert!(is_hop_by_hop_header("upgrade"));
        assert!(!is_hop_by_hop_header("x-user-id"));
    }
}