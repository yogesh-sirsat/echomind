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

Evaluate and document audio/TUI crate choices across all target platforms, then prototype terminal rendering and audio capture behind small interfaces before committing to a full UI/audio dependency set.

## Checkpoint 3 — Config/history persistence and read-only commands

**Date:** 2026-12-18  
**Branch:** `rust-rewrite`

### Changes

- Added standard config/history file path helpers under `~/.echomind`, with Windows home lookup preferring `USERPROFILE` and Unix lookup using `HOME`.
- Added atomic JSON persistence helpers, config save/load, and history insertion. History entries are prepended and entries without a type default to `audio`, matching Go behavior.
- Corrected batch default handling: zero/missing means 10 minutes; values above 15 are capped at 15, matching Go's config normalization.
- Wired `echomind config` as an initial read-only settings report and `echomind history` as a plain-text history listing. The API key is never printed; only whether one is configured is shown. These are intentionally useful first steps, not claims of parity with the Go interactive screens.
- Added round-trip persistence tests and a beginner-oriented `rust/README.md` with toolchain, build, test, and current functionality instructions.
- No Go source, GoReleaser configuration, or GitHub release workflow was changed.

### Verification

- `cargo fmt --check` passed.
- `cargo test --locked --offline` passed (8 tests, including Go JSON fixtures, round-trip persistence, history prepend/default type, and CLI parsing).
- `cargo clippy --locked --offline --all-targets -- -D warnings` passed.

### Current limitations

- `config` prints settings but does not yet provide the Go interactive editor or write user config from the command.
- `history` is a text listing, not the interactive browser; `install`, `record`, and `transcript` remain scaffolds.
- Atomic replacement behavior still needs testing on Windows with an existing destination file before relying on config writes in production.
- Audio and TUI crate choices have not been finalized. Check support, native requirements, licenses, and cross-target build implications before starting those features.

### Next checkpoint

Build the first usable recording flow by connecting a Ratatui event loop to CPAL capture, then stop/pause/cancel and save raw capture as WAV. Keep MP3/FLAC encoding behind a separate format layer until its cross-platform requirements are verified.

## Checkpoint 4 — Audio/TUI dependency evaluation and prototypes

**Date:** 2026-12-18  
**Branch:** `rust-rewrite`

### Changes

- Evaluated Ratatui, Crossterm and CPAL against the existing Rust 1.85 minimum and Windows/Linux/macOS support goals. Choices and caveats are in `rust/DEPENDENCY_DECISIONS.md` with upstream references.
- Selected Ratatui 0.29.0 because 0.30 requires Rust 1.88; paired it with Crossterm 0.28.1 to align with Ratatui's backend dependency.
- Added a Ratatui recording-screen renderer and an in-memory `TestBackend` test. This validates rendering without requiring a physical terminal.
- Added a CPAL default-input capture adapter. It supports F32/I16/U16 inputs, pause/resume, a nonblocking sample receiver, and a bounded queue so the audio callback does not wait on UI work. Dropped callback blocks are counted.
- Added these dependencies to `Cargo.toml` and locked resolved versions.
- Updated `rust/README.md` to label audio/TUI code as prototypes and link to the dependency decision record.
- Go sources and GoReleaser files remain unchanged.

### Verification

- Windows host target `x86_64-pc-windows-msvc` compiled the CPAL, Crossterm and Ratatui dependency graph and the application.
- `cargo fmt --check` passed.
- `cargo test --locked --offline` passed (9 tests, including Ratatui rendering and existing compatibility tests).
- `cargo clippy --locked --offline --all-targets -- -D warnings` passed.

### Current limitations and risks

- Only the Windows MSVC target is installed here. Linux and macOS builds have not been verified; CPAL requires ALSA development files on Linux, and current CPAL CoreAudio documentation lists macOS 14.2 as the minimum.
- Microphone capture has not been exercised against a real device. Queue drops, device selection/loss, and sample conversion need runtime validation.
- The UI renderer and CPAL adapter are not connected to `record`. No audio is saved yet.
- CPAL rejects formats other than F32/I16/U16. MP3/FLAC encoding and existing audio-file decoding are not implemented.
- Do not claim the Go release matrix is supported based only on this Windows-host compile.

### Next checkpoint

Verify the recording flow on real microphone hardware and Linux/macOS CI. Then add the Go post-record action menu and config-driven format selection; preserve WAV as the safe baseline while MP3/FLAC support is evaluated.

## Checkpoint 5 — First usable Rust recording flow

**Date:** 2026-12-18  
**Branch:** `rust-rewrite`

### Changes

- Connected the `record` command to CPAL microphone capture and a Ratatui/Crossterm event loop.
- Implemented Enter to stop and save WAV, `p`/Space to pause and resume, and `c`/Escape to cancel without saving.
- Added elapsed-time display excluding paused time, captured-sample count, microphone sample rate/channel display, and dropped callback-block count.
- Implemented 16-bit PCM RIFF/WAV encoding with checked size/rate arithmetic and tests for headers, sample boundaries, and invalid format inputs.
- Recordings save under the configured default directory, including leading `~` expansion, as `recording_<unix-seconds>.wav`.
- Updated `rust/README.md` to reflect the now-connected recording command and clearly list missing post-record menu and MP3/FLAC behavior.

### Verification

