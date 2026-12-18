# Rust Migration Checkpoint Log\n\nThis file is the handoff log for future contributors and AI sessions. Update it at every meaningful checkpoint with what changed, decisions made, verification performed, current limitations, and the next concrete step. The detailed scope and parity gates live in [RUST_MIGRATION_PLAN.md](RUST_MIGRATION_PLAN.md).\n\n## Checkpoint 0 — Migration branch and Rust scaffold\n\n**Date:** 2026-12-18  \n**Branch:** `rust-rewrite`  \n**Go reference:** `4eb5fdbc5c63aab32cda1b5bf3c64cd9e723ec0b` (`main` at branch creation).\n\n### Changes\n\n- Created `rust/` as an isolated Rust package. Go sources and GoReleaser configuration remain in their existing locations.\n- Added a binary target named `echomind`, a library crate for testable modules, a lockfile, and a minimal executable that identifies itself as a migration scaffold.\n- Selected Rust 2024 edition with a minimum compiler version of 1.85. The repository toolchain file currently pins 1.94.1, which was installed in the development environment, so local `cargo` commands are repeatable.\n- No third-party crates have been added yet. This keeps the first checkpoint independent of registry access and avoids locking in audio/TUI/HTTP dependencies before platform support and licensing are reviewed.\n\n### Verification\n\n- Confirmed `rustc 1.94.1` and `cargo 1.94.1` are available.\n- `cargo check --locked --offline` passed.\n- `cargo test --locked --offline` passed (there are no Rust tests yet; this confirms both targets and doctests compile).\n- Added `rust/target/` to `.gitignore` so local build artifacts are not committed.\n- No Go files, GoReleaser files, release workflows, config files, or history files were changed in this checkpoint.\n\n### Current limitations\n\n- The Rust executable is only a scaffold and does not implement any EchoMind behavior yet.\n- Phase 0's final release baseline (Go tests/build, tagged Go release assets and checksums) has not been recorded here. Do not cut over or alter release triggers until it is documented.\n- Dependency choices for CLI parsing, TUI, audio, HTTP, serialization, clipboard and platform integration are still open and must be checked for maintenance, licenses, and Windows/Linux/macOS support before adoption.\n\n### Next checkpoint\n\nComplete the Go baseline inventory and capture executable help/version and supported release assets. Then continue with config/history compatibility before beginning audio capture. Keep `.goreleaser.yaml` and `.github/workflows/release.yml` unchanged.\n\n## Checkpoint 1 — CLI contract scaffold\n\n**Date:** 2026-12-18\n**Branch:** `rust-rewrite`\n\n### Changes\n\n- Added Clap as the CLI parser and locked all resolved dependencies in `rust/Cargo.lock`.\n- Declared the existing top-level commands and the transcript command's positional file and current Go flags. Batch length is validated as 1–15 minutes at argument parsing, matching the Go implementation's supported limit.\n- Added tests for file/provider/timestamp/batch argument parsing and invalid batch lengths.\n- Unimplemented commands return an explicit migration-scaffold message and exit code 2 instead of pretending to perform the requested action.\n- Boxed the transcript argument struct in the command enum to avoid a large enum variant and satisfy Clippy without suppressing the lint.\n\n### Verification\n\n- `cargo fmt --check` passed.\n- `cargo test --locked --offline` passed (2 CLI parser tests).\n- `cargo clippy --locked --offline --all-targets -- -D warnings` passed.\n\n### Current limitations\n\n- The command surface is declared but command behaviors are not ported. Only argument parsing and help/version are functional.\n- Clap and its locked dependency graph require crates.io access on a clean machine. CI must use the lockfile and may cache Cargo downloads; offline builds only work after dependencies are cached.\n- Go baseline release assets/help output are not yet archived in this log. Release workflow remains unchanged.\n\n### Next checkpoint\n\nCapture the Go CLI/release baseline, then implement configuration/history data models with fixture tests that load existing Go JSON. Preserve `~/.echomind` paths and JSON field names before adding UI or audio dependencies.\n\n## Checkpoint 2 — Go baseline inventory and JSON compatibility\n\n**Date:** 2026-12-18  \n**Branch:** `rust-rewrite`\n\n### Go baseline captured\n\n- Go root commands: `config`, `history`, `install`, `record`, and `transcript`; Cobra also provides `completion` and `help`. The Rust parser currently declares the five product commands, but has not ported completion generation.\n- Go root version format is `echomind version <version> (commit: <commit>, built: <date>)`; the checked-in local executable reports `dev (commit: none, built: unknown)`. Release builds inject those values with GoReleaser linker flags.\n- `.github/workflows/release.yml` runs on pushes to `main`, `v*` tags, and manual dispatch. Main/non-tag runs create snapshot builds; tag runs publish a GitHub release. It uses Go 1.24 from `go.mod`, a GoReleaser cross image, and `contents: write`.\n- `.goreleaser.yaml` targets Linux, Windows and macOS on amd64/arm64, excluding Windows arm64. Archives include `README.md`; Windows uses ZIP; checksums are named `checksums.txt`; version/commit/date are embedded. The local `dist/` contains a Windows amd64 executable and GoReleaser metadata/config, but no complete multi-platform release/checksum set. A real tagged release still needs to be captured before cutover.\n- The Go configuration file is `~/.echomind/config.json`; history is `~/.echomind/history.json`. Config fields/defaults and history record fields are modeled in `rust/src/config.rs`. Timestamp values are retained as RFC3339 strings so existing Go JSON is accepted without adding date-time dependencies at this stage.\n\n### Changes\n\n- Added Serde models for the existing config and history JSON schemas, Go-compatible defaults/provider model defaults, vocabulary parsing, home-path expansion, missing-file behavior, and JSON persistence helpers.\n- Added fixture-style tests for Go config JSON with omitted optional fields, Go history JSON with RFC3339 timestamps and absent optional fields, missing history files, provider defaults, and vocabulary parsing.\n- Kept the Go release files unchanged.\n\n### Verification\n\n- Go `echomind.exe --help` and `--version` captured successfully.\n- `cargo fmt --check` passed.\n- `cargo test --locked` passed (6 tests total).\n- `cargo clippy --locked --offline --all-targets -- -D warnings` passed.\n- Go test suite passed in the preceding checkpoint after resolving the UI switch-case duplicates and path separator test.\n\n### Current limitations\n\n- Config/history functions are not yet wired to the CLI; there is no interactive config or history UI.\n- Rust config save is atomic through a temporary file, but replacement behavior on Windows needs explicit verification before the CLI starts writing user config.\n- Baseline Go release checksums and tagged release assets are unavailable locally and must be recorded from a successful Go tag/release before production release cutover.\n- Go release CI runs snapshot builds on `main`; it remains unchanged during migration.\n\n### Next checkpoint\n\nEvaluate and document audio/TUI crate choices across all target platforms, then prototype terminal rendering and audio capture behind small interfaces before committing to a full UI/audio dependency set.\n\n## Checkpoint 3 — Config/history persistence and read-only commands\n\n**Date:** 2026-12-18  \n**Branch:** `rust-rewrite`\n\n### Changes\n\n- Added standard config/history file path helpers under `~/.echomind`, with Windows home lookup preferring `USERPROFILE` and Unix lookup using `HOME`.\n- Added atomic JSON persistence helpers, config save/load, and history insertion. History entries are prepended and entries without a type default to `audio`, matching Go behavior.\n- Corrected batch default handling: zero/missing means 10 minutes; values above 15 are capped at 15, matching Go's config normalization.\n- Wired `echomind config` as an initial read-only settings report and `echomind history` as a plain-text history listing. The API key is never printed; only whether one is configured is shown. These are intentionally useful first steps, not claims of parity with the Go interactive screens.\n- Added round-trip persistence tests and a beginner-oriented `rust/README.md` with toolchain, build, test, and current functionality instructions.\n- No Go source, GoReleaser configuration, or GitHub release workflow was changed.\n\n### Verification\n\n- `cargo fmt --check` passed.\n- `cargo test --locked --offline` passed (8 tests, including Go JSON fixtures, round-trip persistence, history prepend/default type, and CLI parsing).\n- `cargo clippy --locked --offline --all-targets -- -D warnings` passed.\n\n### Current limitations\n\n- `config` prints settings but does not yet provide the Go interactive editor or write user config from the command.\n- `history` is a text listing, not the interactive browser; `install`, `record`, and `transcript` remain scaffolds.\n- Atomic replacement behavior still needs testing on Windows with an existing destination file before relying on config writes in production.\n- Audio and TUI crate choices have not been finalized. Check support, native requirements, licenses, and cross-target build implications before starting those features.\n\n### Next checkpoint\n\nBuild the first usable recording flow by connecting a Ratatui event loop to CPAL capture, then stop/pause/cancel and save raw capture as WAV. Keep MP3/FLAC encoding behind a separate format layer until its cross-platform requirements are verified.\n\n## Checkpoint 4 — Audio/TUI dependency evaluation and prototypes\n\n**Date:** 2026-12-18  \n**Branch:** `rust-rewrite`\n\n### Changes\n\n- Evaluated Ratatui, Crossterm and CPAL against the existing Rust 1.85 minimum and Windows/Linux/macOS support goals. Choices and caveats are in `rust/DEPENDENCY_DECISIONS.md` with upstream references.\n- Selected Ratatui 0.29.0 because 0.30 requires Rust 1.88; paired it with Crossterm 0.28.1 to align with Ratatui's backend dependency.\n- Added a Ratatui recording-screen renderer and an in-memory `TestBackend` test. This validates rendering without requiring a physical terminal.\n- Added a CPAL default-input capture adapter. It supports F32/I16/U16 inputs, pause/resume, a nonblocking sample receiver, and a bounded queue so the audio callback does not wait on UI work. Dropped callback blocks are counted.\n- Added these dependencies to `Cargo.toml` and locked resolved versions.\n- Updated `rust/README.md` to label audio/TUI code as prototypes and link to the dependency decision record.\n- Go sources and GoReleaser files remain unchanged.\n\n### Verification\n\n- Windows host target `x86_64-pc-windows-msvc` compiled the CPAL, Crossterm and Ratatui dependency graph and the application.\n- `cargo fmt --check` passed.\n- `cargo test --locked --offline` passed (9 tests, including Ratatui rendering and existing compatibility tests).\n- `cargo clippy --locked --offline --all-targets -- -D warnings` passed.\n\n### Current limitations and risks\n\n- Only the Windows MSVC target is installed here. Linux and macOS builds have not been verified; CPAL requires ALSA development files on Linux, and current CPAL CoreAudio documentation lists macOS 14.2 as the minimum.\n- Microphone capture has not been exercised against a real device. Queue drops, device selection/loss, and sample conversion need runtime validation.\n- The UI renderer and CPAL adapter are not connected to `record`. No audio is saved yet.\n- CPAL rejects formats other than F32/I16/U16. MP3/FLAC encoding and existing audio-file decoding are not implemented.\n- Do not claim the Go release matrix is supported based only on this Windows-host compile.\n\n### Next checkpoint\n\nVerify the recording flow on real microphone hardware and Linux/macOS CI. Then add the Go post-record action menu and config-driven format selection; preserve WAV as the safe baseline while MP3/FLAC support is evaluated.\n\n## Checkpoint 5 — First usable Rust recording flow\n\n**Date:** 2026-12-18  \n**Branch:** `rust-rewrite`\n\n### Changes\n\n- Connected the `record` command to CPAL microphone capture and a Ratatui/Crossterm event loop.\n- Implemented Enter to stop and save WAV, `p`/Space to pause and resume, and `c`/Escape to cancel without saving.\n- Added elapsed-time display excluding paused time, captured-sample count, microphone sample rate/channel display, and dropped callback-block count.\n- Implemented 16-bit PCM RIFF/WAV encoding with checked size/rate arithmetic and tests for headers, sample boundaries, and invalid format inputs.\n- Recordings save under the configured default directory, including leading `~` expansion, as `recording_<unix-seconds>.wav`.\n- Updated `rust/README.md` to reflect the now-connected recording command and clearly list missing post-record menu and MP3/FLAC behavior.\n\n### Verification\n\n- `cargo fmt --check` passed.\n- `cargo test --locked --offline` passed (11 tests).\n- `cargo clippy --locked --offline --all-targets -- -D warnings` passed.\n- CPAL/Ratatui graph compiles for the installed Windows MSVC host target.\n\n### Current limitations and risks\n\n- No real microphone hardware interaction was possible in this automated check. Device capture, pause behavior, callback queue pressure, and saved WAV playback need manual validation.\n- Linux and macOS targets are not installed in this environment and remain unverified.\n- The callback queue deliberately drops complete chunks when full. UI exposes a count, but the app currently still saves the resulting audio; a later checkpoint should warn or reject recordings with drops.\n- The current UI saves immediately on Enter to the configured folder. It does not yet show the Go post-record choice/save dialog or honor configured MP3/FLAC formats.\n- Filenames use Unix seconds, so two recordings started in the same second can collide. Add collision-safe naming before treating the recording flow as production-ready.\n- Existing `transcript`, `install`, interactive `config`, and interactive `history` behavior is still incomplete.\n\n### Next checkpoint\n\nManually validate microphone and WAV output on Windows, then run CI builds on Linux/macOS with their native audio prerequisites. Only add MP3/FLAC selection after codec behavior and packaging are verified.\n\n## Checkpoint 6 — Post-record save/discard and safe history writes\n\n**Date:** 2026-12-18  \n**Branch:** `rust-rewrite`\n\n### Changes\n\n- Added a post-record menu with only the currently implemented actions: Save WAV and Discard. It supports arrow/j-k navigation, Enter, `s`, and `d`/Escape/`q`.\n- Saving now creates files with `create_new` and tries a numeric suffix when the second-based filename already exists. Existing recordings are never overwritten by a name collision.\n- Saved WAV recordings are prepended to the existing Go-compatible history JSON as `audio` entries with RFC3339 UTC timestamps. If history persistence fails after the WAV is saved, the UI reports that separately and leaves the audio file intact.\n- Added RFC3339 timestamp conversion tests and tests proving filename collision handling preserves both recordings. Added a test that the post-record menu offers no transcription option while transcription is not implemented.\n- Updated `rust/README.md` and this checkpoint log.\n\n### Verification\n\n- `cargo fmt --check` passed.\n- `cargo test --locked --offline` passed (14 tests).\n- `cargo clippy --locked --offline --all-targets -- -D warnings` passed.\n- Automated checks use Ratatui's in-memory backend and temporary files; they do not require microphone hardware.\n\n### Current limitations and risks\n\n- Real microphone/WAV playback validation and Linux/macOS target builds are still unavailable in this environment.\n- The action menu intentionally has only Save WAV and Discard. It does not claim parity with Go's save/transcribe/save-both choices.\n- Output format selection remains WAV-only until MP3/FLAC encode support and packaging are verified.\n- Callback block drops are displayed but do not block saving. Future work should decide whether to warn, retry, or reject a lossy capture.\n- WAV writes use `sync_all`; failed writes attempt to remove the partial file. Disk-full/error behavior still needs manual validation.\n\n### Next checkpoint\n\nManually run the Windows microphone checklist and collect a Linux CI result with a native ALSA development environment. Then decide whether to tackle codec support or the headless transcription/provider layer next; avoid claiming the whole platform matrix from cross-checks alone.\n\n## Checkpoint 7 — Partial-capture warning and platform validation prep\n\n**Date:** 2026-12-18  \n**Branch:** `rust-rewrite`\n\n### Changes\n\n- The post-record menu now changes its save label to **Save partial WAV** and displays the number of dropped callback blocks when the bounded audio queue overflowed. Save/discard remains an explicit user decision.\n- Extracted integer sample conversion helpers, clamped signed 16-bit minimum to the normalized `[-1.0, 1.0]` range, and added boundary tests. This caught and fixed an actual `-1.0000305` conversion result.\n- WAV encoding now rejects incomplete channel frames.\n- Added `rust/MANUAL_TESTING.md` with Windows, Linux and macOS microphone, pause/resume, save/discard, history, permission, device-loss, and disk-error checks.\n- Added a test for the dropped-audio warning.\n\n### Verification\n\n- `cargo fmt --check` passed.\n- `cargo test --locked --offline` passed (16 tests).\n- `cargo clippy --locked --offline --all-targets -- -D warnings` passed.\n- Windows host build/tests pass.\n- Cross-target `cargo check --target x86_64-apple-darwin` passed after installing the Rust target. This validates compilation only; it does not test a Mac runtime or microphone.\n- Cross-target `cargo check --target x86_64-unknown-linux-gnu` was attempted and stopped in `alsa-sys`: pkg-config is not configured for a Linux sysroot in this Windows environment. The failure is an environment/cross-toolchain limitation; it is not a successful Linux build. Linux should be checked on a native runner with ALSA development files.\n\n### Current limitations and risks\n\n- Real microphone capture and saved WAV playback remain unverified on physical Windows/macOS/Linux devices.\n- The macOS check was x86_64 only. ARM64 macOS and real deployment minimum still need verification.\n- Linux requires a native CI runner/sysroot and ALSA development files.\n- On queue overflow, partial audio can still be saved by explicit choice; the content may have gaps.\n- WAV file sync and partial-file cleanup are implemented, but disk-full and permission behavior have not been induced in tests.\n- MP3/FLAC, the Go post-record transcribe/save-both options, and the transcript/provider workflow are not implemented.\n\n### Next checkpoint\n\nRun the new native OS matrix in GitHub Actions and complete the manual Windows microphone checklist. Then choose codec support or headless transcription/provider work based on the parity checklist.\n\n## Checkpoint 8 — Native OS CI for the Rust rewrite\n\n**Date:** 2026-12-18\n**Branch:** `rust-rewrite`\n\n### Changes\n\n- Added `.github/workflows/rust-ci.yml`, separate from the Go release workflow. It runs on Rust branch pushes and pull requests to `main`/`rust-rewrite` when Rust or checkpoint documentation changes.\n- The workflow uses native Ubuntu 24.04, Windows, and current macOS runners; installs the pinned Rust 1.94.1 toolchain; installs Linux `pkg-config` and ALSA development files; then runs formatting, locked tests, and Clippy with warnings denied.\n- The workflow has read-only repository permissions and does not publish artifacts or releases.\n- Updated `rust/README.md` to explain the CI workflow and confirm it does not replace GoReleaser.\n\n### Verification\n\n- Local Windows `cargo fmt --check`, `cargo test --locked --offline`, and `cargo clippy --locked --offline --all-targets -- -D warnings` passed before this workflow-only change.\n- Local x86_64 macOS cross-target `cargo check` passed.\n- Local Linux cross-target check could not configure pkg-config for a Linux sysroot from Windows. The native Ubuntu job supplies ALSA development files and is intended to provide the missing Linux signal.\n- GitHub Actions retired its macOS 14 hosted runner on November 2, 2026, so the workflow uses `macos-latest` instead of the retired `macos-14` label. See [GitHub's retirement notice](https://blog.github.com/changelog/2026-10-01-github-actions-macos-14-runner-image-retirement/).\n\n### Current limitations and risks\n\n- The workflow has been authored but cannot be run from this local session; its first hosted result must be reviewed and recorded.\n- Manual microphone validation on actual hardware remains outstanding. CI compilation does not prove permission prompts, device capture, pause behavior, or saved audio playback.\n- `macos-latest` moves over time; review the runner image and target architecture when CI first runs.\n- Windows/Linux/macOS release packaging and artifact matrix are not yet configured for Rust.\n\n### Next checkpoint\n\nReview the first native CI results, fix platform compile failures, and collect a manual Windows microphone test result. After those gates, continue parity work on WAV output format choices or the headless transcription/provider pipeline, with GoReleaser left in control of Go releases.\n
## Checkpoint 9 — Headless OpenAI/Groq transcription slice

