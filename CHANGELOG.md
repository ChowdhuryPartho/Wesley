# Changelog

## Day 1 continuation (2027-01-01, second session)
Security batch, seven more scopes shipped on top of the morning's three.
- Capture rate limiting: at most one frame per app per 250 ms, injectable clock, bounded per-app tracking (privacy crate)
- Frame dedup: identical screens are not re-sent; FNV-1a implemented in-tree to keep the security path dependency-free, flip-flop detection, FNV reference vectors tested
- Bidi hardening: right-to-left and direction control characters are now stripped from app ids and window labels before matching, closing the reorder-spoof route; adversarial suite (hostile ids, label spoofs, mixed scripts, zero-width, homoglyphs, bidi) all covered by tests
- Clipboard class rule: clipboard content can only exist inside a ClipboardEnvelope, which exposes metadata only, cannot be serialized or printed, and zeroes its content on purge and drop
- SecureBuffer: sensitive buffers (audio, transcripts) overwrite with volatile writes on drop and wipe
- Privacy-scrubbed logging: one formatter for all log lines, scrub_text applied to free text, 512-char cap
- Action retry with capped exponential backoff in the agent crate
- 51 tests green, clippy clean, formatted
## v0.1.0 (2027-01-01)
Foundation. First build of the Wesley engine and Android shell.
- wesley-core Rust workspace: session state machine, privacy gate, action queue, UniFFI `SessionController`
- wesley-android Kotlin/Compose shell: main activity, accessibility service (dry-run + protected-app stand-down), screen capture manager, overlay feedback, foreground service
- Generated Kotlin bindings for the core (UniFFI), committed
- CI: Rust tests + Android build
