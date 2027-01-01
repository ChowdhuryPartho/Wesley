//! Action retry with backoff.
//!
//! A transient failure (the app is still animating, the executor is
//! mid-frame) should be retried with an increasing delay, never hammered.
//! This is the policy the executor consults; it holds no clock, so tests
//! run instantly and the Android shell supplies real time.

/// Exponential backoff policy. Delay after attempt N (1-based) is
/// base * 2^(N-1), capped at max. Attempts beyond `max_attempts` are
/// refused: a stuck action fails loudly instead of retrying forever.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RetryPolicy {
    pub max_attempts: u32,
    pub base_delay_ms: u64,
    pub max_delay_ms: u64,
}

impl Default for RetryPolicy {
    fn default() -> Self {
        Self {
            max_attempts: 3,
            base_delay_ms: 250,
            max_delay_ms: 4_000,
        }
    }
}

impl RetryPolicy {
    pub fn new(max_attempts: u32, base_delay_ms: u64, max_delay_ms: u64) -> Self {
        Self {
            max_attempts: max_attempts.max(1),
            base_delay_ms: base_delay_ms.max(1),
            max_delay_ms: max_delay_ms.max(base_delay_ms.max(1)),
        }
    }

    /// May attempt N (1-based) happen at all?
    pub fn may_attempt(&self, attempt: u32) -> bool {
        attempt >= 1 && attempt <= self.max_attempts
    }

    /// Delay to wait before attempt N (1-based). Attempt 1 has no
    /// preceding delay (returns 0); attempt 2 waits base, attempt 3
    /// waits 2x base, and so on up to the cap.
    pub fn delay_before_attempt(&self, attempt: u32) -> u64 {
        if attempt <= 1 {
            return 0;
        }
        let exp = (attempt - 1).min(16);
        (self.base_delay_ms.saturating_mul(1 << (exp - 1))).min(self.max_delay_ms)
    }

    /// One step the executor runs: is there another try, and how long
    /// to wait first? Returns None when the attempts are exhausted.
    pub fn next_try(&self, attempts_so_far: u32) -> Option<u64> {
        let next = attempts_so_far + 1;
        if !self.may_attempt(next) {
            return None;
        }
        Some(self.delay_before_attempt(next))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_policy_is_three_tries_with_backoff() {
        let p = RetryPolicy::default();
        assert_eq!(p.next_try(0), Some(0));
        assert_eq!(p.next_try(1), Some(250));
        assert_eq!(p.next_try(2), Some(500));
        assert_eq!(p.next_try(3), None);
    }

    #[test]
    fn backoff_doubles_and_caps() {
        let p = RetryPolicy::new(10, 100, 1_000);
        assert_eq!(p.delay_before_attempt(2), 100);
        assert_eq!(p.delay_before_attempt(3), 200);
        assert_eq!(p.delay_before_attempt(4), 400);
        assert_eq!(p.delay_before_attempt(5), 800);
        assert_eq!(p.delay_before_attempt(6), 1_000);
        assert_eq!(p.delay_before_attempt(7), 1_000);
    }

    #[test]
    fn exhausted_policy_refuses() {
        let p = RetryPolicy::new(1, 100, 100);
        assert!(p.may_attempt(1));
        assert!(!p.may_attempt(2));
        assert_eq!(p.next_try(1), None);
    }

    #[test]
    fn construction_clamps_hostile_values() {
        let p = RetryPolicy::new(0, 0, 0);
        assert!(p.may_attempt(1));
        assert_eq!(p.delay_before_attempt(2), 1);
        let q = RetryPolicy::new(3, 10, 5);
        assert!(q.delay_before_attempt(3) >= q.delay_before_attempt(2));
    }
}
