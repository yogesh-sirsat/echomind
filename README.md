# 🎙️ EchoMind

**Your terminal-native voice notepad — the fastest way to capture thoughts, record, and transcribe without taking your hands off the keyboard.**

Why stop to type out half-formed thoughts when you can just say them with full expression? EchoMind is a keyboard-first voice note studio and AI transcriber built in Go for developers, writers, and builders who live in the terminal. Whenever an idea strikes, type `em transcript`, speak naturally while keeping your hands on the keyboard, hit `Enter`, and get back to work continuously—with clean, structured, speaker-labeled, timestamped, or summarized Markdown notes ready in your clipboard or notes folder.

Powered by a native CGO audio engine (`malgo`), a responsive Bubble Tea TUI with real-time microphone waveforms, and pluggable AI models (**Google Gemini**, **OpenAI**, and **Groq**), EchoMind ships as a fast, cross-platform single binary for **Linux**, **Windows**, and **macOS**.

---

## 🎯 Why EchoMind? (Use Cases)

- **⚡ Instant Voice Notes (Speak Instead of Typing)**: Capture fleeting ideas, daily logs, and raw thoughts with full expression the moment they hit—no formatting friction, no breaking focus, just speak and keep working continuously.
- **🧑‍💻 Flow-State Dictation for Developers**: Record architecture decisions, bug investigations, PR summaries, or rubber-duck debugging directly inside your IDE terminal with zero mouse clicks or app switching.
- **🤝 Meetings, Standups & Interviews**: Automatically separate speakers (`Speaker 1`, `Speaker 2`, ...) with `[MM:SS]` timestamps, then press `f` to generate concise summaries and action items right after the call.
- **⏳ Long-Form Braindumps & Lectures (No 15-Min Cap)**: Talk as long as you need. EchoMind automatically splits long audio into batches (5, 10, or 15 min), offsets timestamps across chunks, and stitches everything seamlessly to bypass API duration limits.
- **🌍 Multilingual Notes & Technical Jargon**: Translate spoken notes on the fly and supply custom vocabulary (product names, acronyms, frameworks) for cleaner accuracy.
- **🔧 Headless CLI Pipelines**: Transcribe existing `.wav`, `.mp3`, `.flac`, or `.m4a` files from scripts or shell pipes with `echomind transcript recording.wav --plain`.

---

## ✨ Features

- **🚀 Animated Startup**: A lively initialization sequence with progress bars.
- **🎙️ Real-time Recording**: Capture audio with a live blinking indicator and timer.
- **📊 Dynamic Waveform**: Visual feedback based on actual microphone input levels.
- **🤖 AI Transcription (`transcript`)**: Record and transcribe speech with Gemini AI (default), OpenAI, or Groq — then review, apply AI features, copy to clipboard, or save as `.txt` / `.md`.
- **🗣️ Gemini Speech Features**:
  - **Speaker Diarization**: Separate speakers automatically (`Speaker 1`, `Speaker 2`, ...).
  - **Timestamps**: Optional `[MM:SS]` timestamps (auto-offset across long recordings).
  - **Smart vs Verbatim Mode**: Clean formatted output or exact word-for-word transcription.
  - **Translation & Custom Vocabulary**: Translate speech into another language and bias recognition for domain terms/names.
  - **Post-Transcription AI Actions**: Summarize with key points or polish formatting directly from the Review screen (`f`).
  - **Automatic Long-Audio Batching**: No recording length limits — long audio is automatically split into batches (5, 10, or 15 min) and merged seamlessly so you don't hit API duration caps.
- **🔀 Post-Record Actions (`record`)**: After stopping a recording, choose to Save Audio, Transcribe with AI, Save Audio & Transcribe, or Discard.
- **⚙️ Interactive Config**: Configure default format, quality, save directory, AI provider/model/key, and transcription features.
- **🌈 Styled UI**: Terminal interface powered by Bubble Tea and Lipgloss.
- **💾 Auto-Naming & Recovery**: Timestamped filenames and crash recovery for interrupted sessions.

---

## 📥 Installation (For Users)

