use std::process::ExitCode;

use clap::Parser;
use generative_media_studio::cli::Cli;

fn main() -> ExitCode {
    match generative_media_studio::commands::run(Cli::parse()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("error: {err:#}");
            ExitCode::FAILURE
        }
    }
}
