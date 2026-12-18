# EchoMind Go to Rust Migration Plan

## Goal

Rebuild EchoMind in Rust while preserving the current Go implementation, its release history, user data, command line behavior, and every user facing feature. The Go application remains the known-good reference until the Rust version reaches feature and release parity.

## Recommended repository strategy

Keep this repository and its Git history. Do the migration on a dedicated branch, for example `rust-rewrite`, and build the Rust implementation in a top-level `rust/` directory. Keep Go source and the existing Go release workflow in place during development. Do not replace `main` or delete the Go implementation at the start.

Before migration work begins:

1. Ensure the current Go tree is clean and the merge is committed. Record the exact Go commit and create a protected recovery tag such as `go-v2.1.1-final` (choose the actual version deliberately; do not reuse a published tag).
2. Confirm the existing Go tests pass and produce a known-good release from a tag. Save the release asset list and checksums as a baseline.
3. Create and push `rust-rewrite` from the Go baseline. Keep `main` as the supported Go release line while the rewrite is in progress.
4. Keep the Rust project isolated under `rust/` at first. This allows both implementations and both build systems to coexist without disturbing existing Go users.

Use a separate GitHub repository only if the Rust version is intended to have a distinct product identity, release cadence, issue tracker, or long-term ownership. A same-repository branch and directory preserve provenance and make parity review easier.

## What exists today

The current app is more than a recorder. The migration must account for all of these areas:

- **CLI:** `record`, `transcript`, `config`, `history`, `install`, root help/version, `echomind` and the `em` shorthand.
- **Recording:** microphone capture, pause/resume, cancel, recovery after interruption, selectable quality, waveform display/orientation, post-record save/transcribe/save-both/discard choices, and audio output as WAV, MP3, or FLAC.
- **Transcription:** record-and-transcribe flow, transcription of existing WAV/MP3/FLAC/M4A/OGG files, Gemini/OpenAI/Groq providers, provider/model/key selection, custom prompt, smart/verbatim mode, speaker diarization, timestamps, translation, vocabulary hints, and long-audio batching.
- **Transcript workflow:** review, copy, summarize, polish, restore original text, retry, save TXT/Markdown, optionally save associated audio, headless `--plain` and output-file modes, and batch progress.
- **Configuration and history:** interactive configuration, defaults and feature preferences, JSON config/history, saved audio/transcript records and associated file paths.
- **Terminal UI:** keyboard navigation, screen sizing, progress/spinner feedback, clipboard integration and platform-specific open-file behavior.
- **Platform support:** Windows, Linux and macOS; currently amd64 and arm64 except Windows arm64. Audio capture uses `malgo` and CGO/native toolchains.
- **Release delivery:** `.github/workflows/release.yml` invokes GoReleaser. Main pushes produce snapshot builds; `v*` tags publish GitHub releases. `.goreleaser.yaml` sets version metadata, archives, checksums, cross-compilation and platform targets.

Treat the repository's actual CLI help, README, configuration structs, tests, and Go code as the detailed source of truth. This checklist is a migration index, not a reason to omit undocumented behavior.

## GoReleaser and CI/CD transition

GoReleaser builds Go binaries; it will not build the Rust application. Preserve it unchanged while Go remains the production implementation. Do not point the existing GoReleaser release job at Rust code or remove its workflow during early migration.

### During the rewrite

- Keep `.goreleaser.yaml` and the current release workflow operating on `main` and existing Go tags.
- Add a Rust CI workflow scoped to `rust/**` and Rust workflow/config files. On pull requests and pushes to `rust-rewrite`, it should install the pinned Rust toolchain and run formatting, linting, unit/integration tests, and builds for the host target.
- Add a separate Rust cross-platform build job after basic functionality works. Verify native audio dependencies and cross-compilation rather than assuming that a successful Linux build proves Windows and macOS support.
- Build snapshot artifacts on the rewrite branch for evaluation, but do not publish them as the stable EchoMind release and do not let them overwrite Go releases.
- Retain Go release credentials/permissions and the existing GitHub release process until the cutover decision is approved.

### Release cutover

At parity, make the release ownership change explicit in a dedicated reviewed change:

