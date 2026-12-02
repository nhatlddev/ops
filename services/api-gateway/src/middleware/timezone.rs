use axum::{extract::Request, middleware::Next, response::Response};
use http::{HeaderName, HeaderValue};
use ops_common::headers::HEADER_TIMEZONE;

use crate::domain::timezone::normalize_timezone;

pub async fn timezone_middleware(mut req: Request, next: Next) -> Response {
    let header_name = HeaderName::from_static("x-timezone");
    if let Some(raw_tz) = req
        .headers()
        .get(HEADER_TIMEZONE)
        .and_then(|v| v.to_str().ok())
        .map(str::to_string)
    {
        if !raw_tz.trim().is_empty() {
            let normalized = normalize_timezone(&raw_tz);
            if normalized != raw_tz {
                if let Ok(val) = HeaderValue::from_str(&normalized) {
                    req.headers_mut().insert(header_name, val);
                }
            }
        }
    }

    next.run(req).await
}