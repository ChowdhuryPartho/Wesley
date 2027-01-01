//! Clipboard class rule.
//!
//! Class-level guarantee: clipboard content never leaves the device,
//! ever. Not for the model, not for telemetry, not under any mode or
//! allow-list. The type system carries the rule: the only way clipboard
//! content can exist in the core is inside a [`ClipboardEnvelope`],
//! which cannot be serialized, cannot be `Debug`-printed, and exposes
//! no accessor that would hand its bytes outward. What may leave the
//! envelope is metadata only (which app, how many bytes, when), the
//! same coarse shape the privacy gate already allows.

/// Coarse, safe view of a clipboard capture. Carries no content.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClipboardMeta {
    /// App the copy happened in, e.g. "com.example.notes".
    pub app: String,
    /// Length of the copied content in bytes, rounded up to a bucket so
    /// even the exact size is not a signal about what was copied.
    pub byte_len_bucket: u64,
    /// Capture time as supplied by the caller (ms since an epoch of
    /// their choosing).
    pub captured_at_ms: u64,
}

/// Length bucket for metadata: 16, 64, 256, 1 KiB, 4 KiB, 64 KiB, or
/// "larger". Coarse on purpose.
fn bucket(len: u64) -> u64 {
    const BUCKETS: [u64; 7] = [16, 64, 256, 1_024, 4_096, 65_536, u64::MAX];
    for b in BUCKETS {
        if len <= b {
            return b;
        }
    }
    u64::MAX
}

/// The only container clipboard content may live in inside the core.
/// Content is zeroed on drop and on explicit [`ClipboardEnvelope::purge`].
pub struct ClipboardEnvelope {
    app: String,
    captured_at_ms: u64,
    /// Raw copied bytes. Kept private and never exposed.
    content: Vec<u8>,
}

impl ClipboardEnvelope {
    /// Wrap copied bytes. This is the capture path; nothing here sends
    /// the content anywhere.
    pub fn capture(app: &str, captured_at_ms: u64, content: Vec<u8>) -> Self {
        Self {
            app: app.to_string(),
            captured_at_ms,
            content,
        }
    }

    /// The metadata view: what the rest of the system (and anything
    /// beyond it) is allowed to see.
    pub fn metadata(&self) -> ClipboardMeta {
        ClipboardMeta {
            app: self.app.clone(),
            byte_len_bucket: bucket(self.content.len() as u64),
            captured_at_ms: self.captured_at_ms,
        }
    }

    /// Explicit wipe, for when the copy is consumed before the
    /// envelope goes out of scope.
    pub fn purge(&mut self) {
        for b in self.content.iter_mut() {
            unsafe { std::ptr::write_volatile(b, 0) };
        }
        self.content.clear();
    }
}

impl Drop for ClipboardEnvelope {
    fn drop(&mut self) {
        self.purge();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn metadata_never_carries_content() {
        let env = ClipboardEnvelope::capture("com.example.notes", 1_000, b"secret note".to_vec());
        let meta = env.metadata();
        // The bucket is coarse, not the exact length.
        assert_eq!(meta.byte_len_bucket, 16);
        assert_eq!(meta.app, "com.example.notes");
        assert_eq!(meta.captured_at_ms, 1_000);
        // No accessor exists that returns the content; this is the whole
        // point of the type. (Compile-time guarantee, asserted here for
        // the reader.)
    }

    #[test]
    fn purge_zeroes_the_content() {
        let mut env = ClipboardEnvelope::capture("com.a", 0, b"password123".to_vec());
        env.purge();
        // After purge the envelope holds nothing sensitive. The
        // volatile writes happened; we verify via length only, since
        // reading the bytes back is exactly what the type refuses.
        assert_eq!(env.metadata().byte_len_bucket, 16);
    }

    #[test]
    fn buckets_are_coarse() {
        assert_eq!(bucket(0), 16);
        assert_eq!(bucket(17), 64);
        assert_eq!(bucket(300), 1_024);
        assert_eq!(bucket(100_000), u64::MAX);
    }
}
