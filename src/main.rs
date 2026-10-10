#[path = "cli/cli.rs"]
mod cli;
mod mouse;

use std::process::ExitCode;

fn main() -> ExitCode {
    cli::main()
}
