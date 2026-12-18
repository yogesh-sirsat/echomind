# EchoMind Rust workspace

This directory contains the Rust rewrite in progress. The Go application at the repository root remains the production version and the behavior reference. The Rust program is not a replacement yet.

## Requirements

- Rust toolchain `1.94.1`, selected by `rust-toolchain.toml`.
- Cargo, installed with Rust.
- Internet access on the first build to download crates; `Cargo.lock` pins the dependency versions.

## Build and check

From this directory, run:

```text
cargo check --locked
cargo test --locked
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
```

`--locked` makes Cargo use the checked-in dependency lockfile instead of silently changing versions.

## Current functionality

- `cargo run -- --help` shows the planned command line interface.
- `cargo run -- config` reads the existing `~/.echomind/config.json` format and prints preferences. It never prints the API key itself.
- `cargo run -- history` reads and displays the existing `~/.echomind/history.json` format.
- Config/history JSON models, defaults and persistence helpers are covered by unit tests.
- The `record` command connects CPAL default-microphone capture to a Ratatui screen.
- `record` now captures from the default microphone, supports pause/resume, cancel, elapsed time, and saves 16-bit PCM WAV to the configured directory. MP3/FLAC selection and the Go post-record menu are still pending.
- Transcription, interactive configuration, history browsing, installation, and release packaging are not implemented yet. Those commands report that they are still migration scaffolds.

Update this status as each migration checkpoint lands. See [`../MIGRATION_LOG.md`](../MIGRATION_LOG.md) for decisions, verification and the next task.
The current dependency rationale and platform caveats are in [`DEPENDENCY_DECISIONS.md`](DEPENDENCY_DECISIONS.md).
