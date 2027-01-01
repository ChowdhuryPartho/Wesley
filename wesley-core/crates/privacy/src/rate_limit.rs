//! Capture rate limiting.
//!
//! No more than one captured frame per app per window. This bounds how
//! fast any source (a hostile app flashing content, a runaway capture
//! loop, a compromised accessibility service) can stream screens
//! through the privacy gate, before the gate itself decides anything.
//! The clock is injected by the caller, so tests run instantly and the
//! Android shell can supply its own monotonic time.

use std::collections::HashMap;

/// Default window: one frame per app per 250 ms.
pub const DEFAULT_MIN_INTERVAL_MS: u64 = 250;

/// Cap on tracked apps so a flood of spoofed package ids cannot grow
/// this map without bound. Past the cap the oldest entry is evicted.
const DEFAULT_MAX_APPS: usize = 512;

#[derive(Debug)]
pub struct CaptureRateLimiter {
    min_interval_ms: u64,
    max_apps: usize,
    last_seen_ms: HashMap<String, u64>,
}

impl CaptureRateLimiter {
    pub fn new(min_interval_ms: u64) -> Self {
        Self {
            min_interval_ms: min_interval_ms.max(1),
            max_apps: DEFAULT_MAX_APPS,
            last_seen_ms: HashMap::new(),
        }
    }

    /// May a frame from `app` be captured at `now_ms`? Returns true at
    /// most once per window per app and records the acceptance.
    pub fn allow_capture(&mut self, app: &str, now_ms: u64) -> bool {
        match self.last_seen_ms.get(app) {
            Some(&last) if now_ms.saturating_sub(last) < self.min_interval_ms => false,
            _ => {
                if self.last_seen_ms.len() >= self.max_apps && !self.last_seen_ms.contains_key(app)
                {
                    self.evict_one();
                }
                self.last_seen_ms.insert(app.to_string(), now_ms);
                true
            }
        }
    }

    /// How long until `app` may capture again (0 means right now).
    pub fn cooldown_ms(&self, app: &str, now_ms: u64) -> u64 {
        match self.last_seen_ms.get(app) {
            Some(&last) => self
                .min_interval_ms
                .saturating_sub(now_ms.saturating_sub(last)),
            None => 0,
        }
    }

    fn evict_one(&mut self) {
        if let Some(oldest) = self
            .last_seen_ms
            .iter()
            .min_by_key(|(_, &ms)| ms)
            .map(|(k, _)| k.clone())
        {
            self.last_seen_ms.remove(&oldest);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_frame_per_window_per_app() {
        let mut limiter = CaptureRateLimiter::new(250);
        assert!(limiter.allow_capture("com.a", 1_000));
        assert!(!limiter.allow_capture("com.a", 1_100));
        assert!(!limiter.allow_capture("com.a", 1_249));
        assert!(limiter.allow_capture("com.a", 1_250));
    }

    #[test]
    fn apps_are_rate_limited_independently() {
        let mut limiter = CaptureRateLimiter::new(250);
        assert!(limiter.allow_capture("com.a", 1_000));
        assert!(limiter.allow_capture("com.b", 1_000));
    }

    #[test]
    fn cooldown_reports_remaining_window() {
        let mut limiter = CaptureRateLimiter::new(250);
        assert!(limiter.allow_capture("com.a", 1_000));
        assert_eq!(limiter.cooldown_ms("com.a", 1_100), 150);
        assert_eq!(limiter.cooldown_ms("com.a", 1_300), 0);
        assert_eq!(limiter.cooldown_ms("com.unknown", 1_100), 0);
    }

    #[test]
    fn tracked_apps_cannot_grow_without_bound() {
        let mut limiter = CaptureRateLimiter::new(1);
        for i in 0..(DEFAULT_MAX_APPS + 32) {
            assert!(limiter.allow_capture(&format!("com.app{i}"), i as u64 + 1));
        }
        assert!(limiter.last_seen_ms.len() <= DEFAULT_MAX_APPS);
    }
}
