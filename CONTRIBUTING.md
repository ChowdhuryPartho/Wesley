# Contributing to Wesley

Wesley is a personal AI assistant for Android: Kotlin shell, Rust core,
one generated bridge. Contributions welcome, within the security model.

## Ground rules

1. Read SECURITY.md first. The privacy gate invariants are not
   negotiable: sensitive screens are blocked at capture, never
   captured-then-redacted.
2. Every PR must leave `cargo test --workspace`, `cargo fmt --check`
   and `cargo clippy -- -D warnings` green in wesley-core.
3. Any change to the core's API surface regenerates the Kotlin bindings
   (see README) and commits them with the change.
4. Dry-run stays the default. No feature ships that acts on the device
   without the user's explicit go-ahead.

## Workflow

1. Fork, branch, change.
2. Add tests for behavior changes. The privacy gate especially: if you
   can construct an input that sneaks sensitive content past it, that
   is the most valuable PR in the repo.
3. Keep PRs small and one-purpose.

## Reporting vulnerabilities

Privately, per SECURITY.md. Never in a public issue.
