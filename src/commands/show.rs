//! `generative-media-studio show`

use anyhow::Result;

use super::progress_printer;
use crate::cli::ShowArgs;
use crate::rng::fresh_seed;
use crate::show::export::{self, Options, Production};
use crate::show::script::{ShowParams, generate, resolve_format};

pub fn run(args: ShowArgs) -> Result<()> {
    let format = match &args.style {
        Some(name) => Some(resolve_format(name)?.to_string()),
        None => None,
    };
    let output: export::Output = args.format.parse()?;
    export::quality_profile(&args.quality)?;
    let show = generate(&ShowParams {
        format,
        seed: args.seed.unwrap_or_else(fresh_seed),
        episode: args.episode,
        length: args.length.parse()?,
    })?;
    let production = Production::new(show)?;
    if args.print_script {
        print!("{}", production.screenplay());
        return Ok(());
    }
    let progress = progress_printer("rendering");
    let report = export::export(
        &production,
        &Options {
            output,
            path: &args.out,
            quality: &args.quality,
            subtitles: !args.no_subtitles,
            progress: progress
                .as_ref()
                .map(|p| p as &(dyn Fn(usize, usize) + Sync)),
        },
    )?;
    println!(
        "{} — {} · seed {} · {:.0}s",
        production.show.title, production.show.format_name, production.show.seed, report.seconds
    );
    println!("wrote {}", report.path.display());
    if let Some(note) = report.note {
        println!("note: {note}");
    }
    Ok(())
}
