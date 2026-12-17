//! `generative-media-studio audio`

use std::collections::HashSet;
use std::time::Duration;

use anyhow::{Context, Result, bail};

use super::resolve_name;
use crate::audio::export::export_audio;
use crate::audio::mastering::mix_stems;
use crate::audio::playback::Player;
use crate::audio::render::{ComposeParams, render_composition};
use crate::audio::{ALL_INSTRUMENTS, parse_instruments};
use crate::cli::AudioArgs;
use crate::registry::audio;
use crate::rng::{Rand, fresh_seed};

pub fn run(args: AudioArgs) -> Result<()> {
    let reg = audio();
    let seed = args.seed.unwrap_or_else(fresh_seed);
    let mut rng = Rand::new(seed);

    let pick = |given: &Option<String>,
                kind: &str,
                table: Vec<&String>,
                rng: &mut Rand,
                randomize: bool|
     -> Result<String> {
        match given {
            Some(name) if !randomize => resolve_name(kind, name, table.into_iter()),
            _ => Ok((*rng.pick(&table)).clone()),
        }
    };
    let feeling = pick(
        &args.feeling,
        "feeling",
        reg.feelings.keys().collect(),
        &mut rng,
        args.rand,
    )?;
    let theme = pick(
        &args.theme,
        "theme",
        reg.themes.keys().collect(),
        &mut rng,
        args.rand,
    )?;
    let region = pick(
        &args.region,
        "region",
        reg.regions.keys().collect(),
        &mut rng,
        args.rand,
    )?;
    let quality = resolve_name("quality", &args.quality, reg.qualities.keys())?;

    let instruments = if let Some(list) = &args.instruments {
        Some(parse_instruments(list).map_err(anyhow::Error::msg)?)
    } else if args.rand || args.theme.is_none() {
        let count = rng.int(4, 8) as usize;
        Some(rng.sample(&ALL_INSTRUMENTS, count))
    } else {
        None
    };
    let full_random =
        args.rand || (args.feeling.is_none() && args.theme.is_none() && args.region.is_none());

    if !(0.0..=2.0).contains(&args.volume) {
        bail!("volume must be between 0.0 and 2.0, got {}", args.volume);
    }

    let rendered = render_composition(&ComposeParams {
        feeling: feeling.clone(),
        theme: theme.clone(),
        region: region.clone(),
        duration_sec: args.duration,
        bpm: args.bpm,
        quality: quality.clone(),
        instruments,
        seed,
        full_random,
        cues: Default::default(),
    })?;

    let q = &reg.qualities[&quality];
    println!("=== STUDIO AUDIO ===");
    println!(
        "  FEELING: {}  |  THEME: {}  |  REGION: {}",
        feeling.to_uppercase(),
        theme.to_uppercase(),
        region.to_uppercase()
    );
    println!(
        "  SCALE: {}  |  GROOVE: {}  |  TEMPO: {:.0} BPM",
        rendered.scale_name.to_uppercase(),
        rendered.groove_name.to_uppercase(),
        rendered.bpm
    );
    println!(
        "  QUALITY: {} ({} Hz / {}-bit)  |  ARC: {}  |  SEED: {seed}",
        quality.to_uppercase(),
        rendered.sample_rate,
        q.bits,
        rendered.arc_summary()
    );

    println!(
        "  TITLE: {}  |  VOCALS: {}",
        rendered.title.to_uppercase(),
        rendered.vocal_style.to_uppercase()
    );
    let sounds: Vec<String> = rendered
        .sounds
        .iter()
        .map(|(role, sound)| format!("{role}={sound}"))
        .collect();
    println!("  SOUNDS: {}", sounds.join(", "));
    if args.lyrics {
        println!("\n  LYRICS");
        let mut section = None;
        for line in &rendered.lyrics {
            if section != Some(line.section) {
                println!("  [{}]", line.section.label());
                section = Some(line.section);
            }
            println!("    {}", line.text);
        }
        println!();
    }

    for (instrument, stem) in &rendered.stems {
        let peak = stem.peak();
        if peak > 0.001 {
            println!(
                "  [PART] {:<11} | Peak: {peak:.2}",
                instrument.name().to_uppercase()
            );
            if !args.no_export && args.stems {
                let stem_path = args.out.with_file_name(format!(
                    "{}_{}",
                    args.out
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .unwrap_or("stem"),
                    instrument
                ));
                export_audio(
                    &stem_path,
                    stem,
                    rendered.sample_rate,
                    &args.format,
                    rendered.sampwidth,
                )
                .with_context(|| format!("exporting {instrument} stem"))?;
            }
        }
    }

    let master = mix_stems(&rendered.stems, &HashSet::new(), args.volume);
    let seconds = master.len() as f64 / f64::from(rendered.sample_rate);

    if args.no_export {
        println!(
            "\nRendered in memory ({seconds:.2}s); nothing written. Re-run with `-s {seed}` and without --no-export to save.\n"
        );
    } else {
        let exported = export_audio(
            &args.out,
            &master,
            rendered.sample_rate,
            &args.format,
            rendered.sampwidth,
        )
        .context("exporting master")?;
        if let Some(note) = &exported.fallback_note {
            eprintln!("note: {note}");
        }
        println!(
            "\nExported master -> {} ({seconds:.2}s)\n",
            exported.path.display()
        );
    }

    if args.play {
        let mut player = Player::start(&master, rendered.sample_rate, rendered.sampwidth)
            .context("starting playback")?;
        while player.is_playing() {
            std::thread::sleep(Duration::from_millis(100));
        }
    }
    Ok(())
}
