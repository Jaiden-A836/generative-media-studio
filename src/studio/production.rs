//! Composes a story and its score together and exports them as a set.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use super::mapping::{cues_for, direction_for};
use crate::audio::export::export_audio;
use crate::audio::mastering::mix_stems;
use crate::audio::render::{ComposeParams, Rendered, render_composition};
use crate::audio::{Instrument, Stereo};
use crate::cinema::export::{self as cinema_export, AudioTrack, ExportOptions, Format};
use crate::cinema::narrative::ContinuityState;
use crate::cinema::story::{Story, StoryEngine, StoryParams};
use crate::registry::audio as audio_registry;

/// Everything that determines a production. Saved next to the outputs so a
/// production can be reproduced exactly.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProductionParams {
    pub story: StoryParams,
    /// Overrides for the direction derived from the story.
    pub feeling: Option<String>,
    pub theme: Option<String>,
    pub region: Option<String>,
    pub instruments: Option<Vec<String>>,
    pub bpm: Option<f64>,
    pub audio_quality: String,
    pub video_quality: String,
    pub volume: f64,
    /// Draw the HUD, fork badges and subtitles on the picture.
    pub overlays: bool,
}

impl Default for ProductionParams {
    fn default() -> Self {
        Self {
            story: StoryParams::default(),
            feeling: None,
            theme: None,
            region: None,
            instruments: None,
            bpm: None,
            audio_quality: "studio".into(),
            video_quality: "standard".into(),
            volume: 1.0,
            overlays: true,
        }
    }
}

/// A generated story with its mastered score.
pub struct Production {
    pub params: ProductionParams,
    pub story: Story,
    pub score: Rendered,
    pub master: Stereo,
}

/// Which files to write.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Outputs {
    pub video: bool,
    pub audio: bool,
    pub script: bool,
    pub manifest: bool,
    pub stems: bool,
}

impl Default for Outputs {
    fn default() -> Self {
        Self {
            video: true,
            audio: true,
            script: true,
            manifest: true,
            stems: false,
        }
    }
}

/// Files written by [`Production::export`].
#[derive(Debug, Default)]
pub struct ExportSummary {
    pub files: Vec<PathBuf>,
    pub notes: Vec<String>,
}

/// Generates the story, derives the score direction and renders the music.
pub fn compose_production(
    params: &ProductionParams,
    continuity: Option<ContinuityState>,
) -> Result<Production> {
    let story = StoryEngine::new()
        .generate(&params.story, continuity)
        .context("story generation failed")?;
    let direction = direction_for(&story.genre, &story.tone);
    let instruments = match &params.instruments {
        Some(names) => Some(
            names
                .iter()
                .map(|n| n.parse::<Instrument>())
                .collect::<Result<Vec<_>, _>>()
                .map_err(anyhow::Error::msg)?,
        ),
        None => None,
    };
    let compose = ComposeParams {
        feeling: params
            .feeling
            .clone()
            .unwrap_or_else(|| direction.feeling.to_string()),
        theme: params
            .theme
            .clone()
            .unwrap_or_else(|| direction.theme.to_string()),
        region: params
            .region
            .clone()
            .unwrap_or_else(|| direction.region.to_string()),
        duration_sec: story.duration_sec(),
        bpm: params.bpm,
        quality: params.audio_quality.clone(),
        instruments,
        seed: params.story.seed,
        full_random: false,
        cues: cues_for(&story),
    };
    let score = render_composition(&compose).context("score composition failed")?;
    let master = mix_stems(&score.stems, &HashSet::new(), params.volume);
    Ok(Production {
        params: params.clone(),
        story,
        score,
        master,
    })
}

