use clap::{Parser, Subcommand};
use std::fmt::Display;
use std::process::ExitCode;

mod set;
mod status;

use crate::mouse::read_mouse::Mouse;

#[derive(Parser)]
#[command(
    name = "unctrl",
    bin_name = "unctrl",
    version,
    about = "Manange your UNCTRL RAGE Wireless Mouse"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Show current settings of the mouse
    Status,
    /// Change settings
    Set {
        #[command(subcommand)]
        setting: set::Setting,
    },
}

pub fn main() -> ExitCode {
    let cli = Cli::parse();

    match cli.command {
        Command::Status => status::run(),
        Command::Set { setting } => set::run(setting),
    }
}

fn connect() -> Result<Mouse, String> {
    let api = hidapi::HidApi::new().map_err(|e| e.to_string())?;
    crate::mouse::read_mouse::open(&api).map_err(|e| e.to_string())
}

fn fail(e: impl Display) -> ExitCode {
    eprintln!("unctrl: {e}");
    ExitCode::FAILURE
}