1. Publish and archive the final supported Go release using the existing GoReleaser workflow. Record its tag and asset checksums.
2. Choose one permanent tag policy before changing triggers. A clear option is to keep existing `v*` tags for Rust releases after cutover and use `go-v*` only for any later Go maintenance release. Update workflow filters so the Go and Rust release jobs can never publish different binaries for the same tag.
3. Replace the production release job with a Rust release workflow (or adopt a Rust release tool after validating its output) that builds the supported OS/architecture matrix, packages archives, creates checksums, attaches release notes, and publishes to GitHub Releases with least-privilege `contents: write` permissions.
4. Preserve the old Go workflow in repository history and document how to reproduce a Go maintenance release from its pinned tag. If Go maintenance remains necessary, keep a separate, explicitly filtered legacy workflow and toolchain.
5. Test the release process on a pre-release tag first. Download and run each asset on its target OS before declaring cutover complete.

The Rust release must retain the user-visible delivery contract: executable name (`echomind`/`echomind.exe`), `em` installation/shorthand behavior, archive naming (or a documented intentional change), README inclusion, checksums, version output, and supported platform matrix. Native audio and codec dependencies are release blockers until verified on clean machines.

## Phased implementation

### Phase 0 — Baseline and safeguards

- Confirm the merge is complete and the working tree is understood; commit or otherwise preserve all intended current changes before branching.
- Run `go test ./...`, `go vet ./...` if applicable, and a Go build. Record results and known platform constraints.
- Capture `echomind --help`, each subcommand's help, config defaults/schema, history examples, release artifact names, version output, and install behavior.
- Create the Go baseline tag and branch `rust-rewrite`.
- Write a feature checklist from README, source and tests. Assign each item a parity test or manual acceptance procedure.

**Exit gate:** a reproducible Go baseline exists; no migration work has changed the Go release path.

### Phase 1 — Rust foundations and compatibility decisions

- Create `rust/Cargo.toml`, `rust/src/main.rs`, module layout, pinned toolchain, formatting/lint configuration, and CI.
- Choose crates only after checking platform support, maintenance, license, and terminal/audio behavior. Likely areas include a CLI parser, terminal UI framework, audio capture, serialization, HTTP clients, and platform clipboard/open helpers. Keep provider and audio interfaces behind local traits so dependencies can be changed without rewriting product logic.
- Decide and document the supported Rust edition/toolchain and native prerequisites. Avoid introducing a requirement that is absent from the Go release without a deliberate product decision.
- Define error handling, cancellation, timeouts, logging/diagnostics, and secret handling before implementing provider calls.
- Add a compatibility note covering config migration, CLI output, history records, filenames and release naming.

**Exit gate:** a minimal Rust binary builds on the primary development platform and CI verifies it without changing Go release behavior.

### Phase 2 — Data and command-line compatibility

- Implement root help/version and the `record`, `transcript`, `config`, `history`, and `install` commands, including all existing flags and aliases.
- Preserve existing config and history locations under `~/.echomind/` (with correct platform home-directory handling), JSON field names, defaults, unknown-field tolerance, and existing user data.
- Add fixture-based tests using representative existing Go config/history JSON. Rust must load those files without destructive rewriting; saving should preserve all supported settings.
- Preserve API key lookup precedence and environment variable names for Gemini, OpenAI and Groq. Never print keys in logs, errors, or debug output.
- Preserve exit codes and stdout/stderr behavior for headless transcription where scripts rely on it.

**Exit gate:** Rust can read existing user configuration/history and all commands/flags parse compatibly; no user data migration is required for normal use.

### Phase 3 — Audio capture and recording UX

- Implement microphone capture, quality selection, pause/resume, elapsed time excluding paused duration, waveform normalization/orientation, stop/cancel, and resource cleanup.
- Implement recovery-file behavior and ensure interrupted audio can be recovered without corrupting a prior recovery file.
- Implement WAV encoding and MP3/FLAC export through verified codec support. Preserve sample rate/quality behavior and avoid modifying captured samples when producing lower-rate transcription copies.
- Implement the post-record choices and saving progress/error feedback.
- Verify microphone permissions, device errors, no-sample recordings, repeated start/stop, cancellation, and cleanup on Windows/Linux/macOS.

