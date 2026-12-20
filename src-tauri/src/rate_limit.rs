use crate::*;

use axum::extract::State;
use axum::http::{HeaderValue, StatusCode};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use dashmap::DashMap;
use parking_lot::RwLock;
use std::sync::Arc;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

// ── Token Bucket ──

/// A classic token-bucket rate limiter.
///
/// Tokens refill continuously at `refill_rate` tokens/second up to `max_tokens`.
/// Each request consumes one or more tokens; if insufficient tokens are
/// available the request is rejected.
pub struct TokenBucket {
    pub tokens: f64,
    pub last_refill: Instant,
    pub max_tokens: f64,
    pub refill_rate: f64, // tokens per second
}

impl TokenBucket {
    /// Create a new bucket that starts full.
    pub fn new(max_tokens: u32, refill_rate: f64) -> Self {
        Self {
            tokens: max_tokens as f64,
            last_refill: Instant::now(),
            max_tokens: max_tokens as f64,
            refill_rate,
        }
    }

    /// Refill based on elapsed time, then try to consume `tokens`.
    /// Returns `true` if the tokens were consumed, `false` if not enough were
    /// available.
    pub fn try_consume(&mut self, tokens: f64) -> bool {
        let now = Instant::now();
        let elapsed = now.duration_since(self.last_refill).as_secs_f64();
        self.tokens = (self.tokens + elapsed * self.refill_rate).min(self.max_tokens);
        self.last_refill = now;

        if self.tokens >= tokens {
            self.tokens -= tokens;
            true
        } else {
            false
        }
    }

    /// Return the current number of tokens (truncated to a whole number).
    pub fn remaining(&self) -> u32 {
        let now = Instant::now();
        let elapsed = now.duration_since(self.last_refill).as_secs_f64();
        let effective = (self.tokens + elapsed * self.refill_rate).min(self.max_tokens);
        effective as u32
    }
}

// ── Rate Limiter ──

/// Shared rate-limiter state that can be injected into Axum as middleware.
pub struct RateLimiter {
    pub config: RwLock<RateLimitConfig>,
    pub buckets: DashMap<String, TokenBucket>,
}

impl RateLimiter {
    pub fn new(config: RateLimitConfig) -> Self {
        Self {
            config: RwLock::new(config),
            buckets: DashMap::new(),
        }
    }

    /// Check whether `consumer_id` (IP address or auth token) is allowed to
    /// make a request right now.
    ///
    /// Returns:
    /// - `Ok((remaining, reset_epoch))` on success, where `remaining` is the
    ///   approximate number of tokens left and `reset_epoch` is the Unix
    ///   timestamp (seconds) at which the bucket will be fully refilled.
    /// - `Err((limit, reset_epoch, retry_after_secs))` when the consumer has
    ///   exceeded the rate limit.
    pub fn check_rate_limit(
        &self,
        consumer_id: &str,
    ) -> Result<(u32, u64), (u32, u64, u32)> {
        let cfg = self.config.read();

        if !cfg.enabled {
            // Rate limiting disabled -- always allow.
            let now_epoch = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs();
            return Ok((cfg.requests_per_minute, now_epoch + 60));
        }

        // Whitelisted consumers bypass rate limiting.
        if self.is_whitelisted_inner(&cfg, consumer_id) {
            let now_epoch = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs();
            return Ok((cfg.requests_per_minute, now_epoch + 60));
        }

        let max_tokens = cfg.burst_size;
        let refill_rate = cfg.requests_per_minute as f64 / 60.0; // tokens/sec
        let limit = cfg.requests_per_minute;

        // Drop the read-lock before mutating the bucket map.
        drop(cfg);

        // Bound bucket map growth by pruning idle entries before inserting new keys.
        const MAX_BUCKETS: usize = 10_000;
        const IDLE_TTL: std::time::Duration = std::time::Duration::from_secs(600);
        if self.buckets.len() >= MAX_BUCKETS && !self.buckets.contains_key(consumer_id) {
            let now = Instant::now();
            self.buckets
                .retain(|_, b| now.duration_since(b.last_refill) < IDLE_TTL);
            if self.buckets.len() >= MAX_BUCKETS {
                self.buckets.clear();
            }
        }

        // Lazily create a bucket for new consumers.
        let mut bucket = self
            .buckets
            .entry(consumer_id.to_string())
            .or_insert_with(|| TokenBucket::new(max_tokens, refill_rate));

        let now_epoch = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();

        if bucket.try_consume(1.0) {
            let remaining = bucket.remaining();
            // Estimate when the bucket will be full again.
            let deficit = bucket.max_tokens - bucket.tokens;
            let refill_secs = if refill_rate > 0.0 {
                (deficit / refill_rate).ceil() as u64
            } else {
                60
            };
            let reset_epoch = now_epoch + refill_secs;
            Ok((remaining, reset_epoch))
        } else {
            // How long until at least 1 token is available?
            let deficit = 1.0 - bucket.tokens;
            let retry_after = if refill_rate > 0.0 {
                (deficit / refill_rate).ceil() as u32
            } else {
                60
            };
            let reset_epoch = now_epoch + retry_after as u64;
            Err((limit, reset_epoch, retry_after))
        }
    }

    /// Returns `true` when the given consumer identifier (IP or token) appears
    /// in either the `whitelist_tokens` or `whitelist_ips` lists.
    pub fn is_whitelisted(&self, consumer_id: &str) -> bool {
        let cfg = self.config.read();
        self.is_whitelisted_inner(&cfg, consumer_id)
    }

