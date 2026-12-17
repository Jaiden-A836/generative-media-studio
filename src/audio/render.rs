//! End-to-end rendering of a composition into finished stems.

use std::thread;

use thiserror::Error;

use super::composer::{Bar, Composer};
use super::instruments::{BarContext, StemBus, perform_bar};
use super::mastering::finish_stem;
use super::{ALL_INSTRUMENTS, Instrument, Stereo};
use crate::registry::audio;
use crate::rng::Rand;

/// Reasons a composition cannot be started.
#[derive(Debug, Error)]
pub enum ComposeError {
    #[error("unknown {kind} '{name}'")]
    UnknownName { kind: &'static str, name: String },
    #[error("duration must be positive, got {0}")]
    BadDuration(f64),
    #[error("tempo must be between 20 and 400 BPM, got {0}")]
    BadTempo(f64),
}

/// Optional external shaping of a score, used when music follows a story.
#[derive(Debug, Clone, Default)]
pub struct ScoreCues {
    /// `(time in seconds, intensity 0..1)` points, linearly interpolated.
    pub intensity: Vec<(f64, f64)>,
    /// Times (seconds) that should land on an impact.
    pub accents: Vec<f64>,
}

impl ScoreCues {
    /// Intensity at `time`, or `None` when no curve was supplied.
    pub fn intensity_at(&self, time: f64) -> Option<f64> {
        let points = &self.intensity;
        let (first, last) = (points.first()?, points.last()?);
        if time <= first.0 {
            return Some(first.1);
        }
        if time >= last.0 {
            return Some(last.1);
        }
        let upper = points.iter().position(|p| p.0 >= time)?;
        let (a, b) = (points[upper - 1], points[upper]);
        let span = (b.0 - a.0).max(1e-9);
        Some(a.1 + (b.1 - a.1) * (time - a.0) / span)
    }
}

/// Everything that determines a composition.
#[derive(Debug, Clone)]
pub struct ComposeParams {
    pub feeling: String,
    pub theme: String,
    pub region: String,
    pub duration_sec: f64,
    pub bpm: Option<f64>,
    pub quality: String,
    pub instruments: Option<Vec<Instrument>>,
    pub seed: u64,
    pub full_random: bool,
    pub cues: ScoreCues,
}

impl Default for ComposeParams {
    fn default() -> Self {
        Self {
            feeling: "heroic".into(),
            theme: "cinematic".into(),
            region: "global".into(),
            duration_sec: 24.0,
            bpm: None,
            quality: "ultra".into(),
            instruments: None,
            seed: 1,
            full_random: false,
            cues: ScoreCues::default(),
        }
    }
}

/// A finished composition: stems plus what the composer decided.
#[derive(Debug, Clone)]
pub struct Rendered {
    pub stems: Vec<(Instrument, Stereo)>,
    pub arrangement: Vec<Bar>,
    pub scale_name: String,
    pub groove_name: String,
    pub sample_rate: u32,
    pub sampwidth: u32,
    pub bpm: f64,
    pub quality: String,
    pub seed: u64,
    pub bar_seconds: f64,
}

impl Rendered {
    /// Length in seconds.
    pub fn duration_sec(&self) -> f64 {
        self.stems
            .first()
            .map_or(0.0, |(_, s)| s.len() as f64 / f64::from(self.sample_rate))
    }

    /// Distinct section labels in order, such as `INTRO -> VERSE -> CLIMAX`.
    pub fn arc_summary(&self) -> String {
        let mut labels: Vec<&str> = Vec::new();
        for bar in &self.arrangement {
            let label = bar.section.label();
            if !labels.contains(&label) {
                labels.push(label);
            }
        }
        labels.join(" -> ")
    }

    /// Looks up a stem by instrument.
    pub fn stem(&self, instrument: Instrument) -> Option<&Stereo> {
        self.stems
            .iter()
            .find(|(i, _)| *i == instrument)
            .map(|(_, s)| s)
    }
}

/// Renders all six stems in memory without writing files.
pub fn render_composition(params: &ComposeParams) -> Result<Rendered, ComposeError> {
    let reg = audio();
    let lookup = |kind: &'static str, name: &str| ComposeError::UnknownName {
        kind,
        name: name.to_string(),
    };
    let feeling = reg
        .feelings
        .get(&params.feeling)
        .ok_or_else(|| lookup("feeling", &params.feeling))?;
    let theme = reg
        .themes
        .get(&params.theme)
        .ok_or_else(|| lookup("theme", &params.theme))?;
    let region = reg
        .regions
        .get(&params.region)
        .ok_or_else(|| lookup("region", &params.region))?;
    let quality = reg
        .qualities
        .get(&params.quality)
        .ok_or_else(|| lookup("quality", &params.quality))?;
    if params.duration_sec.is_nan() || params.duration_sec <= 0.0 {
        return Err(ComposeError::BadDuration(params.duration_sec));
    }
    if let Some(bpm) = params.bpm
        && !(20.0..=400.0).contains(&bpm)
    {
        return Err(ComposeError::BadTempo(bpm));
    }

    let mut rng = Rand::new(params.seed);
    let sample_rate = quality.sr;

    let bpm = match params.bpm {
        Some(bpm) => bpm,
        None if params.full_random => rng.int(64, 172) as f64,
        None => rng.int(
            i64::from(feeling.bpm_range[0]),
            i64::from(feeling.bpm_range[1]),
        ) as f64,
    };

    let active: Vec<Instrument> = match &params.instruments {
        Some(list) if !list.is_empty() => list.clone(),
        _ if params.full_random => {
            let count = rng.int(3, 6) as usize;
            rng.sample(&ALL_INSTRUMENTS, count)
        }
        _ => theme.parts.iter().filter_map(|p| p.parse().ok()).collect(),
    };