**Exit gate:** recording and saved audio work on each release platform; format outputs are playable and recovery behavior is tested.

### Phase 4 — Provider and transcription parity

- Define provider interfaces and port Gemini, OpenAI and Groq behavior, model defaults, key resolution, request formats, retries/timeouts, and actionable errors.
- Port custom prompts, smart/verbatim modes, translation, custom vocabulary, speaker diarization and timestamps.
- Port file transcription for all supported formats and long-audio batching, including `ffmpeg`-dependent splitting behavior and clear missing-tool diagnostics.
- Preserve timestamp offsets and transcript stitching across batches; handle silent batches and provider/API errors.
- Implement headless `--plain` and output-file modes for automation.

**Exit gate:** recorded and existing-file inputs produce equivalent option behavior across all providers; deterministic tests cover request construction, batch stitching and error cases.

### Phase 5 — Transcript UI, config UI, history, and integrations

- Port transcript review, batch progress, retry, copy, save TXT/Markdown, save audio with transcript, summarize, polish, restore-original, and re-transcribe with changed features.
- Port interactive configuration for format, quality, directory, waveform orientation, provider/model/API key, transcription mode, diarization, timestamps, translation, vocabulary and batch length.
- Port history browsing and linked audio/transcript actions.
- Implement clipboard support and open-file/install behavior per operating system, including PATH updates and the `em` shorthand.
- Match keyboard shortcuts, cancel behavior, terminal resize behavior and small-terminal layout.

**Exit gate:** every user-visible Go workflow has a Rust counterpart and the parity checklist is reviewed item by item.

### Phase 6 — Cross-platform CI and release rehearsal

- Run CI on Linux, Windows and macOS; build amd64 and arm64 where supported. Explicitly document any target removed or newly supported.
- Test audio capture/export and clipboard/open behavior on actual target OS runners or hardware where CI cannot provide a microphone.
- Build release archives and checksums from a test tag. Confirm version/commit/date metadata, archive contents, executable names and install instructions.
- Install each artifact on a clean environment without the Rust toolchain. Verify `echomind --version`, `--help`, `install`, and a smoke recording/transcription path where credentials/devices are available.
- Verify a failed release does not publish partial assets and rerunning a release cannot silently replace a published stable release.

**Exit gate:** release candidates are reproducible and installable on every promised platform; GoReleaser remains available until this gate passes.

### Phase 7 — Cutover and legacy support

- Announce the Rust version as the supported implementation only after parity and release gates pass.
- Merge `rust-rewrite` through review; retain the Go baseline tag and source history. Decide whether Go source remains under a `legacy/` directory or is removed from the active tree in a later cleanup. Do not erase the historical Go commits.
- Switch release workflow/tag filters in a separate, auditable change. Keep a documented Go maintenance release procedure if users may need security fixes for the old line.
- Update README, installation instructions, architecture documentation, support matrix, release notes, and contributor setup.
- Monitor the first Rust stable release for config/history compatibility, audio issues, and upgrade regressions before removing any legacy workflow.

**Exit gate:** one clearly designated stable release implementation, documented rollback path to the Go tag, and no ambiguity about which workflow owns each tag.

## Feature parity checklist

Use this checklist in migration pull requests and do not declare parity based only on a successful compile:

- [ ] Commands, aliases, help/version, flags, exit codes and headless use
- [ ] Audio devices, quality levels, waveform options, pause/resume, cancel and recovery
- [ ] WAV/MP3/FLAC recording outputs and existing WAV/MP3/FLAC/M4A/OGG transcription inputs
- [ ] Save/transcribe/save-both/discard workflows and save progress/errors
- [ ] Gemini/OpenAI/Groq, key resolution, models, prompts and provider errors
- [ ] Smart/verbatim, translation, vocabulary, diarization and timestamps
- [ ] Long-audio batching, progress, stitching, offsets and silent chunks
- [ ] Transcript review, copy, TXT/Markdown, summarize, polish, undo, retry and re-transcribe
- [ ] Config UI and compatibility with existing config JSON
- [ ] History UI and compatibility with existing history JSON
- [ ] Clipboard, open-file, install and `em` shorthand on each OS
- [ ] Windows/Linux/macOS binaries and supported architecture matrix
- [ ] Release archives, checksums, version metadata, tag rules and installation docs

