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

## Sat Jan 2, 2027 — session 2

**Research.** FlashCUA head unchanged since the morning clone
(ab2b1b1). A scan of the wider mobile-agent field this week found
OpenPhoneUse (MIT, model-agnostic Android phone agent, Dec 27) and
agent-vscreen (Dec 28: a background virtual display any agent can
operate while the user keeps their phone; README notes the Skydive
protocol was learned from open clients). Honest finding: no FlashCUA
movement; the field is crowding. agent-vscreen's background-display
angle is the one to keep watching — Wesley currently operates the
foreground screen, and a second display is the obvious next
observation surface. Nothing adapted into code this session; the
safety queue took priority.

**Shipped (three isolated commits):**
- `0550d9e` — risk-level authorization on the action queue: a Risk
  ladder (Reversible/Sensitive/HighImpact). Sensitive and high-impact
  actions are held in a held lane, never drained by take_next, until
  authorize() releases them into the back of their priority lane.
  Dry-run is exempt (a preview cannot touch the device); capacity
  counts held actions; cancel and cancel_all cover them. 8 tests.
- `ca1cb7f` — the model boundary meets the queue:
  SessionController.queue_from_protocol ingests WAP batches through
  the streaming parser, all-or-nothing (one bad event refuses the
  whole batch, nothing lands), meta events (done/ask/fail) surface to
  the caller instead of the queue, swipe maps to a vertical scroll,
  key and long-press now queue natively; authorize_action,
  held_action_ids and held_action_summaries cross the UniFFI bridge.
  6 tests. The agent queue gained LongPress and Key actions.
- This commit — the audit's gap 3 closed: ScreenCaptureManager now
  asks CoreBridge.screenAllowed, which routes through the real Rust
  privacy gate once a SessionController is wired behind the bridge,
  and falls back to the Kotlin mirror until then; password fields and
  OTP screens are always refused. The commented-out fake gate call is
  gone.

**Tests:** 81 green across the workspace (agent 19, core 6, privacy
34, session 14, provider 8), fmt + clippy -D warnings clean.

**Next:** observation engine (dirty regions, settle screenshot), then
streaming execution with cancellation, then Arena fixtures.

**Session 3 (afternoon).** Shipped the observation engine
(wesley-observation crate): sampled-grid delta ratio, dirty-region ROI
tiles, a settle detector for post-action stillness (FlashCUA's ~40 ms
settle idea, re-derived), and an idle-read gate capping reads on a
still screen. 11 crate tests; workspace 92 tests green, fmt + clippy
clean. Next: streaming proposal execution with mid-batch cancellation
(ledger 6), frame-stale rejection (7).

**Session 4 (evening, 5:30pm).** Streaming proposal execution with
mid-batch cancellation (wesley-provider::streaming): validated events
dispatch in order as they complete on the wire, cancel() drops the
partial event and blocks everything after it, a sink rejection halts
dispatch in order, and done/ask/fail close the turn so trailing model
prose is a protocol violation. Also fixed StreamingParser to clear its
buffer on a malformed event (recovery after an error now works; it
previously leaked the broken event back into the next feed). 8
executor tests; workspace green, clippy clean.

**Session 4, continued.** Per-provider proposal ingest rate limit
(wesley-provider::rate_limit): sliding window, 20 proposals/s default,
all-or-nothing batch admission (admit_batch/record_batch), per-provider
isolation, reset on turn change. 5 limiter tests; provider crate at 27
tests, workspace green, clippy clean. Found and fixed an off-by-one in
the window boundary while testing: admissions left the window one tick
late, briefly allowing an extra burst.