- `cargo fmt --check` passed.
- `cargo test --locked --offline` passed (11 tests).
- `cargo clippy --locked --offline --all-targets -- -D warnings` passed.
- CPAL/Ratatui graph compiles for the installed Windows MSVC host target.

### Current limitations and risks

- No real microphone hardware interaction was possible in this automated check. Device capture, pause behavior, callback queue pressure, and saved WAV playback need manual validation.
- Linux and macOS targets are not installed in this environment and remain unverified.
- The callback queue deliberately drops complete chunks when full. UI exposes a count, but the app currently still saves the resulting audio; a later checkpoint should warn or reject recordings with drops.
- The current UI saves immediately on Enter to the configured folder. It does not yet show the Go post-record choice/save dialog or honor configured MP3/FLAC formats.
- Filenames use Unix seconds, so two recordings started in the same second can collide. Add collision-safe naming before treating the recording flow as production-ready.
- Existing `transcript`, `install`, interactive `config`, and interactive `history` behavior is still incomplete.

### Next checkpoint

Manually validate microphone and WAV output on Windows, then run CI builds on Linux/macOS with their native audio prerequisites. Only add MP3/FLAC selection after codec behavior and packaging are verified.

## Checkpoint 6 — Post-record save/discard and safe history writes

**Date:** 2026-12-18  
**Branch:** `rust-rewrite`

### Changes

- Added a post-record menu with only the currently implemented actions: Save WAV and Discard. It supports arrow/j-k navigation, Enter, `s`, and `d`/Escape/`q`.
- Saving now creates files with `create_new` and tries a numeric suffix when the second-based filename already exists. Existing recordings are never overwritten by a name collision.
- Saved WAV recordings are prepended to the existing Go-compatible history JSON as `audio` entries with RFC3339 UTC timestamps. If history persistence fails after the WAV is saved, the UI reports that separately and leaves the audio file intact.
- Added RFC3339 timestamp conversion tests and tests proving filename collision handling preserves both recordings. Added a test that the post-record menu offers no transcription option while transcription is not implemented.
- Updated `rust/README.md` and this checkpoint log.

### Verification

- `cargo fmt --check` passed.
- `cargo test --locked --offline` passed (14 tests).
- `cargo clippy --locked --offline --all-targets -- -D warnings` passed.
- Automated checks use Ratatui's in-memory backend and temporary files; they do not require microphone hardware.

### Current limitations and risks

- Real microphone/WAV playback validation and Linux/macOS target builds are still unavailable in this environment.
- The action menu intentionally has only Save WAV and Discard. It does not claim parity with Go's save/transcribe/save-both choices.
- Output format selection remains WAV-only until MP3/FLAC encode support and packaging are verified.
- Callback block drops are displayed but do not block saving. Future work should decide whether to warn, retry, or reject a lossy capture.
- WAV writes use `sync_all`; failed writes attempt to remove the partial file. Disk-full/error behavior still needs manual validation.

### Next checkpoint

Manually run the Windows microphone checklist and collect a Linux CI result with a native ALSA development environment. Then decide whether to tackle codec support or the headless transcription/provider layer next; avoid claiming the whole platform matrix from cross-checks alone.

## Checkpoint 7 — Partial-capture warning and platform validation prep

**Date:** 2026-12-18  
**Branch:** `rust-rewrite`

### Changes

- The post-record menu now changes its save label to **Save partial WAV** and displays the number of dropped callback blocks when the bounded audio queue overflowed. Save/discard remains an explicit user decision.
- Extracted integer sample conversion helpers, clamped signed 16-bit minimum to the normalized `[-1.0, 1.0]` range, and added boundary tests. This caught and fixed an actual `-1.0000305` conversion result.
- WAV encoding now rejects incomplete channel frames.
- Added `rust/MANUAL_TESTING.md` with Windows, Linux and macOS microphone, pause/resume, save/discard, history, permission, device-loss, and disk-error checks.
- Added a test for the dropped-audio warning.

### Verification

- `cargo fmt --check` passed.
- `cargo test --locked --offline` passed (16 tests).
- `cargo clippy --locked --offline --all-targets -- -D warnings` passed.
- Windows host build/tests pass.
- Cross-target `cargo check --target x86_64-apple-darwin` passed after installing the Rust target. This validates compilation only; it does not test a Mac runtime or microphone.
- Cross-target `cargo check --target x86_64-unknown-linux-gnu` was attempted and stopped in `alsa-sys`: pkg-config is not configured for a Linux sysroot in this Windows environment. The failure is an environment/cross-toolchain limitation; it is not a successful Linux build. Linux should be checked on a native runner with ALSA development files.

### Current limitations and risks

- Real microphone capture and saved WAV playback remain unverified on physical Windows/macOS/Linux devices.
- The macOS check was x86_64 only. ARM64 macOS and real deployment minimum still need verification.
- Linux requires a native CI runner/sysroot and ALSA development files.
- On queue overflow, partial audio can still be saved by explicit choice; the content may have gaps.
- WAV file sync and partial-file cleanup are implemented, but disk-full and permission behavior have not been induced in tests.
- MP3/FLAC, the Go post-record transcribe/save-both options, and the transcript/provider workflow are not implemented.

### Next checkpoint

Complete the manual Windows recording checklist and add a native Linux CI build with ALSA development libraries. Then prioritize codec support or headless transcription based on which feature brings the Rust version closer to the Go parity checklist without expanding the release risk.
