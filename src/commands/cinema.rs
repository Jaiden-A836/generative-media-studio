//! `generative-media-studio cinema`

use std::collections::HashMap;
use std::fs;

use anyhow::{Context, Result};

use super::{progress_printer, resolve_name};
use crate::cinema::export::{self, ExportOptions, Format, screenplay};
use crate::cinema::narrative::ContinuityState;
use crate::cinema::story::{StoryEngine, StoryParams};
use crate::cli::CinemaArgs;
use crate::registry::cinema;
use crate::rng::{Rand, fresh_seed};

pub fn run(args: CinemaArgs) -> Result<()> {
    let reg = cinema();
    let seed = args.seed.unwrap_or_else(fresh_seed);
    let mut rng = Rand::new(seed);

    let pick = |given: &Option<String>,
                kind: &str,
                table: Vec<&String>,
                rng: &mut Rand|
     -> Result<String> {
        match given {
            Some(name) => resolve_name(kind, name, table.into_iter()),
            None => Ok((*rng.pick(&table)).clone()),
        }
    };
    let format = pick(&args.mode, "format", reg.formats.keys().collect(), &mut rng)?;
    let mut genre = pick(&args.genre, "genre", reg.genres.keys().collect(), &mut rng)?;
    let mut tone = pick(&args.tone, "tone", reg.tones.keys().collect(), &mut rng)?;
    let quality = resolve_name("quality", &args.quality, reg.qualities.keys())?;
    let video_format: Format = args.format.parse()?;

    let continuity = match &args.load_continuity {
        Some(path) => {
            let raw = fs::read_to_string(path)
                .with_context(|| format!("cannot read {}", path.display()))?;
            let state = ContinuityState::from_json(&raw)
                .with_context(|| format!("{} is not a valid continuity file", path.display()))?;
            genre = state.genre.clone();
            tone = state.tone.clone();
            Some(state)
        }
        None => None,
    };

    let story = StoryEngine::new().generate(
        &StoryParams {
            format: format.clone(),
            genre: genre.clone(),
            tone: tone.clone(),
            beats: args.beats,
            seed,
            episodes: args.episodes,
            policy: args.branch_policy,
            overrides: args.choices.iter().cloned().collect::<HashMap<_, _>>(),
        },
        continuity,
    )?;

    if let Some(path) = &args.save_continuity {
        fs::write(path, story.continuity.to_json()?)
            .with_context(|| format!("cannot write {}", path.display()))?;
    }

    println!("=== STUDIO CINEMA ===");
    println!(
        "  SERIES   : {}  |  EPISODES: {}  |  SEED: {seed}",
        story.series_title.to_uppercase(),
        story.episodes.len()
    );
    println!(
        "  FORMAT   : {}  |  GENRE: {}  |  TONE: {}",
        format.to_uppercase(),
        genre.to_uppercase(),
        tone.to_uppercase()
    );
    let cast: Vec<String> = story
        .cast()
        .iter()
        .map(|c| format!("{} ({})", c.name, c.archetype))
        .collect();
    println!("  CAST     : {}", cast.join(", "));
    for ep in &story.episodes {
        println!("  -> {}", ep.summary);
        for node in &ep.choices {
            println!(
                "     fork {}: {}",
                node.node_id,
                node.chosen().stance.name()
            );
        }
    }
    if args.print_script {
        println!("\n{}", screenplay(&story));
    }

    let progress = progress_printer("rendering");
    let report = export::export(
        &story,
        &ExportOptions {
            path: &args.out,
            format: video_format,
            quality: &quality,
            overlays: !args.no_overlays,
            audio: None,
            progress: progress.as_ref().map(|p| p as &dyn Fn(usize, usize)),
        },
    )?;
    if let Some(note) = &report.note {
        eprintln!("note: {note}");
    }
    if video_format.is_visual() {
        println!(
            "Exported {} frames @ {} FPS -> {}",
            report.frames,
            report.fps,
            report.path.display()
        );
    } else {
        println!("Exported -> {}", report.path.display());
    }
    Ok(())
}
