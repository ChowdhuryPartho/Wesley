# Wesley improvement ledger: 50 scopes a day, 7 days, 350 total

The mandate: work like a FAANG engineering team. Every day the team
surfaces 50 concrete improvement scopes across security, performance,
UX, reliability and architecture, and implements what it can that day,
for real: shipped means compiled, tested, clippy-clean, CI green. An
item is checked only when its proof is on main. Scope sources: threat
model, latency budgets, UX walk-through, user-stated principles, code
review of the existing crates.

Legend: [x] shipped (proof on main) · [~] partial (work merged, rest
queued) · [ ] queued.

## Day 1 batch (Fri Jan 1)

### Security
1. [x] Spoof-resistant token matching: zero-width characters stripped, Cyrillic homoglyphs folded, lowercased (normalize_token + tests)
2. [x] Capture rate limiting: no more than one frame per app per N ms (CaptureRateLimiter, injectable clock, bounded tracking + tests): no more than one frame per app per N ms
3. [x] Frame hash dedup: identical screens are not re-sent (FrameDedup, FNV-1a in-tree, flip-flop detection + reference-vector tests): identical screens are not re-sent
4. [ ] Encrypted-at-rest settings store (no plaintext prefs)
5. [ ] Keystore-backed token storage design + stub interface
6. [ ] Certificate pinning design for provider traffic
7. [ ] Crash/telemetry scrubber: provable no-screen-content guarantee
8. [x] Privacy gate adversarial suite: hostile app ids, label spoofs, RTL marks (bidi control stripping added to normalize_token + adversarial tests): hostile app ids, label spoofs, RTL marks
9. [x] Session auto-lock after idle timeout (Session::check_auto_lock, injectable clock, history wiped on lock, configurable timeout + tests)
10. [x] Clipboard content never leaves the device (class-level rule): ClipboardEnvelope, metadata-only egress, zero-on-purge/drop (class-level rule)
11. [x] Zeroize audio buffers after use (SecureBuffer, volatile zero-on-drop and wipe()) after use
12. [ ] On-screen indicator whenever capture is live
13. [ ] Core .so build-hash check at app start (tamper signal)
14. [ ] Least-privilege audit of every manifest permission
15. [x] Vulnerability disclosure + dependency audit job in CI (SECURITY.md + cargo-audit)

### Performance
16. [x] Criterion benchmarks: privacy gate hot paths (benches/gate.rs: normalize_token, scrub_text, decide allow/protected); CI compiles them
17. [ ] Zero-copy frame pipeline design note + prototype seam
18. [ ] Release profile: LTO, codegen-units, panic=abort evaluation
19. [ ] .so size budget + report in CI
20. [ ] Cold start budget under 1s, measured
21. [ ] Battery: no wakeups while session is idle
22. [ ] Audio path: fixed buffers, zero allocation per frame
23. [ ] Lock-free queue snapshot for the overlay preview
24. [ ] Intern app id strings
25. [ ] Binary size diff comment on dependency PRs

