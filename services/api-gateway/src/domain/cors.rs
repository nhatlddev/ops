use std::{sync::Arc, time::{Duration, Instant}};

use ops_common::headers::DEFAULT_ALLOWED_ORIGINS;
use regex::Regex;
use sqlx::PgPool;
use tokio::sync::RwLock;

#[derive(Clone)]
struct CacheOrigin {
    raw: String,
    regex: Option<Regex>,
}

struct CacheInner {
    origin: Vec<CacheOrigin>,
    last_refreshed: Option<Instant>,
}

pub struct CorsOriginCache {
    pool: PgPool,
    ttl: Duration,
    inner: Arc<RwLock<CacheInner>>,
}

impl CorsOriginCache {
    pub fn new(pool: PgPool, ttl_secs: u64) -> Self {
        Self {
            pool,
            ttl: Duration::from_secs(ttl_secs),
            inner: Arc::new(RwLock::new(CacheInner { 
                origin: Self::fallback_origins(), 
                last_refreshed: None,
            }))
        }
    }

    /// Creates an in-memory pre-warmed cache without requiring a live database connection.
    pub fn from_static(pool: PgPool, origins: &[&str], ttl_secs: u64) -> Self {
        let parsed = Self::compile_origins(origins.iter().map(|s| (*s).to_string()));

        Self {
            pool, 
            ttl: Duration::from_secs(ttl_secs), 
            inner: Arc::new(RwLock::new(CacheInner { 
                origin: parsed, 
                last_refreshed: Some(Instant::now()),
            })),
        }
    }

    pub async fn refresh_from_db(&self) {
        let query_result: Result<Vec<String>, _> = sqlx::query_scalar("SELECT origin FROM auth.allowed_origins")
            .fetch_all(&self.pool)
            .await;

        match query_result {
            Ok(rows) if !rows.is_empty() => {
                let parsed = Self::compile_origins(rows);

                let mut guard = self.inner.write().await;
                guard.origin = parsed;
                guard.last_refreshed = Some(Instant::now());
            }

            Ok(_) => {
                tracing::warn!("auth.allowed_origins returned 0 rows; keeping fallback origins");
            }

            Err(err) => {
                tracing::warn!(error = %err, "Failed to refresh auth.allowed_origins; keeping cached origins");
            }
        }
    }

    pub async fn resolve_allow_origin(&self, request_origin: Option<&str>) -> String {
        self.ensure_fresh().await;

        let guard = self.inner.read().await;
        if let Some(origin) = request_origin {
            let matched = guard.origin.iter().any(|entry| {
                entry.raw == origin
                    || entry.regex.as_ref().is_some_and(|re| re.is_match(origin))  
            });

            if matched {
                return origin.to_string();
            }
        }

        guard.origin
            .first()
            .map(|entry| entry.raw.clone())
            .unwrap_or_else(|| "*".to_string())
    }

    fn compile_origins<I>(rows: I) -> Vec<CacheOrigin>
    where 
        I: IntoIterator<Item = String>
    {
        rows.into_iter()
            .map(|raw| {
                let anchored = format!("^(?:{raw})$");
                CacheOrigin {
                    raw,
                    regex: Regex::new(&anchored).ok(),
                }
            })
            .collect()
    }

    fn fallback_origins() -> Vec<CacheOrigin> {
        DEFAULT_ALLOWED_ORIGINS
            .iter()
            .map(|raw| CacheOrigin {
                raw: (*raw).to_string(),
                regex: None,
            })
            .collect()
    }

    async fn ensure_fresh(&self) {
        let needs_refresh = {
            let guard = self.inner.read().await;
            match guard.last_refreshed {
                Some(ts) => ts.elapsed() >= self.ttl,
                None => true,
            }
        };

        if needs_refresh { 
            self.refresh_from_db().await;
        }
    }
}

#[cfg(test)]
mod tests {
    use sqlx::postgres::PgPoolOptions;

    use super::*;

    fn lazy_dummy_pool() -> PgPool {
        PgPoolOptions::new()
            .connect_lazy("postgres://unused:unused@127.0.0.1:1/unused")
            .expect("valid dummy postgres url")
    }

    #[tokio::test]
    async fn matches_exact_and_regex_origins() {
        let cache = CorsOriginCache::from_static(
            lazy_dummy_pool(),
            &["http://localhost:4200", r"https://.*\.upbd\.net"],
            3600,
        );

        assert_eq!(
            cache.resolve_allow_origin(Some("http://localhost:4200")).await,
            "http://localhost:4200"
        );

        assert_eq!(
            cache.resolve_allow_origin(Some("https://efs.upbd.net")).await,
            "https://efs.upbd.net"
        );
    }

    #[tokio::test]
    async fn falls_back_to_first_origin_when_missing_or_unmatched() {
        let cache = CorsOriginCache::from_static(
            lazy_dummy_pool(),
            &["http://localhost:4200", "https://efs.upbd.net"],
            3600,
        );

        assert_eq!(
            cache.resolve_allow_origin(Some("https://evil.example.com")).await,
            "http://localhost:4200"
        );
        
        assert_eq!(
            cache.resolve_allow_origin(None).await,
            "http://localhost:4200"
        );
    }
}