## Important risks and mitigations

| Risk | Mitigation |
|---|---|
| CGO-backed Go audio currently depends on cross compilers; Rust audio crates may also need native system libraries | Prototype audio capture and packaging early on all target OSes; make cross-build feasibility a Phase 1/3 decision, not a last-week task |
| Existing config/history could be overwritten or interpreted differently | Use real Go-generated fixtures; test read/write round trips and preserve field names/defaults |
| CLI or TUI behavior drifts during a broad rewrite | Keep Go as a reference, use the feature checklist, and port vertical slices with acceptance criteria |
| API providers differ in request/response details and limits | Keep provider-specific adapters and deterministic tests; test with credentials only in secure CI/manual checks |
| Existing `v*` tag workflow could publish the wrong implementation | Keep Go release workflow untouched before cutover; use disjoint tag filters and rehearse a prerelease |
| Codec/ffmpeg/clipboard behavior varies by OS | Document external tool requirements and test clean installations for every supported platform |
| Rewrite scope expands before value is proven | Complete one end-to-end recording and transcription slice before porting every screen; keep scope tied to the parity checklist |

## Definition of done

The migration is complete when all checklist items pass; existing Go config and history work without data loss; supported platform artifacts install and run on clean machines; provider and headless workflows behave as documented; Go and Rust release triggers cannot overlap; a tagged Rust release has been rehearsed and published; and the Go baseline remains recoverable from its tag and Git history.

## Current migration status (Checkpoint 20)

The Go application remains the production version. Rust has useful, tested Windows-host slices, but this is not a release-ready replacement. The status below distinguishes implemented paths from partial parity so later sessions do not mistake a working command for a finished feature.

### Implemented slices

- Rust CLI scaffold, config/history JSON compatibility, provider key resolution, and `config`, `history`, `install`, `record`, and `transcript` commands.
- CPAL microphone capture with pause/resume, stop/cancel, elapsed time, partial-capture warning, and collision-safe WAV saving.
- Gemini single-file transcription using the configured API key, inline audio, Files API uploads above 14 MiB, temporary remote-file cleanup, PCM WAV duration batching, and supported transcription options.
- OpenAI/Groq compatible single-file transcription, headless `--plain`/`--out`, post-record save/transcribe choices, TXT/Markdown transcript review, and linked history entries.
- Interactive history with open-file actions, a complete Go-config field editor, a local executable/`em` installer that leaves PATH changes to the user, transcript review with copy/Gemini summarize/polish/retry/restore, and per-recording folder/name/format/quality choices.
- WAV export plus optional `ffmpeg` MP3/FLAC recording export, configured horizontal/vertical live waveform, optional non-WAV duration splitting, and interrupted-recording recovery compatible with legacy Go `recovery.bin` input.
- Opt-in Gemini Live transcription over a separate bidirectional WebSocket session. It streams mono 16 kHz PCM while recording, displays interim/final text, and keeps post-record transcription as the fallback. Live uses a separate configurable model and is disabled by default.
- Voice-note-only save works with Live disabled and does not require an API key. Post-record transcription can be selected independently of Live. When Live is enabled, the recording UI explains that audio is streamed during capture; save-only skips Live transcript waiting/review and does not make a post-record transcription request.
- Recording transcription reports which batch is currently being processed. Cancellation of in-flight blocking HTTP calls remains outstanding.
- Rust terminal screens now use a shared accent palette, titled rounded panels, highlighted selection lists, and a selected-item detail pane for settings and history. Interactive sizing and color readability still need a manual terminal review.
- Microphone backend warnings are surfaced in the recording UI instead of being printed repeatedly to stderr. If MP3/FLAC export cannot start because `ffmpeg` is missing, audio is saved as WAV and the actual format is reflected in history.
- Mocked provider and Gemini text-generation tests, config/history fixtures, TUI rendering tests, and Windows-native Rust test/Clippy passes.

