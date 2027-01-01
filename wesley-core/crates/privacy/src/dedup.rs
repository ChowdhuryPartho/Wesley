//! Frame deduplication.
//!
//! An identical screen must not be captured, sent, or processed twice.
//! This sits behind the privacy gate and the rate limiter: only frames
//! that were allowed in the first place reach here.
//!
//! Identity is a 64-bit FNV-1a hash of the frame content. FNV is chosen
//! on purpose: no third-party dependency in the security path, a stable
//! algorithm across platforms and releases, and a fixed-size digest we
//! can store for every recent frame without holding the frames
//! themselves.

use std::collections::HashMap;

/// A small FNV-1a (64-bit) implementation. Deliberately in-tree: the
/// dedup path is part of the security story and must not gain a
/// dependency just to hash bytes.
pub fn fnv1a64(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in bytes {
        hash ^= b as u64;
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

/// Default number of recent hashes kept per app. Large enough to catch
/// an app flipping between two screens (A, B, A, B) as duplicates on the
/// A returns, small enough to stay cheap.
pub const DEFAULT_RECENT_PER_APP: usize = 8;

/// Hard cap on tracked apps, same reasoning as the rate limiter.
const DEFAULT_MAX_APPS: usize = 512;

#[derive(Debug)]
pub struct FrameDedup {
    recent_per_app: usize,
    max_apps: usize,
    seen: HashMap<String, Vec<u64>>,
}

impl FrameDedup {
    pub fn new() -> Self {
        Self {
            recent_per_app: DEFAULT_RECENT_PER_APP,
            max_apps: DEFAULT_MAX_APPS,
            seen: HashMap::new(),
        }
    }

    /// Was this exact frame content already seen for `app` recently?
    /// A new (non-duplicate) frame is remembered. Callers that drop a
    /// duplicate frame cost nothing; callers that forward a new frame
    /// must still run it through the privacy gate themselves.
    pub fn is_duplicate(&mut self, app: &str, content: &[u8]) -> bool {
        let hash = fnv1a64(content);
        if self.seen.len() >= self.max_apps && !self.seen.contains_key(app) {
            self.evict_one();
        }
        let recent = self.seen.entry(app.to_string()).or_default();
        if recent.contains(&hash) {
            return true;
        }
        recent.push(hash);
        if recent.len() > self.recent_per_app {
            recent.remove(0);
        }
        false
    }

    fn evict_one(&mut self) {
        if let Some(oldest) = self.seen.keys().next().cloned() {
            self.seen.remove(&oldest);
        }
    }
}

impl Default for FrameDedup {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identical_frame_is_a_duplicate() {
        let mut dedup = FrameDedup::new();
        assert!(!dedup.is_duplicate("com.a", b"screen content v1"));
        assert!(dedup.is_duplicate("com.a", b"screen content v1"));
    }

    #[test]
    fn changed_frame_is_not() {
        let mut dedup = FrameDedup::new();
        assert!(!dedup.is_duplicate("com.a", b"screen content v1"));
        assert!(!dedup.is_duplicate("com.a", b"screen content v2"));
    }

    #[test]
    fn apps_do_not_share_hashes() {
        let mut dedup = FrameDedup::new();
        assert!(!dedup.is_duplicate("com.a", b"same"));
        assert!(!dedup.is_duplicate("com.b", b"same"));
    }

    #[test]
    fn flip_flopping_screens_are_caught_on_return() {
        let mut dedup = FrameDedup::new();
        let a = b"chat list";
        let b = b"chat thread";
        assert!(!dedup.is_duplicate("com.a", a));
        assert!(!dedup.is_duplicate("com.a", b));
        // A again, within the recent window: duplicate.
        assert!(dedup.is_duplicate("com.a", a));
    }

    #[test]
    fn one_bit_flip_is_a_different_frame() {
        let mut dedup = FrameDedup::new();
        assert!(!dedup.is_duplicate("com.a", b"frame"));
        assert!(!dedup.is_duplicate("com.a", b"framF"));
    }

    #[test]
    fn tracked_apps_cannot_grow_without_bound() {
        let mut dedup = FrameDedup::new();
        for i in 0..(DEFAULT_MAX_APPS + 16) {
            assert!(!dedup.is_duplicate(&format!("com.app{i}"), b"x"));
        }
        assert!(dedup.seen.len() <= DEFAULT_MAX_APPS);
    }

    #[test]
    fn fnv_matches_the_reference_vectors() {
        // FNV-1a 64-bit test vectors from the published reference.
        assert_eq!(fnv1a64(b""), 0xcbf29ce484222325);
        assert_eq!(fnv1a64(b"a"), 0xaf63dc4c8601ec8c);
        assert_eq!(fnv1a64(b"foobar"), 0x85944171f73967e8);
    }
}
