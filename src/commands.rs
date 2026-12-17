//! Command implementations for the non-interactive CLI.

mod audio;
mod catalog;
mod cinema;
mod show;
mod studio;

use std::io::{IsTerminal, Write};

use anyhow::Result;
use clap::CommandFactory;

use crate::cli::{Cli, Command};
use crate::{names, tui};

/// Runs the parsed command line.
pub fn run(cli: Cli) -> Result<()> {
    match cli.command {
        None => {
            if std::io::stdout().is_terminal() && std::io::stdin().is_terminal() {
                tui::run(tui::Tab::Studio)
            } else {
                Cli::command().print_help()?;
                println!();
                Ok(())
            }
        }
        Some(Command::Tui(args)) => tui::run(args.tab.into()),
        Some(Command::Audio(args)) => audio::run(args),
        Some(Command::Cinema(args)) => cinema::run(args),
        Some(Command::Show(args)) => show::run(args),
        Some(Command::Studio(args)) => studio::run(args),
        Some(Command::List(args)) => catalog::run(args),
        Some(Command::Completions { shell }) => {
            clap_complete::generate(
                shell,
                &mut Cli::command(),
                "generative-media-studio",
                &mut std::io::stdout(),
            );
            Ok(())
        }
    }
}

/// Resolves a user-supplied name against a registry table.
fn resolve_name<'a>(
    kind: &str,
    input: &str,
    known: impl Iterator<Item = &'a String>,
) -> Result<String> {
    let known: Vec<&str> = known.map(String::as_str).collect();
    names::resolve(kind, input, &known).map_err(anyhow::Error::msg)
}

/// A `(done, total)` progress printer for long renders, or `None` when
/// stderr is not a terminal.
fn progress_printer(label: &'static str) -> Option<impl Fn(usize, usize)> {
    std::io::stderr()
        .is_terminal()
        .then_some(move |done: usize, total: usize| {
            let mut err = std::io::stderr().lock();
            let _ = write!(err, "\r  {label} {done}/{total}  ");
            if done >= total {
                let _ = write!(err, "\r{:width$}\r", "", width = label.len() + 24);
            }
            let _ = err.flush();
        })
}
