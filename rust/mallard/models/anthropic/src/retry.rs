use std::time::Duration;

use super::ModelError;
use reqwest::header::HeaderMap;

pub const MAX_RETRIES: u32 = 4;
const MAX_WAIT: Duration = Duration::from_secs(60);

pub fn after_status(error: &ModelError, headers: &HeaderMap, attempt: u32) -> Option<Duration> {
    let status = error.status?;
    if error.spend_limit() {
        return None;
    }
    let should = match headers.get("x-should-retry").and_then(|v| v.to_str().ok()) {
        Some("true") => true,
        Some("false") => false,
        _ => matches!(status, 408 | 409 | 429 | 500..=599),
    };
    if !should || attempt >= MAX_RETRIES {
        return None;
    }
    let wait = requested(headers).unwrap_or_else(|| backoff(attempt));
    (wait <= MAX_WAIT).then_some(wait)
}

pub fn after_network_error(attempt: u32) -> Option<Duration> {
    (attempt < MAX_RETRIES).then(|| backoff(attempt))
}

fn requested(headers: &HeaderMap) -> Option<Duration> {
    let number = |name: &str| {
        headers
            .get(name)?
            .to_str()
            .ok()?
            .trim()
            .parse::<f64>()
            .ok()
            .filter(|n| n.is_finite() && (0.0..86_400.0 * 1000.0).contains(n))
    };
    number("retry-after-ms")
        .map(|ms| Duration::from_secs_f64(ms / 1000.0))
        .or_else(|| number("retry-after").map(|s| Duration::from_secs_f64(s.min(86_400.0))))
}

fn backoff(attempt: u32) -> Duration {
    let seconds = (0.5 * 2f64.powi(attempt as i32)).min(8.0);
    Duration::from_secs_f64(seconds * (1.0 - 0.25 * fastrand::f64()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn rate_limits_retry_but_spend_caps_do_not() {
        let headers = HeaderMap::new();
        let mut body =
            json!({"error": {"type": "rate_limit_error", "message": "Too many requests"}});
        let rate = crate::response_error(Some(429), &body);
        assert!(after_status(&rate, &headers, 0).is_some());
        body["error"]["details"] = json!({"error_code":"enforced_spend_limit_reached"});
        let cap = crate::response_error(Some(429), &body);
        assert_eq!(after_status(&cap, &headers, 0), None);
    }
}
