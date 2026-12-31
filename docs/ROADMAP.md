# Wesley build sprint: 30 workplans, 7 days

The sprint runs for seven days, one focused block of work per day. Each
workplan below is a concrete, verifiable unit: it ships code, tests, or a
build, never just notes. As a workplan completes, its box is checked in
the repo itself, so the repo is always the source of truth for what is
done. Standard of proof for every item: compiles, tests pass, CI green.

## Day 1 (Fri Jan 1): engine hardening
1. [x] Layered privacy policy: hard signals, always-block, default tokens, always-allow, mode order
2. [x] `scrub_text` defense in depth: digit runs masked before anything leaves the device
3. [x] Latency guard test on the privacy gate (regression budget)
4. [x] Priority lanes in the action queue (Now / Normal / Later)
5. [x] Bounded queue with `push_checked` so a runaway model loop cannot flood the device
6. [x] Per-action timeout default, session history cap, `in_flight` state query
7. [x] Clean lint floor: `cargo fmt` + `cargo clippy` with zero warnings, gate in CI
8. [x] Generated Kotlin bindings refreshed and committed after the API grew

## Day 2 (Sat Jan 2): voice pipeline
9. [ ] Rust audio ring buffer crate (`wesley-audio`): lock-free capture/consume, drop policy
10. [ ] Voice activity detection (energy + zero-crossing, device-viable, no model)
11. [ ] Streaming STT provider trait with partial results and cancellation
12. [ ] Streaming TTS provider trait with chunked output and instant stop
13. [ ] Barge-in wiring: mic activity interrupts TTS + cancels queue, end to end on the bench

## Day 3 (Sun Jan 3): model layer
14. [ ] Provider-agnostic model client trait; concrete adapter kept out of the core
15. [ ] Streaming response client: backoff, jitter, hard cancellation deadline
16. [ ] Context manager: rolling window, summarization hook, token budget
17. [ ] Tool/action schema registry: the model may only emit the typed action vocabulary
18. [ ] Latency instrumentation: per-stage timings exposed over the bridge

## Day 4 (Mon Jan 4): Android integration
19. [ ] `cargo ndk` release build of the core into `jniLibs`, wired into Gradle
20. [ ] Foreground service + notification UX polish (persistent status, privacy state shown)
21. [ ] Overlay action ring interactions (approve/deny per action, not just visibility)
22. [ ] Accessibility service hardening: retry, stale-tree handling, protected-app stand-down audit
23. [ ] Onboarding flow: permissions explained in plain Bangla/English, dry-run default on

## Day 5 (Tue Jan 5): security hardening
24. [ ] Threat model document: assets, adversaries, data flows, trust boundaries
25. [ ] Encrypted local store for anything persisted (session data, settings, voiceprints)
26. [ ] Keystore-backed token storage; no provider token ever hits disk in plaintext
27. [ ] Privacy gate adversarial test suite: hostile app ids, label spoofs, unicode confusables
28. [ ] Crash/telemetry scrubber: a report must be provably free of screen content

## Day 6 (Wed Jan 6): performance
29. [ ] Criterion benchmarks: privacy gate, queue drain, scrub_text; budgets in CI
30. [ ] Release profile tuning (LTO, codegen units) and size budget for the .so

## Day 7 (Thu Jan 7): release
31. [ ] Signed debug-capable build pipeline + release checklist doc
32. [ ] v0.2.0 tag, CHANGELOG, README overhaul with architecture diagram

(Items 1-8 shipped Day 1; numbering runs past 30 so the sprint never
runs out of pre-planned work. Every session records what it completed by
checking boxes here and pushing.)