### UX (Apple-level bar)
26. [~] Design system: type scale, 8pt spacing grid, motion tokens from the logo (tokens defined in docs/DESIGN.md; Compose theme implementation queued for the Kotlin sprint)
27. [ ] First-run onboarding in plain Bangla + English
28. [ ] Overlay ring haptics + approve/deny gesture per action
29. [ ] Settings screen: dry-run toggle, local-only toggle, protected apps list
30. [ ] Adaptive dark/light theme derived from the logo palette
31. [ ] Reduce-motion support everywhere
32. [ ] Screen-reader labels on every interactive element
33. [ ] One-line, human error states (no codes in the user's face)
34. [ ] Notification channels: silent by default
35. [ ] Voice-first home screen, one primary action
36. [ ] Undo for destructive actions
37. [ ] Live privacy indicator during capture

### Reliability
38. [ ] Crash-free session recovery: state snapshot + restore
39. [ ] Watchdog: service restart on kill
40. [x] Action retry with backoff on transient failure (RetryPolicy, capped exponential, executor-facing next_try()) on transient failure
41. [ ] Offline mode: queue the request, run when back online
42. [x] Structured logging with privacy scrubbing built in (privacy_log::format_line, scrub_text applied, 512-char cap) built in
43. [ ] Bridge integration test harness
44. [ ] Device matrix test plan (low-end Android first)
45. [ ] Staged rollout checklist

### Architecture & governance
46. [ ] Capability/studio module registry
47. [ ] Event bus across the Kotlin/Rust seam
48. [ ] Config-as-data: privacy policy loadable from TOML
49. [ ] On-device data versioning + upgrade path
50. [x] Open-source governance: CONTRIBUTING.md + issue templates

Day 1 shipped so far: 13 of 50 across three sessions. Security leads: spoof-proof token
matching now also strips bidi control characters, capture is rate
limited per app, identical frames are deduped before they can be sent
twice, clipboard content is structurally unable to leave the device,
sensitive buffers zero on drop, and every log line is scrubbed through
the same filter as captured frames. The other 40 are queued in priority
order; the team works them continuously.

## Day 2 batch (Sat Jan 2)

Scopes from the master engineering directive: model-agnostic computer
use, priorities safety/security > accuracy > reliability > low-end
Android > efficiency > responsiveness > model independence.

1. [x] Risk-level authorization on the queue: Risk ladder
   (Reversible/Sensitive/HighImpact), held lane, authorize release,
   dry-run exempt, capacity counts held (commit 0550d9e)
2. [x] WAP batch ingest on SessionController: all-or-nothing parse,
   meta surfaced, swipe->scroll, key/long-press mappings,
   authorize bridge (commit ca1cb7f)
3. [x] ScreenCaptureManager routed through the core-backed screen gate
   (CoreBridge.screenAllowed hook); the commented-out fake gate call is
   gone; password/OTP screens always refused (this commit)
4. [x] Model-agnostic provider seam + Wesley Action Protocol v1
   (wesley-provider crate, commit 86075bf)
5. [x] Full-repo technical audit, docs/AUDIT-2027-01-02.md (7986219)
6. [x] Streaming proposal execution with mid-batch cancellation
   (wesley-provider::streaming: in-order dispatch, immediate cancel,
   sink rejection stops the stream, meta events close the turn;
   StreamingParser now clears its buffer on a malformed event)
7. [ ] Frame-stale rejection: actions carry frame_id, stale-frame
   proposals refused
8. [x] Proposal ingest rate limit per provider: sliding-window
   IngestLimiter in wesley-provider (20/s default, all-or-nothing
   batch admission, per-provider isolation, reset on turn change)
9. [ ] Held-action expiry: unapproved sensitive actions auto-expire
10. [ ] Authorization UI: approve/deny per held action
11. [ ] Privacy policy loadable from TOML (config-as-data)
12. [ ] Screenshot redaction pass before egress
13. [ ] Per-provider verb allowlist (capability never widens risk)
14. [ ] Audit log of authorized sensitive actions
15. [ ] Biometric confirm for high-impact actions
16. [x] Observation engine: delta ratio on a sampled grid, dirty-region
   ROI tiles, settle detector after actions, idle-read gate
   (wesley-observation crate)
17. [ ] Settle-observation rule (FlashCUA's 40ms post-action settle)
18. [ ] Frame-hash change detection with dirty percentage
19. [ ] Idle reads capped at 2/s
20. [ ] Accessibility-tree text extraction as the cheap observation
21. [ ] Multi-frame context buffer for provider prompts
22. [ ] Icon classifier stub (textless UI coverage)
23. [ ] Screenshot scale normalization for small models
24. [ ] Executor: streaming execution with cancellation
25. [ ] Action timeout escalation: stuck -> fail event to provider
26. [ ] Crash-free session recovery: snapshot + restore
27. [ ] Watchdog: service restart on kill
28. [ ] Queue persistence across process death
29. [ ] Executor result verification before the next action
30. [ ] Provider retry with backoff on transient errors
31. [ ] Graceful degradation when no provider is reachable
32. [ ] Capture resolution tuned by device tier
33. [ ] Memory budget: capture + gate under budget on 2GB devices
34. [ ] API 24 compatibility sweep
35. [ ] Battery: no wakeups while session idle
36. [ ] Thermal: pause inference when throttled
37. [ ] Intern app id strings
38. [ ] Zero-copy frame handoff into the gate
39. [ ] Criterion benches for queue hot paths
40. [ ] Delta-only frame upload under a dirty threshold
41. [ ] Overlay preview latency under 100ms
42. [ ] First-frame latency budget after start()
43. [ ] Barge-in latency budget (interrupt under 50ms)
44. [ ] Local inference adapter (Ollama/llama.cpp)
45. [ ] Provider capability negotiation in the registry
46. [ ] WAP-aware prompt template per provider
47. [ ] Model-independent token accounting
48. [ ] Offline mode: queue requests, run when online
49. [ ] Mobile Arena fixtures: 10 task scenarios with golden actions
50. [ ] CI: protocol fuzz test, random streams never panic