**Date:** 2026-12-18 · **Branch:** `rust-rewrite`

### Changes

- Added Reqwest 0.13.5 with blocking multipart, JSON, and Rustls support. The synchronous CLI uses a bounded three-minute request without adding an async runtime.
- Added an OpenAI-compatible transcriber for OpenAI and Groq. It accepts WAV/MP3/FLAC/OGG/M4A/MP4/WebM/AAC files, sends model/file/custom prompt data, handles provider errors, and trims empty responses.
- Added configured-key-first resolution followed by provider environment variables and `ECHOMIND_API_KEY`; tests use an injected lookup function.
- Wired `transcript <file> --plain` and `--out` for single-file OpenAI/Groq requests. `--out` saves UTF-8 text and adds a Go-compatible transcript history row. Unsupported providers/options return explicit errors.
- Added local mock HTTP tests for multipart payload/auth/model/prompt, provider errors, and API key precedence. No real provider or credentials are used.
- Updated the Rust README and dependency decision notes. Go sources and GoReleaser remain unchanged.

### Verification

- `cargo fmt --check` passed.
- `cargo test --locked --offline` passed (21 tests).
- `cargo clippy --locked --offline --all-targets -- -D warnings` passed.
- Verified on Windows MSVC; hosted native OS CI has not run.

