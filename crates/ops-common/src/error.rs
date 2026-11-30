use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use serde::Serialize;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum AppError {
    #[error("unauthorized")]
    Unauthorized,

    #[error("bad gateway: {0}")]
    BadGateway(String),

    #[error("configuration error: {0}")]
    Config(String),

    #[error("internal error: {0}")]
    Internal(String),
}

#[derive(Serialize)]
struct ErrorBody<'a> {
    status: u16,
    error: &'a str,
    message: String,
}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        let (status, error_label) = match &self {
            Self::Unauthorized => (StatusCode::UNAUTHORIZED, "Unauthorized"),
            Self::BadGateway(_) => (StatusCode::BAD_GATEWAY, "Bad Gateway"),
            Self::Config(_) | Self::Internal(_) => {
                (StatusCode::INTERNAL_SERVER_ERROR, "Internal Server Error")
            }
        };

        let body = axum::Json(ErrorBody {
            status: status.as_u16(),
            error: error_label,
            message: self.to_string(),
        });

        (status, body).into_response()
    }
}

#[cfg(test)]
mod tests {
    use axum::body::to_bytes;
    use serde_json::Value;

    use super::*;

    #[tokio::test]
    async fn maps_each_error_variant_to_expected_http_status_and_json_body() {
        let cases = [
            (
                AppError::Unauthorized,
                StatusCode::UNAUTHORIZED,
                "Unauthorized",
                "unauthorized",
            ),
            (
                AppError::BadGateway("upstream timeout".into()),
                StatusCode::BAD_GATEWAY,
                "Bad Gateway",
                "bad gateway: upstream timeout",
            ),
            (
                AppError::Config("missing JWT_SECRET".into()),
                StatusCode::INTERNAL_SERVER_ERROR,
                "Internal Server Error",
                "configuration error: missing JWT_SECRET",
            ),
            (
                AppError::Internal("unexpected state".into()),
                StatusCode::INTERNAL_SERVER_ERROR,
                "Internal Server Error",
                "internal error: unexpected state",
            ),
        ];

        for (err, expected_status, expected_label, expected_message) in cases {
            let response = err.into_response();

            assert_eq!(response.status(), expected_status);

            let bytes = to_bytes(response.into_body(), usize::MAX)
                .await
                .expect("valid response body bytes");

            let json: Value = serde_json::from_slice(&bytes).expect("valid JSON error payload");

            assert_eq!(json["status"], expected_status.as_u16());
            assert_eq!(json["error"], expected_label);
            assert_eq!(json["message"], expected_message);
        }
    }
}