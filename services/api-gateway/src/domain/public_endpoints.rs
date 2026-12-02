use globset::{Glob, GlobMatcher};
use http::Method;

struct PublicRule {
    method: Method,
    matcher: GlobMatcher,
}

pub struct PublicEndpointMatcher {
    rules: Vec<PublicRule>,
}

impl PublicEndpointMatcher {
    pub fn with_defaults() -> Self {
        let entries: &[(Method, &str)] = &[
            (Method::POST, "/auth-service/api/v1/authentication/sign-in"),
            (Method::POST, "/auth-service/api/v1/authentication/access-token"),
            (Method::POST, "/auth-service/api/v1/authentication/mobile/biometric-sign-in"),
            (Method::POST, "/auth-service/api/v1/authentication/mobile/biometric-register"),
            (Method::POST, "/auth-service/api/v1/authentication/mobile/biometric-revoke"),
            (Method::POST, "/auth-service/api/v1/admin/authentication/sign-in"),
            (Method::POST, "/auth-service/api/v1/admin/authentication/access-token"),
            (Method::POST, "/auth-service/api/v1/account/reset-password/init"),
            (Method::POST, "/auth-service/api/v1/account/reset-password/finish"),
            (Method::GET, "/auth-service/api/v1/account/reset-password/verify"),
            (Method::POST, "/auth-service/api/v1/account/otp/reset-password/init"),
            (Method::POST, "/auth-service/api/v1/account/otp/reset-password/finish"),
            (Method::POST, "/auth-service/api/v1/account/otp/reset-password/verify"),
            (Method::POST, "/auth-service/api/v1/account/password/force-change"),
            (Method::GET, "/auth-service/api/v1/users/password-policy"),
            (Method::GET, "/swagger-ui.html"),
            (Method::GET, "/swagger-ui/**"),
            (Method::GET, "/webjars/swagger-ui/**"),
            (Method::GET, "/swagger-resources/**"),
            (Method::GET, "/v3/api-docs/**"),
            (Method::GET, "/eureka"),
            (Method::GET, "/actuator/**"),
            (Method::GET, "/*/actuator/**"),
            (Method::GET, "/common-service/api/v1/modules"),
            (Method::GET, "/common-service/api/v1/shared/file/**"),
            (Method::GET, "/common-service/api/v1/shared/languages/**"),
        ];

        let rules = entries
            .iter()
            .filter_map(|(method, pattern)| {
                Glob::new(pattern).ok().map(|glob| PublicRule {
                    method: method.clone(),
                    matcher: glob.compile_matcher(),
                })
            })
            .collect();

        Self { 
            rules
        }
    }

    pub fn is_public(&self, method: &Method, path: &str) -> bool {
        self.rules
            .iter()
            .any(|rule| &rule.method == method && rule.matcher.is_match(path))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_auth_swagger_actuator_and_shared_public_endpoints() {
        let matcher = PublicEndpointMatcher::with_defaults();

        assert!(matcher.is_public(&Method::POST, "/auth-service/api/v1/authentication/sign-in"));
        assert!(matcher.is_public(&Method::GET, "/swagger-ui/index.html"));
        assert!(matcher.is_public(&Method::GET, "/efs-service/actuator/health"));
        assert!(matcher.is_public(&Method::GET, "/common-service/api/v1/shared/file/a/b.png"));
    }

    #[test]
    fn rejects_wrong_http_method_on_public_path() {
        let matcher = PublicEndpointMatcher::with_defaults();

        assert!(!matcher.is_public(&Method::GET, "/auth-service/api/v1/authentication/sign-in"));
        assert!(!matcher.is_public(&Method::POST, "/common-service/api/v1/modules"));
    }

    #[test]
    fn rejects_protected_business_endpoints() {
        let matcher = PublicEndpointMatcher::with_defaults();

        assert!(!matcher.is_public(&Method::GET, "/efs-service/api/v1/forms"));
        assert!(!matcher.is_public(&Method::POST, "/inventory-service/api/v1/items"));
    }
}