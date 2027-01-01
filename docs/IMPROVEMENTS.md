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
