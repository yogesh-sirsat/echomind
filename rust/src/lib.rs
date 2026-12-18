//! Rust implementation of EchoMind.
//!
//! The Go implementation remains the behavior reference during migration.

use clap::{Args, Parser, Subcommand};

/// Current Rust implementation version.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

pub mod audio;
pub mod clipboard;
pub mod config;
pub mod live;
pub mod record;
pub mod transcribe;
pub mod ui;

/// EchoMind command line interface.
#[derive(Debug, Parser)]
#[command(name = "echomind", version = VERSION, about = "Terminal-native voice recorder and AI transcriber")]
pub struct Cli {
    #[command(subcommand)]
    pub command: Option<Command>,
}

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Record audio, then choose to save, transcribe, or discard it.
    Record,
    /// Record and transcribe speech, or transcribe an existing audio file.
    Transcript(Box<TranscriptArgs>),
    /// Configure EchoMind preferences.
    Config,
    /// Browse saved recording and transcript history.
    History,
    /// Install EchoMind and its `em` shorthand.
    Install,
}

#[derive(Debug, Args)]
pub struct TranscriptArgs {
    /// Existing audio file to transcribe.
    pub audio_file: Option<String>,
    /// Audio file to transcribe (alternative to positional argument).
    #[arg(short, long)]
    pub file: Option<String>,
    /// Provider override: gemini, openai, or groq.
    #[arg(short, long)]
    pub provider: Option<String>,
    /// Model override.
    #[arg(short, long)]
    pub model: Option<String>,
    /// Custom transcription instructions.
    #[arg(long)]
    pub prompt: Option<String>,
    /// Write transcript to a file.
    #[arg(short, long)]
    pub out: Option<String>,
    /// Print transcript to stdout without opening the review UI.
    #[arg(long)]
    pub plain: bool,
    /// Identify and label speakers.
    #[arg(long)]
    pub diarize: bool,
    /// Include [MM:SS] timestamps.
    #[arg(long)]
    pub timestamps: bool,
    /// Transcription mode: smart or verbatim.
    #[arg(long)]
    pub mode: Option<String>,
    /// Translate speech into the target language.
    #[arg(long)]
    pub translate: Option<String>,
    /// Comma-separated vocabulary hints.
    #[arg(long)]
    pub vocab: Option<String>,
    /// Batch length in minutes (1–15).
    #[arg(long, value_parser = clap::value_parser!(u8).range(1..=15))]
    pub batch_minutes: Option<u8>,
}

#[cfg(test)]
mod tests {
    use super::{Cli, Command};
    use clap::Parser;

    #[test]
    fn parses_existing_file_and_options() {
        let cli = Cli::try_parse_from([
            "echomind",
            "transcript",
            "meeting.wav",
            "--provider",
            "openai",
            "--timestamps",
            "--batch-minutes",
            "5",
        ])
        .expect("valid transcript arguments should parse");

        let Some(Command::Transcript(args)) = cli.command else {
            panic!("expected transcript command");
        };
        assert_eq!(args.audio_file.as_deref(), Some("meeting.wav"));
        assert_eq!(args.provider.as_deref(), Some("openai"));
        assert!(args.timestamps);
        assert_eq!(args.batch_minutes, Some(5));
    }

    #[test]
    fn rejects_batch_lengths_outside_supported_range() {
        assert!(Cli::try_parse_from(["echomind", "transcript", "--batch-minutes", "16"]).is_err());
    }
}
