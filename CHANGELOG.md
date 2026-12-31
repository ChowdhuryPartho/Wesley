# Changelog

## v0.1.0 (2027-01-01)
Foundation. First build of the Wesley engine and Android shell.
- wesley-core Rust workspace: session state machine, privacy gate, action queue, UniFFI `SessionController`
- wesley-android Kotlin/Compose shell: main activity, accessibility service (dry-run + protected-app stand-down), screen capture manager, overlay feedback, foreground service
- Generated Kotlin bindings for the core (UniFFI), committed
- CI: Rust tests + Android build