### Limitations

- Gemini is the Go default but is not implemented yet; default-config transcription reports it as unsupported until OpenAI/Groq is selected.
- Long-audio batching, interactive review, smart/verbatim, translation, diarization, timestamps, decoding, and splitting are not implemented. `--batch-minutes` and unsupported flags return errors.
- No real provider request or end-to-end audio file was tested. Reqwest's Rustls/AWS-LC build cost needs measurement in native CI.

### Next step

Review native CI results, add Gemini and long-audio batching behind provider-neutral interfaces, then validate one credentialed request manually without logging the credential.

## Checkpoint 10 - Gemini API transcription

**Date:** 2026-12-19
**Branch:** `rust-rewrite`

### Changes

- Connected the headless transcript command to provider-neutral dispatch. The existing Rust config defaults to Gemini, so a normal `transcript <file> --plain` now follows the Gemini path without requiring a provider override.
- Implemented single-file Gemini API transcription through `v1beta/models/{model}:generateContent`, including the Go default model `gemini-transcribe-1`, inline audio data, `x-goog-api-key`, optional prompt text, and the API's audio transcription response parts.
- Added Gemini key lookup from configured `api_key`, then `GEMINI_API_KEY`, `GOOGLE_API_KEY`, and `ECHOMIND_API_KEY` in that order.
- Added an inline size guard at 14 MiB. Larger files receive a direct message because resumable Files API upload and long-audio batching are still pending.
- Updated the Rust README and dependency notes. Go sources and GoReleaser configuration remain unchanged.

