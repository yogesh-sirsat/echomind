# Rust dependency decisions

Status: initial prototype selections. Revisit these before they become permanent product commitments.

## Terminal UI

- **Ratatui 0.29.0** is the first UI framework choice. It supports immediate-mode rendering and has a test backend, which lets us test layout without requiring a real terminal.
- **Crossterm 0.28.1** is used as the platform terminal/event layer. It is aligned with Ratatui 0.29's backend dependency to avoid bringing two Crossterm versions into the application.
- Ratatui 0.30.2 was not selected because it requires Rust 1.88, while this project currently declares Rust 1.85 as its minimum. Ratatui's docs recommend the main `ratatui` crate for applications and Crossterm as its default backend.

## Audio capture

- **CPAL 0.18.2** is the initial low-level microphone API. CPAL exposes system input devices and stream callbacks behind one Rust API; that maps better to EchoMind's capture needs than a playback-oriented abstraction.
- The prototype uses a bounded channel and nonblocking `try_send` in the audio callback so terminal/UI work cannot make the callback wait. It counts dropped callback blocks; the future recording loop must drain the receiver regularly and surface drops as a clear error/status.
- The current prototype accepts F32, I16 and U16 microphone samples. Other formats report a clear error and must be added before declaring device compatibility.
- CPAL's current platform notes require ALSA development files on Linux even when optional PipeWire/PulseAudio/JACK backends are enabled. Its current CoreAudio backend lists macOS 14.2 as the minimum. That macOS minimum may be stricter than EchoMind's existing Go build; verify the actual product support target before locking CPAL 0.18.2 as final.

## HTTP transcription

- **Reqwest 0.13.5** is used with its blocking client, multipart form, JSON, and Rustls features. The CLI path is synchronous today, so blocking Reqwest avoids adding an async runtime just for the initial headless request. The timeout is bounded at three minutes.
- Rustls avoids requiring system OpenSSL libraries in release environments. Its selected crypto provider currently adds AWS-LC build cost; CI should measure that on all native runners.
- Provider keys are resolved from existing config first, then provider-specific environment variables, then `ECHOMIND_API_KEY`. Gemini accepts `GEMINI_API_KEY`, `GOOGLE_API_KEY`, or `ECHOMIND_API_KEY`. Tests inject an environment lookup function and use a local mock HTTP server; they never need real provider credentials.
- Gemini uses the same blocking Reqwest client and `base64` crate to send small audio files to the Gemini API `generateContent` endpoint as inline data. Its API key is sent in `x-goog-api-key`; no Gemini consumer-app login or subscription OAuth flow is used. Files over 14 MiB are rejected until the resumable Files API upload and batching path is ported.
- Gemini files above 14 MiB use Google's resumable Files API upload protocol. The temporary file is deleted after transcription, including when generation fails. PCM WAV input can be split in memory at the configured duration; timestamps are offset when requested. Other formats are uploaded whole. No audio decoding crate was added: the WAV splitter preserves PCM chunks and updates RIFF sizes without decoding samples.
- The initial provider slice supported OpenAI/Groq compatible multipart transcription. Gemini file upload, PCM WAV batching, mode, diarization, vocabulary, timestamps, translation, and prompt options are now implemented. OpenAI/Groq advanced options remain limited to their compatible API behavior.

## Gemini Live WebSocket

- **Tungstenite 0.30.0** provides the blocking WebSocket client for the opt-in Gemini Live session. The app already uses worker threads around synchronous capture and HTTP work, so this avoids introducing an async runtime solely for one WebSocket feature.
- The `rustls-tls-native-roots` feature uses Rustls with the operating system's trusted root certificates and avoids an OpenSSL dependency. The dependency is used only for Gemini Live; the existing post-record provider path remains on blocking Reqwest.
- Live audio is converted to mono 16 kHz signed 16-bit little-endian PCM before it enters the bounded session queue. The queue prevents the microphone callback from waiting on network activity; if it fills, the UI reports dropped Live chunks and saved audio can still use the post-record transcription path.
- Live remains disabled by default. The WebSocket behavior, model availability, and account access have not been validated against a real Gemini API session. Keep the dependency selection provisional until the native OS matrix and credentialed manual check pass.

## Rust version and dependency policy

- Keep Rust 1.85 as the declared minimum until a real dependency requires a higher version and that change is documented.
- Keep exact resolved versions in `Cargo.lock`; use `cargo ... --locked` in CI and release builds.
- Check each direct and transitive crate's license, maintenance state, native build needs, and target support before shipping. The current prototypes are not yet a complete license audit.

## References checked on 2026-12-18

- Ratatui crate docs and version/MSRV info: <https://docs.rs/crate/ratatui/latest> and <https://docs.rs/ratatui/latest/ratatui/>
- Crossterm cross-platform terminal support: <https://docs.rs/crossterm/latest/crossterm/>
- CPAL platform backends and Linux build dependencies: <https://github.com/RustAudio/cpal>
- CPAL release history: <https://github.com/RustAudio/cpal/releases>
- Reqwest blocking multipart docs: <https://docs.rs/reqwest/latest/reqwest/blocking/multipart/> and <https://docs.rs/reqwest/latest/reqwest/blocking/>
- Gemini Files API resumable upload and audio upload examples: <https://ai.google.dev/api/files>
- Gemini Transcribe 1 features and transcription settings: <https://ai.google.dev/gemini-api/docs/transcribe>
