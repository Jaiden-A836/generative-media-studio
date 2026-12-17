use std::process::ExitCode;

use clap::Parser;
use vespera::cli::Cli;

fn main() -> ExitCode {
    match vespera::commands::run(Cli::parse()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("error: {err:#}");
            ExitCode::FAILURE
        }
    }
}
