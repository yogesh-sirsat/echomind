# EchoMind Rust workspace

This directory contains the Rust rewrite in progress. The Go application at the repository root remains the production version and the behavior reference. The Rust program is not a replacement yet.

The `Rust CI` workflow runs formatting, tests, and Clippy on native Linux, Windows, and macOS runners. It does not replace or modify the GoReleaser release workflow.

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
- `cargo run -- config` reads and edits common preferences in the existing `~/.echomind/config.json` format. API key values are never displayed.
- `cargo run -- history` opens a keyboard-navigable browser for the existing `~/.echomind/history.json` entries and shows linked transcript paths.
- `cargo run -- install` copies the running executable and an `em` shorthand into `~/.echomind/bin`. It prints the directory to add to PATH and does not change shell or system settings automatically.
- `cargo run -- transcript input.wav --plain` sends an existing audio file to the configured provider. Gemini is the default and uses the Gemini API `generateContent` endpoint; OpenAI and Groq use the compatible transcription endpoint. `--out transcript.txt` saves the result and adds it to history. API keys come from existing config or provider environment variables (`GEMINI_API_KEY`, `GOOGLE_API_KEY`, `ECHOMIND_API_KEY` for Gemini).
- Config/history JSON models, defaults and persistence helpers are covered by unit tests.
- The `record` command connects CPAL default-microphone capture to a Ratatui screen.
- `record` captures from the default microphone, supports pause/resume, cancel, and elapsed time. After stopping, choose **Save WAV**, **Transcribe only**, **Save WAV & Transcribe**, or **Discard**. Transcription runs on a worker thread with a progress spinner, then opens a review screen for TXT, Markdown, or discard. In review, `c` copies, `u` summarizes with Gemini, `p` polishes with Gemini, `r` retries from source audio, and `o` restores the initial transcript. Saving writes the current draft. Temporary WAV files for transcribe-only are removed automatically after review. Saved audio remains if transcription fails.
- If the callback queue dropped audio blocks, the post-record screen labels the save action as a partial WAV and shows the drop count so the user can choose whether to keep it.
- `config` provides an interactive editor for provider/default model, transcription mode, diarization, timestamps, and batch length. It saves atomically; API key values remain hidden. Directory, translation, and vocabulary are shown but still need a richer editor. Existing-file `transcript` opens the review screen by default. Use `--plain` or `--out` for noninteractive use. Gemini supports resumable Files API uploads above 14 MiB, PCM WAV batching, smart/verbatim mode, diarization, custom vocabulary, timestamps, translation, and prompts. Gemini summarize/polish use text generation and honor the configured Gemini API key/model. Other audio formats are sent as one request (large files use Files API upload). OpenAI/Groq keep their compatible single-file path and report unsupported Gemini-only options. Remaining work includes richer config/history actions, Gemini Live streaming evaluation, recovery, MP3/FLAC splitting, and Rust release packaging.

Update this status as each migration checkpoint lands. See [`../MIGRATION_LOG.md`](../MIGRATION_LOG.md) for decisions, verification and the next task.
The current dependency rationale and platform caveats are in [`DEPENDENCY_DECISIONS.md`](DEPENDENCY_DECISIONS.md).
Physical microphone validation steps are in [`MANUAL_TESTING.md`](MANUAL_TESTING.md).