### Remaining work for the next checkpoints

#### Product behavior

- [x] Implement opt-in Gemini Live transcription alongside post-record transcription. (Checkpoint 17; real API/model and microphone behavior still require manual validation.)
- [x] Add transcript copy, retry, summarize, polish, and restore-original actions. (Checkpoint 15; platform clipboard and real Gemini requests still need manual validation.)
- [ ] Cancel in-flight provider requests and Gemini text actions. Gemini batch progress is now shown during recording transcription, but current blocking HTTP requests still run to completion/timeout before control returns.
- [x] Complete config editing for output directory/format/quality, waveform orientation, translation language, custom vocabulary, model, and API-key entry without ever rendering a secret. (Checkpoint 16.)
- [x] Add history actions to open linked files and report when a referenced file was moved or deleted. (Checkpoint 16.)
- [x] Implement recovery after interruption and cleanup on user cancel. Validate recovery and cleanup on target hardware. (Checkpoint 16.)

#### Audio and provider parity

- [x] Add MP3/FLAC recording export and configurable quality through optional `ffmpeg`, with a clear error when it is missing. (Checkpoint 16.)
- [x] Add MP3/FLAC/M4A/OGG duration splitting when `ffmpeg` is available, falling back to a whole-file request. (Checkpoint 16; the ffmpeg path still needs a machine with ffmpeg for manual validation.)
- [ ] Validate Live transcription modes, speaker labels, custom vocabulary and word-level timestamp parsing/offsets against a credentialed Gemini Live session; current code consumes Live segment timestamps when returned, while post-record timestamp behavior still asks the multimodal model for formatted timestamps.
- [ ] Reconcile OpenAI/Groq options with Go behavior; those adapters currently support single-file compatible transcription, not the full Gemini option set.
- [ ] Add tests for recording-to-transcription request flow, transcription failures, history linking, and batch progress/error behavior.

#### Platform and delivery gates

- [ ] Run the Rust workflow on native Linux, Windows, and macOS; verify supported amd64/arm64 targets. Local checks so far are primarily Windows, and hosted matrix results are not recorded.
- [ ] Run manual microphone permission, capture, pause/resume, saved-WAV playback, device-loss, cancellation, and Live-session checks on target hardware.
- [ ] Validate a Gemini API request with the user's API key without printing or logging it; mocked tests do not prove account/model/billing access.
- [ ] Verify the installer and PATH instructions on Windows/Linux/macOS, including clean-machine installs without Rust.
- [ ] Build and rehearse Rust archives, checksums, and version metadata on a pre-release tag.
- [ ] Keep GoReleaser and the Go release workflow unchanged until the platform, parity, and release gates pass. Then make any release ownership change in a separate reviewed checkpoint.

### Next checkpoint order

1. Validate the Gemini Live path with a real API key and microphone, including setup, interim/final text, pause/resume, stop, and post-record fallback. Add reconnect behavior if the manual checks show it is needed.
2. Add cancellation for in-flight HTTP requests and Gemini text actions, then exercise MP3/FLAC encode/split with ffmpeg installed and absent. Batch progress is implemented for recording transcription.
3. Run hosted Linux/Windows/macOS CI and manual microphone, recovery, clipboard, codec, API, and installer checks.
4. Rehearse Rust release archives only after the native matrix and Go/Rust trigger separation are verified. Keep GoReleaser as the production release path until that checkpoint.

### Future audio customization scope

Checkpoint 20 adds graceful microphone warning reporting and a WAV fallback if optional ffmpeg encoding is unavailable. The Rust workflow includes voice-note-only, post-record transcription, and opt-in Live paths, plus a shared terminal visual system. Recording retains the Go-matching choices from Checkpoint 16: output directory, file format, quality, waveform orientation, and per-recording name/folder/format/quality. Future product scope can add optional start/end trimming, loudness normalization with a selectable target, noise reduction, channel/sample-rate/bit-depth controls, export presets and metadata, and a non-destructive preview before saving. These are proposals for later checkpoints, not current behavior.
