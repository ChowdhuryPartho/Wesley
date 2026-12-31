# Wesley

An all-in-one personal AI assistant for Android: voice-first, screen-aware,
private by construction. Kotlin shell, Rust core, one generated bridge.

Architecture rule: the Rust core never calls an Android API, and Android
never talks to a model provider directly. Everything crosses `SessionController`.

## Layout

- `wesley-core/` — Rust workspace
  - `crates/session` — session state machine (Idle → Listening → Thinking → Acting, with barge-in)
  - `crates/privacy` — the privacy gate: the single choke point every captured frame passes (protected apps, password fields, OTP screens, local-only mode)
  - `crates/agent` — one typed action vocabulary + cancellable action queue, dry-run aware
  - `crates/core` — `SessionController`, the UniFFI surface
- `wesley-android/` — Kotlin/Compose app
  - accessibility service (reads the tree, taps/scrolls/types, dry-run previews, stands down on protected apps)
  - screen capture manager (MediaProjection, half-res, frames gated before use)
  - overlay controller (the amber action ring), foreground service, Compose home screen
  - `uniffi/wesley_core` — generated Kotlin bindings (committed)

## Build

Rust (host):
```
cd wesley-core && cargo test
```

Generate Kotlin bindings after any change to the core's API surface:
```
cd wesley-core
cargo build -p wesley-core
cargo run --bin uniffi-bindgen -- generate \
  --library target/debug/libwesley_core.so \
  --language kotlin \
  --out-dir ../wesley-android/app/src/main/kotlin
```

Android: open `wesley-android/` in Android Studio (it provisions Gradle), or run
`gradle assembleDebug` with the Android SDK installed. The Rust core must also be
built for Android targets (`cargo ndk -t arm64-v8a build -p wesley-core --release`)
and the `.so` placed in `app/src/main/jniLibs/arm64-v8a/`.

## Privacy rules

- Protected apps (bKash, Nagad, Rocket, Upay, CellFin, Astha, Citytouch, password
  fields, OTP screens) are blocked at capture: no frame is taken, not taken and
  redacted.
- Dry-run is the default: actions appear as an on-screen amber ring until the
  user turns them live.
- Local-only mode keeps everything on the device.

## Origin and credits

Wesley is a clean-room project. Behaviors worth carrying over were specified from
the DeepX Jarvis BD edition (credit to Dipesh Yadav for the original DeepX Jarvis);
no code from it is used, and its repo publishes no license.

## Roadmap

Voice loop (mic → VAD → cloud STT → model → streaming TTS, with barge-in),
realtime provider integration behind an abstraction, capability/studio module
system, Bangla voice tuning, closed beta.

License: MIT.
