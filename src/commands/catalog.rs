//! `generative-media-studio list`

use anyhow::Result;
use serde_json::{Value, json};

use crate::audio::ALL_INSTRUMENTS;
use crate::cli::{Catalog, ListArgs};
use crate::registry::{audio, cinema};

struct Row {
    name: String,
    detail: String,
    extra: Value,
}

fn row(name: &str, detail: String, extra: Value) -> Row {
    Row {
        name: name.to_string(),
        detail,
        extra,
    }
}

fn rows(what: Catalog) -> Vec<Row> {
    let a = audio();
    let c = cinema();
    match what {
        Catalog::Feelings => a
            .feelings
            .iter()
            .map(|(k, v)| {
                row(
                    k,
                    format!("[{}] {}", v.scale, v.description),
                    json!({"scale": v.scale, "bpm_range": v.bpm_range, "description": v.description}),
                )
            })
            .collect(),
        Catalog::Themes => a
            .themes
            .iter()
            .map(|(k, v)| {
                row(
                    k,
                    format!("({}) {}", v.parts.join(", "), v.description),
                    json!({"parts": v.parts, "synth_mode": v.synth_mode, "description": v.description}),
                )
            })
            .collect(),
        Catalog::Regions => a
            .regions
            .iter()
            .map(|(k, v)| {
                row(
                    k,
                    v.description.clone(),
                    json!({"description": v.description, "scale_override": v.scale_override}),
                )
            })
            .collect(),
        Catalog::Scales => a
            .scales
            .iter()
            .map(|(k, v)| row(k, format!("{} notes: {v:?}", v.len()), json!({"intervals": v})))
            .collect(),
        Catalog::Grooves => a.grooves.keys().map(|k| row(k, String::new(), json!({}))).collect(),
        Catalog::Qualities => a
            .qualities
            .iter()
            .map(|(k, v)| {
                row(
                    k,
                    format!("{} Hz / {}-bit", v.sr, v.bits),
                    json!({"sample_rate": v.sr, "bits": v.bits, "sample_width": v.sampwidth}),
                )
            })
            .collect(),
        Catalog::Instruments => ALL_INSTRUMENTS
            .iter()
            .map(|i| row(i.name(), i.articulation().into(), json!({"description": i.articulation()})))
            .collect(),
        Catalog::Formats => c
            .formats
            .iter()
            .map(|(k, v)| {
                row(
                    k,
                    v.description.clone(),
                    json!({"acts": v.acts, "default_beats": v.default_beats, "episodes": v.episodes, "forks": v.branch_points}),
                )
            })
            .collect(),
        Catalog::Genres => c
            .genres
            .iter()
            .map(|(k, v)| {
                row(
                    k,
                    v.description.clone(),
                    json!({"palette": v.palette, "factions": v.factions, "locations": v.locations}),
                )
            })
            .collect(),
        Catalog::Tones => c
            .tones
            .iter()
            .map(|(k, v)| {
                row(
                    k,
                    format!(
                        "tension {:.2} -> {:.2} -> {:.2}",
                        v.tension_curve[0], v.tension_curve[1], v.tension_curve[2]
                    ),
                    json!({"tension_curve": v.tension_curve, "cut_rate": v.cut_rate}),
                )
            })
            .collect(),
        Catalog::Palettes => c
            .palettes
            .iter()
            .map(|(k, v)| {
                row(
                    k,
                    format!("accent #{:02x}{:02x}{:02x}", v.accent[0], v.accent[1], v.accent[2]),
                    json!({"accent": v.accent, "rim": v.rim}),
                )
            })
            .collect(),
        Catalog::VideoQualities => c
            .qualities
            .iter()
            .map(|(k, v)| {
                row(
                    k,
                    format!("{}x{} @ {} FPS", v.width, v.height, v.fps),
                    json!({"width": v.width, "height": v.height, "fps": v.fps}),
                )
            })
            .collect(),
    }
}

pub fn run(args: ListArgs) -> Result<()> {
    let needle = args.filter.as_deref().map(str::to_lowercase);
    let rows: Vec<Row> = rows(args.what)
        .into_iter()
        .filter(|r| {
            needle.as_ref().is_none_or(|n| {
                r.name.to_lowercase().contains(n) || r.detail.to_lowercase().contains(n)
            })
        })
        .collect();

    if args.json {
        let items: Vec<Value> = rows
            .iter()
            .map(|r| {
                let mut value = json!({"name": r.name});
                if let (Some(map), Some(extra)) = (value.as_object_mut(), r.extra.as_object()) {
                    map.extend(extra.clone());
                }
                value
            })
            .collect();
        println!("{}", serde_json::to_string_pretty(&items)?);
        return Ok(());
    }

    let width = rows.iter().map(|r| r.name.len()).max().unwrap_or(0);
    for row in &rows {
        if row.detail.is_empty() {
            println!("{}", row.name);
        } else {
            println!("{:<width$}  {}", row.name, row.detail);
        }
    }
    eprintln!("{} entries", rows.len());
    Ok(())
}
