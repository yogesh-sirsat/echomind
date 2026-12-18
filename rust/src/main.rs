use clap::Parser;
use std::process::ExitCode;

fn main() -> ExitCode {
    let cli = echomind::Cli::parse();
    match cli.command {
        None => {
            println!("EchoMind Rust {} — migration scaffold", echomind::VERSION);
            ExitCode::SUCCESS
        }
        Some(command) => {
            eprintln!("Command {command:?} is not implemented in the Rust migration yet.");
            ExitCode::from(2)
        }
    }
}