    let beat_sec = 60.0 / bpm;
    let bar_sec = beat_sec * 4.0;
    let total_bars = ((params.duration_sec / bar_sec).round() as usize).max(2);
    let tail_sec = if matches!(
        params.quality.as_str(),
        "ultra" | "concert_hall" | "imax_master"
    ) {
        2.4
    } else if params.quality != "arcade" {
        1.8
    } else {
        0.2
    };
    let total_samples =
        ((total_bars as f64 * bar_sec + tail_sec) * f64::from(sample_rate)) as usize;

    let mut composer = Composer::new(
        reg,
        feeling,
        theme,
        region,
        Rand::new(rng.next_u64()),
        params.full_random,
    );
    let mut arrangement = composer.build_arrangement(total_bars, &active);
    apply_cues(&mut arrangement, &params.cues, bar_sec);
    let groove = composer.groove;
    let swing = composer.swing;
    let pluck_damping = composer.pluck_damping;
    let scale_name = composer.scale_name.clone();
    let groove_name = composer.groove_name.clone();

    let mut bus = StemBus::new(total_samples, sample_rate, quality.stereo_width);
    for (bar_idx, bar) in arrangement.iter().enumerate() {
        perform_bar(
            &BarContext {
                bar_idx,
                bar,
                bar_start_sec: bar_idx as f64 * bar_sec,
                beat_sec,
                bar_sec,
                sample_rate,
                oversample: quality.oversample,
                groove,
                swing,
                pluck_damping,
                brightness: feeling.brightness,
                synth_mode: &theme.synth_mode,
            },
            &mut bus,
            &mut rng,
        );
    }

    let reverb_wet = feeling.reverb * quality.reverb_mult;
    let mut stems: Vec<(Instrument, Stereo)> =
        ALL_INSTRUMENTS.into_iter().zip(bus.into_stems()).collect();
    thread::scope(|scope| {
        for (instrument, stem) in stems.iter_mut() {
            let instrument = *instrument;
            scope.spawn(move || {
                finish_stem(
                    instrument,
                    stem,
                    sample_rate,
                    reverb_wet,
                    quality,
                    &params.quality,
                );
            });
        }
    });

    Ok(Rendered {
        stems,
        arrangement,
        scale_name,
        groove_name,
        sample_rate,
        sampwidth: quality.sampwidth,
        bpm,
        quality: params.quality.clone(),
        seed: params.seed,
        bar_seconds: bar_sec,
    })
}

/// Scales bar energy by the intensity curve and flags accent bars.
fn apply_cues(arrangement: &mut [Bar], cues: &ScoreCues, bar_sec: f64) {
    for (idx, bar) in arrangement.iter_mut().enumerate() {
        let start = idx as f64 * bar_sec;
        let end = start + bar_sec;
        if let Some(intensity) = cues.intensity_at(start + bar_sec * 0.5) {
            bar.energy *= 0.55 + 0.45 * intensity.clamp(0.0, 1.0);
        }
        bar.accent = cues.accents.iter().any(|t| *t >= start && *t < end);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn quick(seed: u64) -> ComposeParams {
        ComposeParams {
            duration_sec: 4.0,
            bpm: Some(120.0),
            quality: "arcade".into(),
            seed,
            ..ComposeParams::default()
        }
    }

    #[test]
    fn renders_six_stems_of_equal_length() {
        let out = render_composition(&quick(11)).expect("render");
        assert_eq!(out.stems.len(), 6);
        let len = out.stems[0].1.len();
        assert!(out.stems.iter().all(|(_, s)| s.len() == len));
        assert!(out.stems.iter().any(|(_, s)| s.peak() > 0.01));
        assert!(out.duration_sec() >= 4.0);
    }

    #[test]
    fn rendering_is_deterministic() {
        let a = render_composition(&quick(5)).expect("render a");
        let b = render_composition(&quick(5)).expect("render b");
        for ((_, x), (_, y)) in a.stems.iter().zip(&b.stems) {
            assert_eq!(x.left, y.left);
            assert_eq!(x.right, y.right);
        }
        let c = render_composition(&quick(6)).expect("render c");
        assert_ne!(a.stems[0].1.left, c.stems[0].1.left);
    }

    #[test]
    fn rejects_bad_input() {
        let mut p = quick(1);
        p.feeling = "not_real".into();
        assert!(matches!(
            render_composition(&p),
            Err(ComposeError::UnknownName {
                kind: "feeling",
                ..
            })
        ));
        let mut p = quick(1);
        p.duration_sec = 0.0;
        assert!(matches!(
            render_composition(&p),
            Err(ComposeError::BadDuration(_))
        ));
        let mut p = quick(1);
        p.bpm = Some(5.0);
        assert!(matches!(
            render_composition(&p),
            Err(ComposeError::BadTempo(_))
        ));
    }

    #[test]
    fn instrument_selection_is_honoured() {
        let mut p = quick(2);
        p.instruments = Some(vec![Instrument::Drums]);
        let out = render_composition(&p).expect("render");
        for (inst, stem) in &out.stems {
            assert_eq!(stem.peak() > 0.001, *inst == Instrument::Drums, "{inst}");
        }
    }

    #[test]
    fn cues_interpolate_and_flag_accents() {
        let cues = ScoreCues {
            intensity: vec![(0.0, 0.0), (10.0, 1.0)],
            accents: vec![3.0],
        };
        assert_eq!(cues.intensity_at(5.0), Some(0.5));
        assert_eq!(cues.intensity_at(-1.0), Some(0.0));
        assert_eq!(cues.intensity_at(99.0), Some(1.0));
        assert_eq!(ScoreCues::default().intensity_at(1.0), None);
    }
}