    /// Inner helper that operates on an already-locked config reference so the
    /// caller can avoid a second lock acquisition.
    fn is_whitelisted_inner(&self, cfg: &RateLimitConfig, consumer_id: &str) -> bool {
        if let Some(ip) = consumer_id.strip_prefix("ip:") {
            return cfg.whitelist_ips.iter().any(|w| w == ip);
        }
        if let Some(tok) = consumer_id.strip_prefix("token:") {
            return cfg.whitelist_tokens.iter().any(|w| w == tok);
        }
        cfg.whitelist_ips.iter().any(|ip| ip == consumer_id)
            || cfg.whitelist_tokens.iter().any(|tok| tok == consumer_id)
    }

    /// Hot-swap the rate-limit configuration and reset existing buckets so
    /// updated limits/burst sizes take effect immediately.
    pub fn update_config(&self, config: RateLimitConfig) {
        *self.config.write() = config;
        self.buckets.clear();
    }

    /// Return a clone of the current configuration.
    pub fn get_config(&self) -> RateLimitConfig {
        self.config.read().clone()
    }
}

// ── Axum Middleware ──

/// Axum middleware layer that enforces the token-bucket rate limit.
///
/// The consumer is identified by, in order of preference:
/// 1. The bearer token from the `Authorization` header.
/// 2. The `X-Forwarded-For` header (first address).
/// 3. The connected peer's socket address.
/// 4. A fallback string `"unknown"`.
///
/// On success the following response headers are set:
/// - `X-RateLimit-Limit`     – the maximum requests per minute.
/// - `X-RateLimit-Remaining` – approximate tokens remaining.
/// - `X-RateLimit-Reset`     – Unix epoch (seconds) when the bucket resets.
///
/// On failure a `429 Too Many Requests` response is returned with the same
/// headers plus `Retry-After`.
pub async fn rate_limit_middleware(
    State(limiter): State<Arc<RateLimiter>>,
    req: axum::extract::Request,
    next: Next,
) -> Response {
    // ── Determine consumer identity ──
    let consumer_id = extract_consumer_id(&req);

    // ── Check rate limit ──
    match limiter.check_rate_limit(&consumer_id) {
        Ok((remaining, reset_epoch)) => {
            let limit = limiter.config.read().requests_per_minute;
            let mut response = next.run(req).await;

            // Attach rate-limit headers to the successful response.
            let headers = response.headers_mut();
            set_header(headers, "X-RateLimit-Limit", limit);
            set_header(headers, "X-RateLimit-Remaining", remaining);
            set_header(headers, "X-RateLimit-Reset", reset_epoch);

            response
        }
        Err((limit, reset_epoch, retry_after)) => {
            // Build a 429 response with informative headers.
            let body = serde_json::json!({
                "error": "Too Many Requests",
                "message": format!(
                    "Rate limit exceeded. Try again in {} second{}.",
                    retry_after,
                    if retry_after == 1 { "" } else { "s" }
                ),
                "retry_after": retry_after,
            });

            let mut response = (
                StatusCode::TOO_MANY_REQUESTS,
                axum::Json(body),
            )
                .into_response();

            let headers = response.headers_mut();
            set_header(headers, "X-RateLimit-Limit", limit);
            set_header(headers, "X-RateLimit-Remaining", 0u32);
            set_header(headers, "X-RateLimit-Reset", reset_epoch);
            set_header(headers, "Retry-After", retry_after);

            response
        }
    }
}

// ── Helpers ──

/// Extract a consumer identity string from the request.
fn extract_consumer_id(req: &axum::extract::Request) -> String {
    // 1. Bearer token from Authorization header.
    if let Some(auth) = req.headers().get(axum::http::header::AUTHORIZATION) {
        if let Ok(value) = auth.to_str() {
            let trimmed = value.trim();
            if let Some(token) = trimmed.strip_prefix("Bearer ") {
                let token = token.trim();
                if !token.is_empty() {
                    return format!("token:{token}");
                }
            }
            // Fall through if the header is present but not a bearer token.
        }
    }

    // 2. X-Forwarded-For header (first IP in chain).
    if let Some(xff) = req.headers().get("x-forwarded-for") {
        if let Ok(value) = xff.to_str() {
            if let Some(first_ip) = value.split(',').next() {
                let ip = first_ip.trim();
                if !ip.is_empty() {
                    return format!("ip:{ip}");
                }
            }
        }
    }

    // 3. Connected peer address from request extensions.
    if let Some(addr) = req
        .extensions()
        .get::<axum::extract::ConnectInfo<std::net::SocketAddr>>()
    {
        return format!("ip:{}", addr.0.ip());
    }

    // 4. Fallback.
    "unknown".to_string()
}

/// Set a header value from any `Display` type, ignoring conversion failures.
fn set_header(
    headers: &mut axum::http::HeaderMap,
    name: &'static str,
    value: impl std::fmt::Display,
) {
    if let Ok(v) = HeaderValue::from_str(&value.to_string()) {
        headers.insert(name, v);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_whitelist_ip_strips_prefix_and_bypasses_limit() {
        let cfg = RateLimitConfig {
            enabled: true,
            requests_per_minute: 1,
            burst_size: 1,
            whitelist_ips: vec!["127.0.0.1".to_string()],
            whitelist_tokens: vec!["dev-token".to_string()],
            ..RateLimitConfig::default()
        };
        let limiter = RateLimiter::new(cfg);
        assert!(limiter.is_whitelisted("ip:127.0.0.1"));
        assert!(limiter.is_whitelisted("token:dev-token"));
        assert!(!limiter.is_whitelisted("ip:10.0.0.5"));

        for _ in 0..10 {
            assert!(limiter.check_rate_limit("ip:127.0.0.1").is_ok());
        }
    }
}