### Verification

- `cargo fmt` completed.
- `cargo test --locked --offline` passed (24 tests, including two mocked Gemini API requests and Gemini key fallback; no real key or network provider call used).
- `cargo fmt --check` and `cargo clippy --locked --offline --all-targets -- -D warnings` passed on the Windows host.
- Cross-platform hosted CI checks are pending for this checkpoint.

### Limitations

- Only inline single-file Gemini transcription is supported. The Go Files API upload, batching, speaker diarization, timestamps, translation, and full SMART/VERBATIM option mapping still need porting.
- The default model name matches the Go app; a real credentialed request has not been made in this session.
- The Rust release workflow/artifacts remain unimplemented. GoReleaser still controls existing releases.

### Next step

Port Gemini Files API upload and long-audio batch handling, then map the provider-specific transcription options and validate against a real Gemini API key without logging it. Review hosted Rust CI and preserve the Go release pipeline during all follow-up work.

## Checkpoint 11 - Gemini Files API, WAV batching, and transcription options

**Date:** 2026-12-19
**Branch:** `rust-rewrite`

### Changes

- Added Gemini resumable Files API upload for payloads larger than 14 MiB, with API key authentication, upload finalization, file URI use in `generateContent`, and best-effort deletion of the temporary remote file after generation succeeds or fails.
- Added PCM WAV duration batching. The splitter preserves the RIFF format/data headers, writes corrected chunk lengths, avoids tiny trailing chunks, and records offsets for timestamp shifting. Non-WAV audio is sent as one request; Gemini Files API handles large bodies.
- Connected transcript CLI/config options to Gemini: smart or verbatim mode, speaker diarization, timestamps, translation, custom vocabulary, prompt, and batch duration. Dedicated transcription model requests carry supported options in `audioTranscriptionConfig`; prompt, translation, and timestamp requests use the multimodal model path.
- Added speaker-turn formatting from Gemini `audioTranscription` parts and timestamp offset adjustment between WAV chunks.
- OpenAI/Groq still use their compatible single-file endpoint. The CLI now reports Gemini-only options for those providers instead of silently ignoring them.
- Updated the Rust README and dependency decisions. No new crate was needed; Go sources and GoReleaser remain unchanged.

