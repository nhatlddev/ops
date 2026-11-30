
use jsonwebtoken::{DecodingKey, Validation, decode};
use serde::Deserialize;

use crate::error::AppError;

/// Claims extracted from JWT tokens issued by `auth-service` (HS512).
#[derive(Debug, Clone, Deserialize)]
pub struct TokenClaims {
    pub sub: String,

    #[serde(rename = "X-Is-Impersonated", default)]
    pub is_impersonated: Option<bool>,

    #[serde(rename = "X-Session-Id", default)]
    pub session_id: Option<String>,

    #[serde(default)]
    pub act: Option<ActorClaim>
}

#[derive(Debug, Clone, Deserialize)]
pub struct ActorClaim {
    pub sub: Option<serde_json::Value>,
}

impl ActorClaim {
    pub fn sub_as_string(&self) -> Option<String> {
        match &self.sub {
            Some(serde_json::Value::String(s)) => Some(s.clone()),
            Some(serde_json::Value::Number(n)) => Some(n.to_string()),
            _ => None,
        }
    }
}

#[derive(Clone)]
pub struct JwtValidator {
    decoding_key: DecodingKey,
    validation: Validation,
}

impl JwtValidator {
    pub fn new(secret: &str) -> Self {
        let mut validation = Validation::new(jsonwebtoken::Algorithm::HS512);
        validation.validate_exp = true;

        Self {
            decoding_key: DecodingKey::from_secret(secret.as_bytes()),
            validation: validation,
        }
    }

    pub fn validate_and_decode(&self, token: &str) -> Result<TokenClaims, AppError> {
        decode::<TokenClaims>(token, &self.decoding_key, &self.validation)
            .map(|data| data.claims)
            .map_err(|err| {
                tracing::warn!(error = %err, "Invalid JWT token");
                AppError::Unauthorized
            })
    }
}

#[cfg(test)]
mod tests {
    use std::time::{SystemTime, UNIX_EPOCH};

    use jsonwebtoken::{Algorithm, EncodingKey, Header, encode};
    use serde_json::json;

    use super::*;

    const TEST_SECRET: &str = "unipresidentVeryLongSecretKeyForHS512WhichIsAtLeast64CharactersLong1234567890";

    fn future_exp(offset_secs: u64) -> u64 {
        SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("system clock after unix epoch")
        .as_secs()
        + offset_secs
    }

    fn sign_raw(alg: Algorithm, secret: &str, payload: &serde_json::Value) -> String {
        encode(
            &Header::new(alg),
            payload,
            &EncodingKey::from_secret(secret.as_bytes()),
        )
        .expect("token signing should succeed")
    }

    #[test]
    fn actor_claim_sub_handles_string_number_and_other_json_types() {
        let str_actor = ActorClaim {
            sub: Some(json!("admin-42"))
        };

        assert_eq!(str_actor.sub_as_string().as_deref(), Some("admin-42"));

        let num_actor = ActorClaim {
            sub: Some(json!(10025))
        };

        assert_eq!(num_actor.sub_as_string().as_deref(), Some("10025"));

        let bool_actor = ActorClaim {
            sub: Some(json!(true)),
        };

        assert_eq!(bool_actor.sub_as_string(), None);

        let empty_actor = ActorClaim {
            sub: None,
        };

        assert_eq!(empty_actor.sub_as_string(), None);
    }

    #[test]
    fn rejects_empty_and_malformed_tokens() {
        let validator = JwtValidator::new(TEST_SECRET);

        for invalid in ["", "   ", "not-a-jwt", "header.payload"] {
            let res = validator.validate_and_decode(invalid);
            assert!(matches!(res, Err(AppError::Unauthorized)));
        }
    }

    #[test]
    fn rejects_expired_token() {
        let validator = JwtValidator::new(TEST_SECRET);
        let token = sign_raw(
            Algorithm::HS512, 
            TEST_SECRET, 
            &json!({
                "sub": "user-1",
                "exp": 1_000_000_000u64,
            }),
        );

        let res = validator.validate_and_decode(&token);
        assert!(matches!(res, Err(AppError::Unauthorized)));
    }

    #[test]
    fn rejects_token_signed_with_wrong_secret() {
        let validator = JwtValidator::new(TEST_SECRET);
        let token = sign_raw(
            Algorithm::HS512, 
            "completely-different-secret-key-with-sufficient-length-for-hs512-test", 
            &json!({
                "sub": "user-1",
                "exp": future_exp(3600),
            }),
        );

        let res = validator.validate_and_decode(&token);
        assert!(matches!(res, Err(AppError::Unauthorized)));
    }

    #[test]
    fn rejects_wrong_algorithm_hs256() {
        let validator = JwtValidator::new(TEST_SECRET);
        let token = sign_raw(
            Algorithm::HS256, 
            TEST_SECRET, 
            &json!({
                "sub": "user-1",
                "exp": future_exp(3600),
            }),
        );

        let res = validator.validate_and_decode(&token);
        assert!(matches!(res, Err(AppError::Unauthorized)));
    }

    #[test]
    fn rejects_token_missing_subject_claim() {
        let validator = JwtValidator::new(TEST_SECRET);
        let token = sign_raw(
            Algorithm::HS512, 
            TEST_SECRET, 
            &json!({
                "exp": future_exp(3600),
            }),
        );

        let res = validator.validate_and_decode(&token);
        assert!(matches!(res, Err(AppError::Unauthorized)));
    }
}