<p align="center">
  <img src="assets/wesley-logo.png" width="140" alt="Wesley logo"/>
</p>

<h1 align="center">Wesley</h1>

<p align="center">
  An all-in-one personal AI assistant for Android: voice-first, screen-aware,<br/>
  and private by construction. Kotlin shell, Rust core, one generated bridge.
</p>

<p align="center">
  <a href="https://github.com/ChowdhuryPartho/Wesley/actions/workflows/ci.yml"><img src="https://github.com/ChowdhuryPartho/Wesley/actions/workflows/ci.yml/badge.svg" alt="CI"/></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-blue.svg" alt="MIT license"/></a>
</p>

## What is Wesley?

A serious long-term Android platform: an assistant that hears you, sees the
screen when you allow it, and acts on your device — with the strongest
privacy model of any assistant in its class.

## Why it's different: privacy at the capture source

Most assistants capture everything first and redact later. Wesley is the
opposite. The privacy gate is the single choke point every captured frame
passes through, and sensitive screens (banking, payments, password fields,
OTP screens) are blocked **before** anything is captured. If it cannot be
captured safely, it is not captured. Dry-run is the default: nothing acts
on your device without an explicit go-ahead.

The engine is Rust, so sessions, privacy decisions and the action queue
run in a compiled core with no garbage-collection pauses on the hot path.

## Architecture

```mermaid
flowchart LR
    A[Voice / Screen / App events] --> B[Kotlin shell: accessibility, capture, overlay]
    B -- every frame --> C[Privacy gate: Rust]
    C -- allowed only --> D[Session + Agent: Rust]
    D <--> E[Model provider]
    D --> F[Action queue: dry-run first]
    F --> B
```

Architecture rule: the Rust core never calls an Android API, and Android
never talks to a model provider directly. Everything crosses `SessionController`.

## Status

Under heavy, active development. The Rust core (session state machine,
privacy gate, typed action queue) is built and tested; the Kotlin shell
and generated bridge are scaffolded. Not yet released as an APK — watch
the [Releases](https://github.com/ChowdhuryPartho/Wesley/releases) page
for the first installable build.

A public sprint is running: 50 concrete improvement scopes a day across
security, performance, UX and reliability. The day-by-day ledger is in
[docs/IMPROVEMENTS.md](docs/IMPROVEMENTS.md).

## Layout

- `wesley-core/` — Rust workspace
  - `crates/session` — session state machine (Idle → Listening → Thinking → Acting, with barge-in and auto-lock)
  - `crates/privacy` — the privacy gate: capture rate limiting, frame dedup, spoof-resistant app-id matching, clipboard egress rules, scrubbed logging
  - `crates/agent` — one typed action vocabulary + cancellable action queue, dry-run aware, retry with backoff
  - `crates/core` — `SessionController`, the UniFFI surface
- `wesley-android/` — Kotlin/Compose app
  - accessibility service (reads the tree, taps/scrolls/types, dry-run previews, stands down on protected apps)
  - screen capture manager (MediaProjection, half-res, frames gated before use)
  - overlay controller (the action ring), foreground service, Compose home screen
  - `uniffi/wesley_core` — generated Kotlin bindings (committed)

## Roadmap

- [docs/ROADMAP.md](docs/ROADMAP.md) — the sprint plan
- [docs/IMPROVEMENTS.md](docs/IMPROVEMENTS.md) — the improvement ledger, shipped vs queued
- [docs/DESIGN.md](docs/DESIGN.md) — the design system: type scale, spacing, motion

## Contributing and security

PRs welcome — see [CONTRIBUTING.md](CONTRIBUTING.md). Security issues:
[SECURITY.md](SECURITY.md), privately, never in a public issue.

## License

MIT
