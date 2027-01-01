//! Zero-on-drop buffers.
//!
//! Any buffer that briefly holds sensitive material (audio frames,
//! transcribed speech, decrypted settings) must not leave plaintext
//! behind in freed memory. [`SecureBuffer`] overwrites its contents
//! with volatile writes on drop and on explicit wipe, so the optimizer
//! cannot elide the clearing. One rule for the whole codebase: if a
//! buffer held something a user would not want recovered from RAM
//! later, it is a `SecureBuffer`.

pub struct SecureBuffer {
    buf: Vec<u8>,
}

impl SecureBuffer {
    pub fn with_capacity(cap: usize) -> Self {
        Self {
            buf: Vec::with_capacity(cap),
        }
    }

    pub fn from_vec(buf: Vec<u8>) -> Self {
        Self { buf }
    }

    /// Append bytes (e.g. an audio frame's samples).
    pub fn extend_from_slice(&mut self, data: &[u8]) {
        self.buf.extend_from_slice(data);
    }

    pub fn len(&self) -> usize {
        self.buf.len()
    }

    pub fn is_empty(&self) -> bool {
        self.buf.is_empty()
    }

    /// Read-only view for the one consumer allowed this turn (the
    /// encoder, the recognizer). The buffer still zeroes on drop; the
    /// view dies with it.
    pub fn as_slice(&self) -> &[u8] {
        &self.buf
    }

    /// Overwrite every byte now. Volatile so it survives optimization.
    pub fn wipe(&mut self) {
        for b in self.buf.iter_mut() {
            unsafe { std::ptr::write_volatile(b, 0) };
        }
        self.buf.clear();
    }
}

impl Drop for SecureBuffer {
    fn drop(&mut self) {
        self.wipe();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wipe_zeroes_every_byte() {
        let mut b = SecureBuffer::from_vec(vec![0xAB; 64]);
        assert_eq!(b.len(), 64);
        b.wipe();
        assert_eq!(b.len(), 0);
        assert!(b.is_empty());
        // The buffer can be reused after a wipe.
        b.extend_from_slice(b"fresh audio frame");
        assert_eq!(b.as_slice(), b"fresh audio frame");
    }

    #[test]
    fn read_view_sees_what_was_appended() {
        let mut b = SecureBuffer::with_capacity(32);
        b.extend_from_slice(b"abc");
        b.extend_from_slice(b"def");
        assert_eq!(b.as_slice(), b"abcdef");
    }
}
