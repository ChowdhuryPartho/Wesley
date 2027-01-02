//! Per-provider proposal ingest rate limiting.
//!
//! A misbehaving or compromised provider must not be able to flood the
//! action queue: a model that outputs thousands of proposals a second
//! would otherwise turn "the model proposes" into "the model controls
//! the device's tempo". This limiter is the queue-side circuit
//! breaker: each provider gets its own sliding window, and once a
//! provider is over its budget its proposals are refused until the
//! window drains. Refusal is loud at the ingest boundary (the batch is
//! refused whole, consistent with all-or-nothing ingest), never
//! silently dropped.

use std::collections::{HashMap, VecDeque};

/// How long a proposal stays on the sliding window.
pub const DEFAULT_WINDOW_MS: u64 = 1_000;

/// Default budget: 20 proposals a second per provider. A healthy agent
/// emits a handful per turn; 20 leaves room for fast loops without
/// letting a flood through.
pub const DEFAULT_MAX_PER_WINDOW: u32 = 20;

#[derive(Debug, Default)]
struct ProviderWindow {
    admitted_at: VecDeque<u64>,
}

/// Sliding-window rate limiter, one window per provider name.
#[derive(Debug, Default)]
pub struct IngestLimiter {
    max_per_window: u32,
    window_ms: u64,
    windows: HashMap<String, ProviderWindow>,
}

impl IngestLimiter {
    pub fn new(max_per_window: u32, window_ms: u64) -> Self {
        Self {
            max_per_window,
            window_ms,
            windows: HashMap::new(),
        }
    }

    /// May this provider ingest one more proposal at `now_ms`?
    pub fn admit(&mut self, provider: &str, now_ms: u64) -> bool {
        let w = self.windows.entry(provider.to_string()).or_default();
        // the window is (now - window_ms, now]; before now reaches the
        // window width, nothing can have aged out
        if now_ms >= self.window_ms {
            let horizon = now_ms - self.window_ms;
            while w.admitted_at.front().is_some_and(|&t| t <= horizon) {
                w.admitted_at.pop_front();
            }
        }
        if w.admitted_at.len() as u32 >= self.max_per_window {
            return false;
        }
        w.admitted_at.push_back(now_ms);
        true
    }

    /// May this provider ingest a whole batch of `n` proposals at once
    /// without splitting it mid-way? True only if the entire batch fits
    /// the remaining budget; nothing is recorded unless it does.
    pub fn admit_batch(&mut self, provider: &str, n: u32, now_ms: u64) -> bool {
        let w = self.windows.entry(provider.to_string()).or_default();
        // the window is (now - window_ms, now]; before now reaches the
        // window width, nothing can have aged out
        if now_ms >= self.window_ms {
            let horizon = now_ms - self.window_ms;
            while w.admitted_at.front().is_some_and(|&t| t <= horizon) {
                w.admitted_at.pop_front();
            }
        }
        let remaining = self
            .max_per_window
            .saturating_sub(w.admitted_at.len() as u32);
        remaining >= n
    }

    /// Record a batch that [`IngestLimiter::admit_batch`] approved.
    pub fn record_batch(&mut self, provider: &str, n: u32, now_ms: u64) {
        let w = self.windows.entry(provider.to_string()).or_default();
        for _ in 0..n {
            w.admitted_at.push_back(now_ms);
        }
    }

    /// Clear one provider's window (new turn, user interaction, or the
    /// provider was swapped out).
    pub fn reset(&mut self, provider: &str) {
        self.windows.remove(provider);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn under_budget_is_admitted() {
        let mut l = IngestLimiter::new(3, 1_000);
        assert!(l.admit("p", 0));
        assert!(l.admit("p", 100));
        assert!(l.admit("p", 200));
    }

    #[test]
    fn over_budget_is_refused_until_the_window_drains() {
        let mut l = IngestLimiter::new(3, 1_000);
        for t in [0, 100, 200] {
            assert!(l.admit("p", t));
        }
        assert!(!l.admit("p", 300));
        assert!(!l.admit("p", 999));
        // the first admission left the window at t=1000: budget returns
        assert!(l.admit("p", 1_000));
    }

    #[test]
    fn providers_are_isolated() {
        let mut l = IngestLimiter::new(1, 1_000);
        assert!(l.admit("a", 0));
        assert!(!l.admit("a", 10));
        assert!(l.admit("b", 10));
    }

    #[test]
    fn batch_admission_is_all_or_nothing() {
        let mut l = IngestLimiter::new(5, 1_000);
        assert!(l.admit_batch("p", 4, 0));
        l.record_batch("p", 4, 0);
        // only one slot left: a batch of 2 is refused whole
        assert!(!l.admit_batch("p", 2, 100));
        assert!(l.admit_batch("p", 1, 100));
        l.record_batch("p", 1, 100);
        assert!(!l.admit("p", 200));
        // and the window drains as admissions age out
        assert!(l.admit_batch("p", 5, 2_000));
    }

    #[test]
    fn reset_clears_one_provider_only() {
        let mut l = IngestLimiter::new(1, 1_000);
        assert!(l.admit("a", 0));
        assert!(l.admit("b", 0));
        l.reset("a");
        assert!(l.admit("a", 10));
        assert!(!l.admit("b", 10));
    }
}