### Verification

- `cargo fmt` completed.
- `cargo test --locked --offline` passed (28 tests), including mocked Files API start/upload/delete requests, transcription option payload, speaker formatting, timestamp shifting, and WAV splitting/header checks. No real API key was used.
- `cargo fmt --check` passed.
- `cargo clippy --locked --offline --all-targets -- -D warnings` passed on the Windows host.
- Hosted native Linux/macOS CI and a real credentialed Gemini request remain outstanding.

### Limitations

- Duration batching is currently implemented for PCM WAV only. Other supported formats are sent whole; large ones use the Files API. There is no Rust ffmpeg integration yet.
- Timestamp and translation instructions use the multimodal model, matching the current Go request routing. The model may produce timestamps as text; Rust does not yet expose structured word timings.
- The temporary-file delete is best effort so a cleanup failure does not discard a valid transcript. The remote file may remain until Google's retention period if cleanup itself fails.
- Live microphone transcription, transcript review, and recording-to-Gemini flow remain future work. This checkpoint is file transcription, not real-time streaming.

### Next step

Run the native Rust CI matrix and validate one Gemini API request with the user's own API key. Continue parity on recording-to-transcription and structured timestamp results, then update GoReleaser only after the Rust release plan's explicit cutover gates are met.

## Checkpoint 12 - Record and transcribe from the post-record menu

**Date:** 2026-12-19
**Branch:** `rust-rewrite`

### Changes

- Added **Save WAV & Transcribe** to the post-record choices alongside Save WAV and Discard.
- The transcription action saves the audio first, uses the configured provider and transcription settings, saves the transcript as a collision-safe text file beside the WAV, and adds audio/transcript entries to the existing history JSON with the audio linked to the transcript.
- If the API or transcript write fails, the WAV is retained and added to history; the error is shown on screen and returned to stderr.
- Added a transcribing status screen and updated keyboard hints. Existing partial-capture warning remains visible at the choice screen.
- Added a collision-safety test for transcript filenames. Updated README and this checkpoint log. GoReleaser and Go source remain unchanged.

### Verification

- `cargo fmt --check` passed.
- `cargo test --locked --offline` passed (29 tests).
- `cargo clippy --locked --offline --all-targets -- -D warnings` passed on the Windows host.
- The test suite uses mock Gemini endpoints; no live microphone or real Gemini API request was used.

