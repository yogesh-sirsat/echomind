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
- `cargo run -- history` opens a keyboard-navigable browser for the existing `~/.echomind/history.json` entries, shows linked transcript paths, and opens the selected recording (`Enter`/`o`) or linked transcript (`t`) with the operating system's default application. Missing or moved files are reported in the browser.
- `cargo run -- install` copies the running executable and an `em` shorthand into `~/.echomind/bin`. It prints the directory to add to PATH and does not change shell or system settings automatically.
- `cargo run -- transcript input.wav --plain` sends an existing audio file to the configured provider. Gemini is the default and uses the Gemini API `generateContent` endpoint; OpenAI and Groq use the compatible transcription endpoint. `--out transcript.txt` saves the result and adds it to history. API keys come from existing config or provider environment variables (`GEMINI_API_KEY`, `GOOGLE_API_KEY`, `ECHOMIND_API_KEY` for Gemini).
- Config/history JSON models, defaults and persistence helpers are covered by unit tests.
- The `record` command connects CPAL default-microphone capture to a Ratatui screen.
- `record` captures from the default microphone, supports pause/resume, cancel, and elapsed time, and renders the horizontal or vertical waveform selected in config. With Gemini Live disabled, it works as a voice-notes recorder without an API key or transcription: choose **Save** after stopping to keep audio only. Choose **Transcribe only** or **Save & Transcribe** to use post-record transcription; this also works with Live disabled. Before saving, choose WAV/MP3/FLAC, quality, file name, and folder. MP3/FLAC encoding uses `ffmpeg` from PATH; WAV has no external codec requirement. Low/medium/high map to MP3 bitrates and FLAC compression levels. Transcription runs on a worker thread with a progress spinner, then opens a review screen for TXT, Markdown, or discard. In review, `c` copies, `u` summarizes with Gemini, `p` polishes with Gemini, `r` retries from source audio, and `o` restores the initial transcript. Saving writes the current draft. Interrupted recordings are offered for WAV recovery on the next `record` launch; Go's legacy raw-float recovery files are also recognized.
- If the callback queue dropped audio blocks, the post-record screen labels the save action as a partial WAV and shows the drop count so the user can choose whether to keep it.
- Microphone backend warnings are shown in the recording screen instead of flooding stderr. If MP3/FLAC export is selected but `ffmpeg` is missing, the recording is preserved as WAV and the completion message gives its path. MP3/FLAC still require `ffmpeg` for the requested encoding.
- `config` provides an interactive editor for save directory/format/quality, waveform orientation, provider/model/key, Gemini Live model and opt-in toggle, transcription mode, diarization, timestamps, translation language, vocabulary, and batch length. Text fields support typing, Backspace, and Delete; key content is never rendered. Existing-file `transcript` opens the review screen by default. Use `--plain` or `--out` for noninteractive use. Gemini supports resumable Files API uploads above 14 MiB, PCM WAV batching, optional `ffmpeg` duration splitting for non-WAV audio, smart/verbatim mode, diarization, custom vocabulary, timestamps, translation, and prompts. Gemini summarize/polish use text generation and honor the configured Gemini API key/model. OpenAI/Groq keep their compatible transcription path and report unsupported Gemini-only options. Recording transcription now reports the active batch; cancellation of in-flight blocking API requests, credentialed Live/API validation, wider provider parity, and Rust release packaging remain outstanding.
- Terminal screens share a purple/mint/amber/coral palette with rounded panels, clearer selection states, and detail panes for history and settings. Visual sizing still needs interactive review in small terminals and across terminal apps.
- Gemini Live transcription is opt-in in `config` (disabled by default). When enabled, `record` streams microphone audio as mono 16 kHz PCM to Gemini Live and shows interim/final text while recording. On stop, choose whether to save audio, transcribe it, save both, or discard. Saving a voice note does not wait for a Live transcript; post-record transcription also works with Live disabled. If Live fails or yields no transcript and transcription was requested, the app falls back to the existing post-record transcription. The Live path uses a separate configurable model and the same Gemini API key settings as batch transcription.

Update this status as each migration checkpoint lands. See [`../MIGRATION_LOG.md`](../MIGRATION_LOG.md) for decisions, verification and the next task.
The current dependency rationale and platform caveats are in [`DEPENDENCY_DECISIONS.md`](DEPENDENCY_DECISIONS.md).
Physical microphone validation steps are in [`MANUAL_TESTING.md`](MANUAL_TESTING.md).
