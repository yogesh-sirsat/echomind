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

## Checkpoint 2 — Go baseline inventory and JSON compatibility

**Date:** 2026-12-18  
**Branch:** `rust-rewrite`

### Go baseline captured

- Go root commands: `config`, `history`, `install`, `record`, and `transcript`; Cobra also provides `completion` and `help`. The Rust parser currently declares the five product commands, but has not ported completion generation.
- Go root version format is `echomind version <version> (commit: <commit>, built: <date>)`; the checked-in local executable reports `dev (commit: none, built: unknown)`. Release builds inject those values with GoReleaser linker flags.
- `.github/workflows/release.yml` runs on pushes to `main`, `v*` tags, and manual dispatch. Main/non-tag runs create snapshot builds; tag runs publish a GitHub release. It uses Go 1.24 from `go.mod`, a GoReleaser cross image, and `contents: write`.
- `.goreleaser.yaml` targets Linux, Windows and macOS on amd64/arm64, excluding Windows arm64. Archives include `README.md`; Windows uses ZIP; checksums are named `checksums.txt`; version/commit/date are embedded. The local `dist/` contains a Windows amd64 executable and GoReleaser metadata/config, but no complete multi-platform release/checksum set. A real tagged release still needs to be captured before cutover.
- The Go configuration file is `~/.echomind/config.json`; history is `~/.echomind/history.json`. Config fields/defaults and history record fields are modeled in `rust/src/config.rs`. Timestamp values are retained as RFC3339 strings so existing Go JSON is accepted without adding date-time dependencies at this stage.

### Changes

- Added Serde models for the existing config and history JSON schemas, Go-compatible defaults/provider model defaults, vocabulary parsing, home-path expansion, missing-file behavior, and JSON persistence helpers.
- Added fixture-style tests for Go config JSON with omitted optional fields, Go history JSON with RFC3339 timestamps and absent optional fields, missing history files, provider defaults, and vocabulary parsing.
- Kept the Go release files unchanged.

### Verification

- Go `echomind.exe --help` and `--version` captured successfully.
- `cargo fmt --check` passed.
- `cargo test --locked` passed (6 tests total).
- `cargo clippy --locked --offline --all-targets -- -D warnings` passed.
- Go test suite passed in the preceding checkpoint after resolving the UI switch-case duplicates and path separator test.

### Current limitations

- Config/history functions are not yet wired to the CLI; there is no interactive config or history UI.
- Rust config save is atomic through a temporary file, but replacement behavior on Windows needs explicit verification before the CLI starts writing user config.
- Baseline Go release checksums and tagged release assets are unavailable locally and must be recorded from a successful Go tag/release before production release cutover.
- Go release CI runs snapshot builds on `main`; it remains unchanged during migration.

### Next checkpoint

Add integration tests for config/history persistence and path behavior, then wire the Rust `config` and `history` commands to non-destructive initial behavior. After that, evaluate and document audio/TUI crate choices across all target platforms before implementing capture.