### Limitations

- The post-record transcription currently saves the WAV first; transcribe-only without an audio file is not available.
- The synchronous HTTP request temporarily blocks UI input, although the terminal displays a status message. A cancellable background task and batch progress UI are future work.
- Transcript export from this menu is TXT only. Markdown/review/copy/retry features remain future work.
- Native hosted CI, physical microphone validation, and a real credentialed API request remain outstanding.

### Next step

Run the final Rust checks and native CI matrix, then validate recording, WAV playback, and one Gemini API transcription on actual hardware/API credentials. Continue with responsive background transcription and review/save-format options while keeping the Go release path untouched.

## Checkpoint 13 - Transcribe-only, transcript review, and history browser

**Date:** 2026-12-19
**Branch:** `rust-rewrite`

### Changes

- Expanded the post-record menu to **Save WAV**, **Transcribe only**, **Save WAV & Transcribe**, and **Discard**. Transcribe-only writes a uniquely named temporary WAV and removes it when the operation is done.
- Moved recording-triggered transcription to a worker thread. The terminal stays responsive enough to redraw a spinner while the blocking provider request runs. API cancellation and per-batch progress are not implemented.
- Added a transcript preview with scrolling and TXT, Markdown, or discard choices. Markdown exports include generation time and configured provider/model metadata. Output filenames are collision-safe.
- Connected the same preview flow to `transcript <file>` by default. `--plain` and `--out` remain available for scripts.
- Replaced the plain `history` listing with a selectable Ratatui browser showing the selected record's type, format, timestamp, audio path, and linked transcript path.
- Replaced the read-only config report with a small interactive editor for provider/default model, mode, diarization, timestamps, and batch length. The editor never displays the API key; saving an existing config file is covered by a replacement test on Windows.
- Implemented `install`: copy the executable and `em` shorthand to `~/.echomind/bin`, preserving/replacing existing targets through a staged copy. It prints PATH instructions and does not edit the user's PATH automatically.
- Updated the README and added renderer, export, config editor, and installer tests. Go sources and GoReleaser are unchanged.

### Verification

- `cargo fmt --check` passed.
- `cargo test --locked --offline` passed (36 tests), including transcript TXT/Markdown writes, Ratatui history/review/config rendering, config replacement, and staged installer replacement.
- `cargo clippy --locked --offline --all-targets -- -D warnings` passed on the Windows host.
- No real Gemini API key, microphone, or hosted native CI was used in this checkpoint.

### Limitations

- The spinner keeps the screen rendering while the request runs, but there is no cancel control, batch progress indicator, or timeout adjustment from the UI.
- The history browser is read-only: it does not open, delete, or rename files.
- The config editor changes a common subset; directory, translation language, custom vocabulary, and direct API key entry are not editable there. History browsing is read-only.
- The installer does not modify PATH or create shell profile entries. Clipboard copy, transcript retry/summarize/polish, MP3/FLAC encode, and OS matrix release packaging remain outstanding.
- Real device behavior, Linux/macOS native builds, and a credentialed Gemini request still require manual/hosted validation.

### Next step

Continue parity with history file actions, codec support, and release packaging. Keep the GoReleaser workflow intact until all release and platform gates are verified.

## Checkpoint 15 - Transcript review actions

**Date:** 2026-12-19
**Branch:** `rust-rewrite`

### Changes

- Added cross-platform clipboard copying through PowerShell, `pbcopy`, `wl-copy`, `xclip`, or `xsel`, passing transcript bytes over stdin rather than interpolating transcript content into a shell command.
- Expanded transcript review into a draft workflow. `c` copies, `u` summarizes with Gemini, `p` polishes with Gemini, `r` retries transcription from source audio, and `o` restores the initially generated transcript. Saving TXT or Markdown writes the current draft; discarding leaves it unsaved.
- Retry reports when source audio is unavailable, as happens when a recording was not saved before transcription. A temporary recording remains available for retry through the review flow and is removed when the flow ends.
- Added Gemini text generation using the configured API key and model, with the existing transcription-only model redirected to the multimodal model for text actions. Other providers receive a clear unsupported-action error.
- Added a local mocked HTTP test for Gemini summarize request path, prompt, response, and API key header. No credentialed request was made.
- Updated the transcript review renderer and README. The Go implementation and GoReleaser workflow are unchanged.

### Verification

- `cargo fmt --check` passed.
- `cargo test --locked --offline` passed (37 tests).
- `cargo clippy --locked --offline --all-targets -- -D warnings` passed on the Windows host.
- `git diff --check` passed.

### Limitations

- Clipboard behavior was implemented for common platform utilities but not manually exercised on macOS/Linux in this Windows environment.
- Gemini summarize/polish were validated with a mock server only; no API credentials or billing access were tested.
- Retry, summarize, and polish cannot be interrupted while the request is running. Gemini streaming output is not implemented.

### Next checkpoint

Continue with the remaining config fields and history open-file actions. Then decide whether true Gemini Live streaming is required, proceed with recovery/codecs, and keep native OS/release validation before any Rust release ownership changes.

## Checkpoint 16 - Recording options and remaining local parity

**Date:** 2026-12-19
**Branch:** `rust-rewrite`

### Changes