impl Production {
    /// Writes the requested files next to `base` (extension is replaced).
    pub fn export(
        &self,
        base: &Path,
        outputs: Outputs,
        progress: Option<&dyn Fn(usize, usize)>,
    ) -> Result<ExportSummary> {
        let mut summary = ExportSummary::default();
        let sr = self.score.sample_rate;
        let width = self.score.sampwidth;

        if outputs.audio {
            let exported = export_audio(base, &self.master, sr, "wav", width)?;
            summary.files.push(exported.path);
            if outputs.stems {
                let stem_base = base.to_path_buf();
                for (inst, stem) in &self.score.stems {
                    if stem.peak() > 0.001 {
                        let name = format!(
                            "{}_{inst}",
                            stem_base
                                .file_stem()
                                .and_then(|s| s.to_str())
                                .unwrap_or("stem")
                        );
                        let path = stem_base.with_file_name(name);
                        summary
                            .files
                            .push(export_audio(&path, stem, sr, "wav", width)?.path);
                    }
                }
            }
        }
        if outputs.script {
            let report = cinema_export::export(
                &self.story,
                &ExportOptions {
                    path: base,
                    format: Format::Markdown,
                    quality: &self.params.video_quality,
                    overlays: false,
                    audio: None,
                    progress: None,
                },
            )?;
            summary.files.push(report.path);
        }
        if outputs.video {
            let report = cinema_export::export(
                &self.story,
                &ExportOptions {
                    path: base,
                    format: Format::Mp4,
                    quality: &self.params.video_quality,
                    overlays: self.params.overlays,
                    audio: Some(AudioTrack {
                        audio: &self.master,
                        sample_rate: sr,
                        sampwidth: width,
                    }),
                    progress,
                },
            )?;
            if let Some(note) = report.note {
                summary.notes.push(note);
            }
            summary.files.push(report.path);
        }
        if outputs.manifest {
            let path = manifest_path(base);
            if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
                std::fs::create_dir_all(dir)
                    .with_context(|| format!("cannot create {}", dir.display()))?;
            }
            let manifest = Manifest {
                vespera: env!("CARGO_PKG_VERSION").to_string(),
                params: self.params.clone(),
                summary: Summary {
                    series_title: self.story.series_title.clone(),
                    episodes: self.story.episodes.len(),
                    shots: self.story.beat_count(),
                    duration_sec: round2(self.story.duration_sec()),
                    feeling: self.resolved_feeling(),
                    scale: self.score.scale_name.clone(),
                    groove: self.score.groove_name.clone(),
                    bpm: self.score.bpm,
                },
            };
            std::fs::write(&path, serde_json::to_string_pretty(&manifest)?)
                .with_context(|| format!("cannot write {}", path.display()))?;
            summary.files.push(path);
        }
        Ok(summary)
    }

    fn resolved_feeling(&self) -> String {
        self.params.feeling.clone().unwrap_or_else(|| {
            direction_for(&self.story.genre, &self.story.tone)
                .feeling
                .to_string()
        })
    }

    /// Checks names against the registry before spending time rendering.
    pub fn validate(params: &ProductionParams) -> Result<()> {
        let reg = audio_registry();
        for (kind, value, known) in [
            (
                "feeling",
                &params.feeling,
                reg.feelings
                    .contains_key(params.feeling.as_deref().unwrap_or("")),
            ),
            (
                "theme",
                &params.theme,
                reg.themes
                    .contains_key(params.theme.as_deref().unwrap_or("")),
            ),
            (
                "region",
                &params.region,
                reg.regions
                    .contains_key(params.region.as_deref().unwrap_or("")),
            ),
        ] {
            if let Some(name) = value
                && !known
            {
                anyhow::bail!("unknown {kind} '{name}'");
            }
        }
        Ok(())
    }
}

/// Path of the manifest that belongs to `base`.
pub fn manifest_path(base: &Path) -> PathBuf {
    let stem = base
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("production");
    base.with_file_name(format!("{stem}.vespera.json"))
}

fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

#[derive(Serialize)]
struct Summary {
    series_title: String,
    episodes: usize,
    shots: usize,
    duration_sec: f64,
    feeling: String,
    scale: String,
    groove: String,
    bpm: f64,
}

#[derive(Serialize)]
struct Manifest {
    vespera: String,
    params: ProductionParams,
    summary: Summary,
}

/// Minimal view used when loading a manifest back.
#[derive(Deserialize)]
struct ManifestIn {
    params: ProductionParams,
}

/// Reads production parameters from a manifest written by [`Production::export`].
pub fn load_manifest(path: &Path) -> Result<ProductionParams> {
    let raw =
        std::fs::read_to_string(path).with_context(|| format!("cannot read {}", path.display()))?;
    let manifest: ManifestIn = serde_json::from_str(&raw)
        .with_context(|| format!("{} is not a vespera manifest", path.display()))?;
    Ok(manifest.params)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn quick() -> ProductionParams {
        ProductionParams {
            story: StoryParams {
                format: "scene".into(),
                genre: "thriller".into(),
                tone: "relentless".into(),
                beats: Some(5),
                seed: 12,
                ..StoryParams::default()
            },
            audio_quality: "arcade".into(),
            video_quality: "draft".into(),
            ..ProductionParams::default()
        }
    }

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("vespera_prod_{}_{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn score_covers_the_story() {
        let p = compose_production(&quick(), None).expect("production");
        assert!(p.score.duration_sec() >= p.story.duration_sec());
        assert!(p.master.peak() > 0.05);
        assert_eq!(p.master.len(), p.score.stems[0].1.len());
    }

    #[test]
    fn same_params_same_production() {
        let a = compose_production(&quick(), None).expect("a");
        let b = compose_production(&quick(), None).expect("b");
        assert_eq!(a.master.left, b.master.left);
    }

    #[test]
    fn exports_all_artifacts_and_replays_from_manifest() {
        let dir = scratch("export");
        let p = compose_production(&quick(), None).expect("production");
        let base = dir.join("film");
        let summary = p.export(&base, Outputs::default(), None).expect("export");
        let names: Vec<String> = summary
            .files
            .iter()
            .filter_map(|f| f.file_name().and_then(|n| n.to_str()).map(str::to_string))
            .collect();
        for expected in ["film.wav", "film.md", "film.vespera.json"] {
            assert!(
                names.iter().any(|n| n == expected),
                "{expected} missing from {names:?}"
            );
        }
        assert!(names.iter().any(|n| n == "film.mp4" || n == "film.gif"));
        assert!(summary.files.iter().all(|f| f.exists()));

        let loaded = load_manifest(&manifest_path(&base)).expect("manifest");
        assert_eq!(loaded, quick());
        let replay = compose_production(&loaded, None).expect("replay");
        assert_eq!(replay.master.left, p.master.left);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn overrides_are_validated() {
        let mut params = quick();
        params.feeling = Some("not_a_feeling".into());
        assert!(Production::validate(&params).is_err());
        params.feeling = Some("heroic".into());
        assert!(Production::validate(&params).is_ok());
    }
}
