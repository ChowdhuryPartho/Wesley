# Wesley engineering journal

One entry per day: what was researched, shipped, measured, and what is
next. Written from the work, never aspirational.

## Sat Jan 2, 2027 — session 1 (morning)

**Mandate change.** Master engineering directive received: Wesley
becomes a model-agnostic mobile computer-use system (FlashCUA-inspired,
mobile-first, safety > accuracy > reliability > efficiency > speed >
model independence). Continuous daily research cycle added.

**Research (FlashCUA, source studied in a fresh clone):** its speed is
GPU-bound by design (NVFP4, megakernels, MTP drafting on B300-class
hardware; ril/ is CUDA research scripts). Transferable principles, not
code: grammar-constrained one-event answers (their model *cannot* emit
an invalid action), settle_ms = 40 ms post-action screenshot to stop
repeat-click loops, frame deltas (0.49–1.83% pixels changed), idle
reads capped at 2/s, persistent QUIC. Their own security posture is
research-grade (unencrypted relay, unauthenticated QUIC, screenshots
saved by default) — that is our clearest differentiation.

**Audited the whole repo:** docs/AUDIT-2027-01-02.md (commit 7986219).
Key findings: the Kotlin/Rust seam is right and the execution half of
the action lifecycle exists; the model boundary does not exist yet,
CoreBridge is a stub with hand-mirrored privacy rules, and
ScreenCaptureManager's call into the Rust gate is commented out.

**Shipped:** new `wesley-provider` crate — the model-agnostic seam:
`ModelProvider` trait, capability registry, and the Wesley Action
Protocol v1 (RIL-inspired compact wire form parsed through a strict
grammar: typed, viewport-bounds-checked, sanitized, risk-classified;
meta events are session signals; no verb exists that can express a
payment or deletion, so a model cannot propose one in any encoding;
streaming parser emits validated events on close and fails loudly on
prose or broken events). 14 protocol tests + registry tests; full
workspace 67 tests green, fmt + clippy `-D warnings` clean.

**Next:** wire ScreenCaptureManager to the real Rust gate (kills the
commented-out gate call), risk-level authorization on the queue, map
WAP events onto the queue in SessionController.
