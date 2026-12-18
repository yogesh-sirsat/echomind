# Rust Migration Checkpoint Log

This file is the handoff log for future contributors and AI sessions. Update it at every meaningful checkpoint with what changed, decisions made, verification performed, current limitations, and the next concrete step. The detailed scope and parity gates live in [RUST_MIGRATION_PLAN.md](RUST_MIGRATION_PLAN.md).

## Checkpoint 0 — Migration branch and Rust scaffold

**Date:** 2026-12-18  
**Branch:** `rust-rewrite`  
**Go reference:** `4eb5fdbc5c63aab32cda1b5bf3c64cd9e723ec0b` (`main` at branch creation).

### Changes

- Created `rust/` as an isolated Rust package. Go sources and GoReleaser configuration remain in their existing locations.
- Added a binary target named `echomind`, a library crate for testable modules, a lockfile, and a minimal executable that identifies itself as a migration scaffold.
- Selected Rust 2024 edition with a minimum compiler version of 1.85. The repository toolchain file currently pins 1.94.1, which was installed in the development environment, so local `cargo` commands are repeatable.
- No third-party crates have been added yet. This keeps the first checkpoint independent of registry access and avoids locking in audio/TUI/HTTP dependencies before platform support and licensing are reviewed.

### Verification

- Confirmed `rustc 1.94.1` and `cargo 1.94.1` are available.
- `cargo check --locked --offline` passed.
- `cargo test --locked --offline` passed (there are no Rust tests yet; this confirms both targets and doctests compile).
- Added `rust/target/` to `.gitignore` so local build artifacts are not committed.
- No Go files, GoReleaser files, release workflows, config files, or history files were changed in this checkpoint.

### Current limitations

- The Rust executable is only a scaffold and does not implement any EchoMind behavior yet.
- Phase 0's final release baseline (Go tests/build, tagged Go release assets and checksums) has not been recorded here. Do not cut over or alter release triggers until it is documented.
- Dependency choices for CLI parsing, TUI, audio, HTTP, serialization, clipboard and platform integration are still open and must be checked for maintenance, licenses, and Windows/Linux/macOS support before adoption.

### Next checkpoint

Complete the Go baseline inventory and capture executable help/version and supported release assets. Then continue with config/history compatibility before beginning audio capture. Keep `.goreleaser.yaml` and `.github/workflows/release.yml` unchanged.

## Checkpoint 1 — CLI contract scaffold

**Date:** 2026-12-18  
**Branch:** `rust-rewrite`

### Changes

- Added Clap as the CLI parser and locked all resolved dependencies in `rust/Cargo.lock`.
- Declared the existing top-level commands and the transcript command's positional file and current Go flags. Batch length is validated as 1–15 minutes at argument parsing, matching the Go implementation's supported limit.
- Added tests for file/provider/timestamp/batch argument parsing and invalid batch lengths.
- Unimplemented commands return an explicit migration-scaffold message and exit code 2 instead of pretending to perform the requested action.
- Boxed the transcript argument struct in the command enum to avoid a large enum variant and satisfy Clippy without suppressing the lint.

### Verification

- `cargo fmt --check` passed.
- `cargo test --locked --offline` passed (2 CLI parser tests).
- `cargo clippy --locked --offline --all-targets -- -D warnings` passed.

### Current limitations

- The command surface is declared but command behaviors are not ported. Only argument parsing and help/version are functional.
- Clap and its locked dependency graph require crates.io access on a clean machine. CI must use the lockfile and may cache Cargo downloads; offline builds only work after dependencies are cached.
- Go baseline release assets/help output are not yet archived in this log. Release workflow remains unchanged.

### Next checkpoint

Capture the Go CLI/release baseline, then implement configuration/history data models with fixture tests that load existing Go JSON. Preserve `~/.echomind` paths and JSON field names before adding UI or audio dependencies.
