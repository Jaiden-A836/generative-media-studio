//! `generative-media-studio studio`

use std::collections::HashMap;
use std::fs;

use anyhow::{Context, Result, bail};

use super::{progress_printer, resolve_name};
use crate::audio::parse_instruments;
use crate::cinema::export::screenplay;
use crate::cinema::narrative::ContinuityState;
use crate::cinema::story::StoryParams;
use crate::cli::{Emit, StudioArgs};
use crate::registry::{audio, cinema};
use crate::rng::{Rand, fresh_seed};
use crate::studio::production::load_manifest;
use crate::studio::{Outputs, Production, ProductionParams, compose_production};

fn params_from_args(args: &StudioArgs) -> Result<ProductionParams> {
    let reg = cinema();
    let areg = audio();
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
    let optional =
        |given: &Option<String>, kind: &str, table: Vec<&String>| -> Result<Option<String>> {
            given
                .as_ref()
                .map(|n| resolve_name(kind, n, table.into_iter()))
                .transpose()
        };

    if !(0.0..=2.0).contains(&args.volume) {
        bail!("volume must be between 0.0 and 2.0, got {}", args.volume);
    }
    let instruments = args
        .instruments
        .as_deref()
        .map(parse_instruments)
        .transpose()
        .map_err(anyhow::Error::msg)?
        .map(|list| list.iter().map(|i| i.name().to_string()).collect());

    Ok(ProductionParams {
        story: StoryParams {
            format: pick(&args.mode, "format", reg.formats.keys().collect(), &mut rng)?,
            genre: pick(&args.genre, "genre", reg.genres.keys().collect(), &mut rng)?,
            tone: pick(&args.tone, "tone", reg.tones.keys().collect(), &mut rng)?,
            beats: args.beats,
            seed,
            episodes: args.episodes,
            policy: args.branch_policy,
            overrides: args.choices.iter().cloned().collect::<HashMap<_, _>>(),
        },
        feeling: optional(&args.feeling, "feeling", areg.feelings.keys().collect())?,
        theme: optional(&args.theme, "theme", areg.themes.keys().collect())?,
        region: optional(&args.region, "region", areg.regions.keys().collect())?,
        instruments,
        bpm: args.bpm,
        audio_quality: resolve_name("audio quality", &args.audio_quality, areg.qualities.keys())?,
        video_quality: resolve_name("video quality", &args.quality, reg.qualities.keys())?,
        volume: args.volume,
        overlays: !args.no_overlays,
    })
}

pub fn run(args: StudioArgs) -> Result<()> {
    let params = match &args.replay {
        Some(path) => load_manifest(path)?,
        None => params_from_args(&args)?,
    };
    Production::validate(&params)?;

    let continuity =
        match &args.load_continuity {
            Some(path) => {
                let raw = fs::read_to_string(path)
                    .with_context(|| format!("cannot read {}", path.display()))?;
                Some(ContinuityState::from_json(&raw).with_context(|| {
                    format!("{} is not a valid continuity file", path.display())
                })?)
            }
            None => None,
        };

    let production = compose_production(&params, continuity)?;
    let story = &production.story;
    if let Some(path) = &args.save_continuity {
        fs::write(path, story.continuity.to_json()?)
            .with_context(|| format!("cannot write {}", path.display()))?;
    }

    println!("=== STUDIO STUDIO ===");
    println!(
        "  SERIES   : {}  |  EPISODES: {}  |  SHOTS: {}  |  RUNTIME: {:.1}s  |  SEED: {}",
        story.series_title.to_uppercase(),
        story.episodes.len(),
        story.beat_count(),
        story.duration_sec(),
        story.seed
    );
    println!(
        "  STORY    : {}  |  GENRE: {}  |  TONE: {}",
        story.format.to_uppercase(),
        story.genre.to_uppercase(),
        story.tone.to_uppercase()
    );
    println!(
        "  SCORE    : {}  |  {}  |  {:.0} BPM  |  ARC: {}",
        production.score.scale_name.to_uppercase(),
        production.score.groove_name.to_uppercase(),
        production.score.bpm,
        production.score.arc_summary()
    );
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
        println!("\n{}", screenplay(story));
    }

    let has = |e: Emit| args.emit.contains(&e);
    let outputs = Outputs {
        video: has(Emit::Video),
        audio: has(Emit::Audio),
        script: has(Emit::Script),
        manifest: has(Emit::Manifest),
        stems: has(Emit::Stems),
    };
    let progress = progress_printer("rendering");
    let summary = production.export(
        &args.out,
        outputs,
        progress.as_ref().map(|p| p as &dyn Fn(usize, usize)),
    )?;
    for note in &summary.notes {
        eprintln!("note: {note}");
    }
    for file in &summary.files {
        println!("Wrote {}", file.display());
    }
    Ok(())
}
