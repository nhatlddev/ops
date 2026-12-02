use chrono_tz::Tz;


const DEFAULT_TIMEZONE: &str = "Asia/Ho_Chi_Minh";

/// Mirrors `GatewayConfig.normalizeTimezone`: maps legacy `Asia/Saigon` and falls back to `Asia/Ho_Chi_Minh`.
pub fn normalize_timezone(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.eq_ignore_ascii_case("Asia/Saigon") {
        return DEFAULT_TIMEZONE.to_string();
    }

    match trimmed.parse::<Tz>() {
        Ok(tz) => tz.name().to_string(),
        Err(_) => DEFAULT_TIMEZONE.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_legacy_asia_saigon() {
        assert_eq!(normalize_timezone("Asia/Saigon"), "Asia/Ho_Chi_Minh");
        assert_eq!(normalize_timezone("  asia/saigon "), "Asia/Ho_Chi_Minh");
    }

    #[test]
    fn preserves_valid_iana_timezones() {
        assert_eq!(normalize_timezone("UTC"), "UTC");
        assert_eq!(normalize_timezone("Asia/Tokyo"), "Asia/Tokyo");
        assert_eq!(normalize_timezone("America/New_York"), "America/New_York");
    }

    #[test]
    fn falls_back_to_default_on_invalid_timezone() {
        assert_eq!(normalize_timezone("Mars/Olympus"), "Asia/Ho_Chi_Minh");
        assert_eq!(normalize_timezone(""), "Asia/Ho_Chi_Minh");
    }
}