- Expanded the config editor to cover output folder, WAV/MP3/FLAC, quality, waveform orientation, provider/model/API key, transcription mode, speaker labels, timestamps, translation language, vocabulary, and batch length. Text fields support typing, Backspace, and Delete. The API key is never drawn into the UI.
- Added per-recording name, folder, format, and quality choices after capture. WAV is encoded directly. MP3 uses `ffmpeg` `libmp3lame` at 64/128/192 kbit/s for low/medium/high; FLAC maps those choices to compression levels 0/5/8. Codec exports fail clearly if `ffmpeg` is unavailable and keep collision-safe destination names.
- Rendered the configured horizontal or vertical waveform during capture.
- Added interrupted-recording recovery. Rust writes a versioned recovery file separate from Go's `recovery.bin`, reads both formats, recovers Go's legacy raw mono float samples at 44.1 kHz, and records recovered WAVs in history. The Rust-specific file avoids making an old Go build misread Rust's metadata header.
- Added history actions to open the selected file or transcript through the OS default application, reporting missing/moved files in the browser.
- Added optional ffmpeg splitting for non-WAV transcription files. When ffmpeg is missing or cannot split a file, the existing whole-file request remains available.
- Added the future audio customization scope to `RUST_MIGRATION_PLAN.md`: trim, normalization, noise reduction, sample/channel/bit-depth choices, export presets/metadata, and preview-before-save.
- Go code, GoReleaser, and Go release workflows remain unchanged.

### Verification

- `cargo fmt --check` passed.
- `cargo check --locked --offline` passed.
- `cargo clippy --locked --offline --all-targets -- -D warnings` passed; this compiled all targets but tests were not executed in this checkpoint.
- `git diff --check` passed.
- No microphone capture, real Gemini request, or ffmpeg encode/split was run in this environment.

### Remaining work

- Gemini Live transcription remains a separate WebSocket capture path. Google's current guide specifies 16 kHz little-endian PCM streaming and bidirectional JSON messages; this requires dedicated session lifecycle and reconnect handling, plus validation with an API key and microphone.
- Add request cancellation/batch progress and test ffmpeg paths on machines with and without ffmpeg.
- Run native Linux/Windows/macOS microphone, clipboard, recovery, installer, and release workflow checks. Rust is still not a GoReleaser replacement.

### Next checkpoint

Prototype Gemini Live transcription without removing post-record transcription. Then add cancellation/progress and run the platform/manual validation gates before considering any release workflow change.

## Checkpoint 14 - Remaining migration work inventory and handoff

**Date:** 2026-12-19
**Branch:** `rust-rewrite`

### Changes

- Added a current implementation status to `RUST_MIGRATION_PLAN.md`, separating shipped Rust slices from partial behavior and outstanding gates.
- Listed the remaining product, API/provider, audio, platform, and release work. The inventory calls out that Rust recording currently transcribes after stop; it is not Gemini Live streaming.
- Set the next checkpoint order: transcript copy and Gemini text actions; richer config/history actions; decide/prototype Live API streaming; recovery and codec/splitting; then native CI, manual hardware/API validation, and release rehearsal.
- Go sources, GoReleaser, workflows, and application code were not changed in this documentation checkpoint.

### Verification

- Reviewed the status against the current Rust README and Checkpoint 13 code/log.
- No tests were run because this checkpoint changes documentation only. The last code verification remains 36 tests plus formatting and Clippy on the Windows host.

### Next checkpoint

Start with transcript copy and Gemini summarize/polish/retry, then continue in the ordered checklist in `RUST_MIGRATION_PLAN.md`. Keep the Go release workflow unchanged.

## Checkpoint 17 - Opt-in Gemini Live transcription

**Date:** 2026-12-19
**Branch:** `rust-rewrite`

### Changes

- Added an opt-in Gemini Live toggle and a separate Live model setting. Live transcription is disabled by default, uses the existing Gemini API key resolution, and is available alongside the existing post-record transcription flow.
- Added a blocking WebSocket client on a worker thread. It waits for Gemini's setup acknowledgement, streams bounded audio chunks as mono 16 kHz little-endian PCM, receives interim and final input transcription, and closes the audio stream when recording stops.
- Added real-time transcript display during capture, including interim text, a Live connection/error status, and a count when the bounded Live queue drops audio chunks. Captured audio remains available for saving and post-record retry if Live fails or returns no transcript.
- Added handling for configured transcription mode, speaker labels, custom vocabulary, and Live word timestamps when the service includes segment offsets. Live mode switches to VERBATIM when diarization or timestamps are requested.
- Added Tungstenite with Rustls native roots. Documented why the WebSocket client is blocking and why Live remains opt-in in `rust/DEPENDENCY_DECISIONS.md`.
- Updated the config editor, README, migration plan, and this log. The Go implementation, GoReleaser configuration, and Go release workflows remain unchanged.

### Verification

- `cargo fmt --check` passed.
- `cargo check --locked --offline` passed.
- `cargo clippy --locked --offline --all-targets -- -D warnings` passed; test targets compiled but tests were not executed.
- `git diff --check` passed.
- No real Gemini API session, API key, microphone capture, or native Linux/macOS runtime was used.

### Limitations

- Live service/model access and the exact transcription settings must be validated with a real API key and microphone. Post-record transcription remains available as fallback.
- Reconnection is not implemented. When a Live session fails or Gemini closes it, the UI reports the issue and the captured audio can still be transcribed after recording.
- The Live worker uses a bounded queue; overflow is reported as dropped chunks and can leave gaps in the Live transcript. The saved recording path is independent.
- The client requests audio response modality as required by the current Live WebSocket setup, with a transcription-only instruction; generated audio is not played.
- Credentialed API, device, pause/resume, and OS matrix checks remain release gates. GoReleaser remains the production release path.

