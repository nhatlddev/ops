/// Trusted identity headers injected by the API gateway after JWT verification.
pub const HEADER_USER_ID: &str = "X-User-Id";
pub const HEADER_ACTOR_ID: &str = "X-Actor-Id";
pub const HEADER_IS_IMPERSONATED: &str = "X-Is-Impersonated";
pub const HEADER_SESSION_ID: &str = "X-Session-Id";

pub const HEADER_TIMEZONE: &str = "X-Timezone";
pub const TOKEN_QUERY_PARAM: &str = "token";

pub const WEBSOCKET_PATH_PREFIXES: &[&str] = &["/vehicle-service/ws", "/efs-service/ws"];

/// Fallback allowed origins matching `Constants.ALLOWED_ORIGINS` when DB is empty/unavailable.
pub const DEFAULT_ALLOWED_ORIGINS: &[&str] = &[
    "http://localhost:4000",
    "http://localhost:3000",
    "http://localhost:4200",
    "http://localhost:9000",
    "http://192.168.10.32:4200",
    "http://172.16.1.9:4200",
    "https://172.16.1.7",
    "http://172.16.1.7",
];

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    #[test]
    fn trusted_headers_are_non_empty_and_unique() {
        let headers = [
            HEADER_USER_ID,
            HEADER_ACTOR_ID,
            HEADER_IS_IMPERSONATED,
            HEADER_SESSION_ID,
            HEADER_TIMEZONE,
        ];

        assert!(headers.iter().all(|h| !h.trim().is_empty()));

        let unique: HashSet<&str> = headers.into_iter().collect();
        assert_eq!(unique.len(), headers.len());
    }

    #[test]
    fn default_allowed_origins_use_valid_http_schemas() {
        assert!(!DEFAULT_ALLOWED_ORIGINS.is_empty());

        for origin in DEFAULT_ALLOWED_ORIGINS {
            assert!(
                origin.starts_with("http://") || origin.starts_with("https://"),
                "Unexpected origin schema: {origin}"
            );
        }
    }

    #[test]
    fn websocket_prefixes_start_with_slash() {
        for prefix in WEBSOCKET_PATH_PREFIXES {
            assert!(prefix.starts_with('/'), "Invalid WS prefix: {prefix}");
        }
    }
}