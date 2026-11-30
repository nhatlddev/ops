use axum::response::IntoResponse;
use http::{StatusCode};
use jsonwebtoken::{EncodingKey, Header, encode};
use ops_common::{error::AppError, jwt::JwtValidator};
use serde_json::{Value, json};
use std::time::{SystemTime, UNIX_EPOCH};

const TEST_SECRET: &str =
    "unipresidentVeryLongSecretKeyForHS512WhichIsAtLeast64CharactersLong1234567890";

fn future_exp(offset_secs: u64) -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("system clock after unix epoch")
        .as_secs()
        + offset_secs
}

fn sign_hs512(secret: &str, claims: &Value) -> String {
    encode(
        &Header::new(jsonwebtoken::Algorithm::HS512),
        claims,
        &EncodingKey::from_secret(secret.as_bytes()),
    )
    .expect("HS512 test token signed failed")
}

#[test]
fn validates_standard_user_token() {
    let validator = JwtValidator::new(TEST_SECRET);
    let token = sign_hs512(
        TEST_SECRET,
        &json!({
            "sub": "emp-00123",
            "exp": future_exp(3600),
        }),
    );

    let claims = validator
        .validate_and_decode(&token)
        .expect("valid standard token should decode");

    assert_eq!(claims.sub, "emp-00123");
    assert_eq!(claims.is_impersonated, None);
    assert_eq!(claims.session_id, None);
    assert!(claims.act.is_none());
}

#[test]
fn validates_impersonated_token_with_string_actor() {
    let validator = JwtValidator::new(TEST_SECRET);

    let token = sign_hs512(
        TEST_SECRET,
        &json!({
            "sub": "target-user-99",
            "X-Is-Impersonated": true,
            "X-Session-Id": "sess-abc-123",
            "act": { "sub": "admin-01" },
            "exp": future_exp(3600),
        }),
    );

    let claims = validator
        .validate_and_decode(&token)
        .expect("valid impersonated token shold decode");

    assert_eq!(claims.sub, "target-user-99");
    assert_eq!(claims.is_impersonated, Some(true));
    assert_eq!(claims.session_id.as_deref(), Some("sess-abc-123"));
    assert_eq!(
        claims.act.as_ref().and_then(|a| a.sub_as_string()).as_deref(),
        Some("admin-01")
    );
}

#[test]
fn validates_impersonated_token_with_numeric_actor() {
    let validator = JwtValidator::new(TEST_SECRET);
    let token = sign_hs512(
        TEST_SECRET,
        &json!({
            "sub": "target-user-100",
            "X-Is-Impersonated": true,
            "act": { "sub": 99001 },
            "exp": future_exp(3600),
        })
    );

    let claims = validator
        .validate_and_decode(&token)
        .expect("numeric actor sub should decode");

    assert_eq!(
        claims.act.as_ref().and_then(|a| a.sub_as_string()).as_deref(),
        Some("99001")
    );
}

#[test]
fn unauthorized_error_maps_to_401_status_code() {
    let validator = JwtValidator::new(TEST_SECRET);
    let err = validator
        .validate_and_decode("invalid_jwt_token")
        .expect_err("invalid token must return Err");

    assert!(matches!(err, AppError::Unauthorized));
    assert_eq!(err.into_response().status(), StatusCode::UNAUTHORIZED);
}
