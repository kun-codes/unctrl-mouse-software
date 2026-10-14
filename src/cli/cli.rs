use clap::{Parser, Subcommand};
use std::fmt::Display;
use std::process::ExitCode;
use std::sync::{Arc, Mutex};

mod set;
mod status;

use crate::mouse::session::{self, SharedMouse};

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

    let mouse: SharedMouse = Arc::new(Mutex::new(session::Slots::default()));

    match cli.command {
        Command::Status => status::run(&mouse),
        Command::Set { setting } => set::run(&mouse, setting),
    }
}

fn fail(e: impl Display) -> ExitCode {
    eprintln!("unctrl: {e}");
    ExitCode::FAILURE
}