### Next checkpoint

Validate Live with a Gemini API key and microphone, then implement cancellation and batch progress for the post-record transcription and Gemini text actions. Exercise ffmpeg paths and complete the native OS/release validation gates before any Rust release cutover.

Suggested commit message: `feat(rust): add opt-in Gemini Live transcription`

## Checkpoint 18 - Independent voice-note and transcription workflows

**Date:** 2026-12-19
**Branch:** `rust-rewrite`

### Changes

- Kept Live transcription opt-in and clarified the three distinct recording uses: save a voice note with Live disabled and no API key, transcribe after recording with Live disabled, or enable Live for interim text while capturing.
- Stops Live microphone input as soon as capture stops. The post-record choice can still use Live's final text; save-only does not wait for that response or open transcript review, and discard closes the session and removes recovery data.
- Added a clear post-record screen note explaining that Live sends audio during capture and should be turned off for voice-note-only use.
- Added active Gemini batch progress to recording transcription. The progress message identifies the current batch, including batches created by WAV or optional ffmpeg splitting.
- Updated the README and migration status to distinguish code-complete behavior from unverified device/API behavior. Go sources and GoReleaser remain unchanged.

### Verification

- `cargo fmt --check` passed.
- `cargo check --locked --offline` passed.
- `cargo clippy --locked --offline --all-targets -- -D warnings` passed; tests were not executed.
- `git diff --check` passed.
- No real API key, Gemini Live session, microphone session, or ffmpeg encode/split was used.

### Remaining gaps

- In-flight blocking HTTP transcription and Gemini text requests cannot yet be cancelled from the TUI. Batch progress is visible, but the current request runs until completion or its configured timeout.
- Credentialed Gemini/API, Live mode and model, microphone, ffmpeg-present/absent, native OS, installer, and release checks remain open. Therefore this checkpoint is not a release-readiness declaration.
- GoReleaser remains the production release path. Rust release packaging and tag ownership are unchanged.

### Next checkpoint

Add safe cancellation for provider requests and Gemini text actions, then perform credentialed and device validation where available. Continue with ffmpeg and native platform/release gates before deciding whether Rust is ready to replace the Go CLI.

Suggested commit message: `feat(rust): clarify voice note and transcription flows`

## Checkpoint 19 - Rust terminal UI visual refresh

**Date:** 2026-12-19
**Branch:** `rust-rewrite`

### Changes

- Replaced plain default Ratatui borders with a consistent EchoMind palette inspired by the Go UI: purple brand accents, mint success, amber attention, coral discard/error, and muted helper text.
- Added rounded, titled panels and clearer hierarchy to capture, waveform, keyboard shortcuts, post-record choices, transcript review, history, and configuration screens.
- Replaced text-only history/config selection with highlighted Ratatui lists and added a selected-item detail pane for both screens.
- Kept the existing keys, post-record actions, configuration fields, and secret-hiding behavior intact. The Go terminal UI is unchanged.

### Verification

- `cargo fmt --check` passed.
- `cargo check --locked --offline` passed.
- `cargo clippy --locked --offline --all-targets -- -D warnings` passed; test targets compiled but tests were not executed.
- No interactive terminal screenshot or resize test was run in this session.

### Limitations

- Ratatui colors depend on terminal support; the layout uses clipping and wrapping but has not been visually checked in small terminal windows or Windows Terminal/PowerShell variants.
- This is a visual hierarchy pass, not a complete feature redesign. Motion, mouse interaction, and theme preferences are not implemented.

### Next checkpoint

Run the Rust UI interactively at common terminal sizes and adjust any clipping or readability issues. Then continue with request cancellation and the remaining API, audio-device, platform, and release validation gates.

Suggested commit message: `style(rust): refresh terminal UI screens`

## Checkpoint 20 - Microphone warning and codec fallback handling

**Date:** 2026-12-19
**Branch:** `rust-rewrite`

### Changes

- Removed per-event `eprintln!` from CPAL's stream-error callback. The callback now stores a warning count and latest message; the recording UI reports the warning and notes that audio may contain gaps without flooding the terminal.
- If the user selects MP3/FLAC while `ffmpeg` is missing, recording now saves a WAV copy instead of exiting with code 1. The completion message identifies the requested format, fallback format, and saved path; history records the actual WAV extension.
- Other codec errors still surface as errors. The fallback is specifically for the missing-ffmpeg condition so it does not hide encoder failures.
- Updated the Rust README and migration status. The Go implementation and GoReleaser remain unchanged.

### Verification

- `cargo fmt --check` passed.
- `cargo check --locked --offline` passed.
- `cargo clippy --locked --offline --all-targets -- -D warnings` passed; tests were not executed.
- `git diff --check` passed.
- No physical microphone or ffmpeg-absent runtime session was exercised; the reported device warning may reflect a hardware/backend issue and needs a real-device check.

### Limitations

- Backend stream warnings do not prove the microphone stream recovered; this change surfaces them and preserves the app workflow, but the user should inspect the recording for gaps.
- MP3/FLAC export still requires `ffmpeg`. Without it, the application deliberately keeps the recording as WAV and reports that result.

### Next checkpoint

Try recording and stopping with WAV, then repeat with MP3/FLAC selected and `ffmpeg` absent. Check the saved WAV and history entry. Investigate any recurring device underrun/overrun on the affected audio backend and consider configurable device selection/buffer sizing if the problem persists.

Suggested commit message: `fix(rust): preserve recordings on audio and codec warnings`