No Go toolchain or compiler is required — download a pre-built release directly from [GitHub Releases](https://github.com/yogesh-sirsat/echomind/releases).

### 🪟 Windows
1. Download `echomind_<version>_windows_amd64.zip` from the latest release.
2. Extract the `.zip` archive into a folder (for example, `C:\Tools\echomind`).
3. Open PowerShell in that folder and run:
   ```powershell
   .\echomind.exe install
   ```
   This adds EchoMind to your User `PATH` and creates the `em.bat` shorthand so you can run `echomind` or `em` from any terminal. (Restart your terminal once for `PATH` changes to take effect.)

### 🐧 Ubuntu / Linux
1. Download the archive for your architecture from the latest release:
   - `echomind_<version>_linux_amd64.tar.gz` (64-bit x86)
   - `echomind_<version>_linux_arm64.tar.gz` (ARM64)
2. Extract and install:
   ```bash
   tar -xzf echomind_*_linux_amd64.tar.gz
   chmod +x echomind
   ./echomind install
   ```
   This installs `echomind` and the `em` shorthand to `~/.local/bin` and adds `~/.local/bin` to your shell `PATH` if needed.
3. *(Optional)* For clipboard copy (`c`) in transcript review, install `wl-clipboard` (Wayland) or `xclip`/`xsel` (X11). Install `ffmpeg` if you plan to batch-transcribe existing long (>10 min) `.mp3`/`.flac`/`.m4a`/`.ogg` files.

### 🍎 macOS
1. Download `echomind_<version>_darwin_arm64.tar.gz` (Apple Silicon) or `echomind_<version>_darwin_amd64.tar.gz` (Intel) from the latest release.
2. Extract and install:
   ```bash
   tar -xzf echomind_*_darwin_*.tar.gz
   chmod +x echomind
   ./echomind install
   ```

---

## 🤖 AI Transcription Setup

EchoMind defaults to **Google Gemini** (`gemini-transcribe-1`, with support for `gemini-3.5-transcribe`, `gemini-3.5-flash-lite`, etc.) and also supports **OpenAI** (`whisper-1`) and **Groq** (`whisper-large-v3-turbo`).

Set your API key via environment variable (recommended):

**Linux / macOS:**
```bash
export GEMINI_API_KEY="your-gemini-api-key"
```

**Windows (PowerShell):**
```powershell
$env:GEMINI_API_KEY="your-gemini-api-key"
# Or persist across sessions:
setx GEMINI_API_KEY "your-gemini-api-key"
```

Or configure provider, model, API key, and transcription feature defaults interactively via:
```bash
echomind config
```

---

## 🎮 Usage

- `echomind record` (or `em record`): Record audio, then choose to Save Audio, Transcribe with AI, Save Audio & Transcribe, or Discard.
- `echomind transcript` (or `em transcript`): Record audio and immediately transcribe it with AI, review the transcript, toggle/apply AI features (`f`), copy it, or save as `.txt` / `.md` (and optionally save the audio too).
- `echomind transcript <audio-file>` (or `-f <audio-file>`): Transcribe an existing audio file with AI (supports `--diarize`, `--timestamps`, `--mode`, `--translate`, `--vocab`, `--batch-minutes`, `--plain`, `-o`).
- `echomind config`: Configure default save path, format, quality, waveform orientation, AI provider, and transcription feature defaults.
- `echomind history`: Browse past audio recordings and saved transcripts.
- `echomind install`: Install `echomind` and the `em` shorthand to your PATH (cross-platform: Windows, Linux, macOS).
- `echomind --help`: See all available options.

### Keyboard Shortcuts
- **Recording**: `Enter` to stop, `p` / `Space` to pause or resume, `c` / `Esc` to cancel.
- **Post-Record Menu**: `Up`/`Down` (or `1`-`4`) + `Enter` to choose action.
- **Transcript Review**: `s` / `Enter` to save transcript, `f` for AI features (speakers, timestamps, translate, summarize, polish), `z` to restore original transcript after summary/polish, `b` to save audio + transcript, `a` to save audio only, `c` to copy to clipboard, `r` to record again, `q` to quit.
- **Finished**: `o` to open saved file, `c` to copy transcript, `t` to transcribe saved audio, `r` to start again, `q` to exit.

---

## 🛠️ Building from Source (For Developers)

### Prerequisites
- **Go 1.24+** with `CGO_ENABLED=1` and a C compiler:
  - **Windows**: [Mingw-w64](https://www.mingw-w64.org/) or [MSYS2](https://www.msys2.org/) (`gcc` in `PATH`).
  - **Ubuntu / Linux**: `sudo apt install build-essential`.
  - **macOS**: Xcode Command Line Tools (`xcode-select --install`).

### Project Architecture
- `cmd/`: Command definitions using **Cobra** (`record`, `transcript`, `config`, `history`, `install`).
- `internal/audio/`: Audio capture (**malgo**), WAV encoding, and long-audio batch splitting.
- `internal/transcribe/`: Pluggable AI speech-to-text providers (**Gemini**, **OpenAI**, **Groq**) and batch/timestamp stitching.
- `internal/ui/`: Terminal UI components using **Bubble Tea** and **Lipgloss**.
- `internal/config/`: JSON-based preference and history management (`~/.echomind/`).

### Build & Test
```bash
git clone https://github.com/yogesh-sirsat/echomind.git
cd echomind
go test -v ./...

# Linux / macOS
go build -o echomind main.go
./echomind install

# Windows
go build -o echomind.exe main.go
.\echomind.exe install
```

### Releases
Releases are automated via `.github/workflows/release.yml` and `.goreleaser.yaml` when pushing a version tag:
```bash
git tag -a v1.1.0 -m "Add AI transcription and Linux support"
git push origin v1.1.0
```
