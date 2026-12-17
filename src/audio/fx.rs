//! Transition and impact effects for the cinematic stem.

use std::f64::consts::TAU;

use super::dsp::{attack, one_pole_lowpass, release, soft_clip, varying_lowpass};
use crate::rng::Rand;

/// Kind of transition effect.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FxKind {
    Boom,
    Riser,
    Downlift,
    Impact,
    SubDrop,
    Sparkle,
    ReverseSparkle,
}

/// Converts a duration in seconds to a whole number of samples.
fn frames(sr: u32, seconds: f64) -> usize {
    (seconds * f64::from(sr)).ceil().max(1.0) as usize
}

/// Returns a white noise sample.
fn noise(rng: &mut Rand, n: usize) -> Vec<f64> {
    (0..n).map(|_| rng.unit() * 2.0 - 1.0).collect()
}

/// Renders an effect lasting `duration` seconds. `chord_hz` colours sparkles.
pub fn render(
    kind: FxKind,
    duration: f64,
    sr: u32,
    gain: f64,
    chord_hz: &[f64],
    rng: &mut Rand,
) -> Vec<f64> {
    let total = frames(sr, duration);
    let rate = f64::from(sr);
    match kind {
        FxKind::Boom => {
            let raw = noise(rng, total);
            let lowpassed = one_pole_lowpass(&raw, 0.04);
            let mut phase = 0.0;
            (0..total)
                .map(|i| {
                    let t = i as f64 / rate;
                    phase += TAU * (30.0 + 82.0 * (-t * 6.5).exp()) / rate;
                    let sub = phase.sin() * 1.25 * (-t * 1.8).exp();
                    let rumble = lowpassed[i] * 1.5 * (-t * 2.4).exp();
                    soft_clip((sub + rumble) * 1.05, 0.95) * gain
                })
                .collect()
        }
        FxKind::Riser => {
            let raw = noise(rng, total);
            let progress: Vec<f64> = (0..total)
                .map(|i| i as f64 / rate / duration.max(0.01))
                .collect();
            let coeffs: Vec<f64> = progress.iter().map(|p| 0.02 + 0.44 * p * p).collect();
            let lowpassed = varying_lowpass(&raw, &coeffs);
            let mut phase = 0.0;
            (0..total)
                .map(|i| {
                    let t = i as f64 / rate;
                    phase += TAU * 110.0 * 2.0_f64.powf(progress[i] * 3.1) / rate;
                    let env = progress[i].powf(2.2) * release(t, duration, 0.05);
                    (phase.sin() * 0.4 + lowpassed[i] * 1.15) * env * gain
                })
                .collect()
        }
        FxKind::Downlift => {
            let raw = noise(rng, total);
            let coeffs: Vec<f64> = (0..total)
                .map(|i| 0.02 + 0.4 * (1.0 - i as f64 / total as f64).powi(2))
                .collect();
            let lowpassed = varying_lowpass(&raw, &coeffs);
            (0..total)
                .map(|i| {
                    let t = i as f64 / rate;
                    lowpassed[i]
                        * 1.3
                        * (-t * 2.2 / duration.max(0.1)).exp()
                        * attack(t, 0.01)
                        * gain
                })
                .collect()
        }
        FxKind::Impact => {
            let raw = noise(rng, total);
            let lowpassed = one_pole_lowpass(&raw, 0.06);
            let mut phase = 0.0;
            (0..total)
                .map(|i| {
                    let t = i as f64 / rate;
                    phase += TAU * (42.0 + 70.0 * (-t * 14.0).exp()) / rate;
                    let sub = phase.sin() * (-t * 3.0).exp();
                    let crack = raw[i] * (-t * 22.0).exp() * 0.9;
                    let body = lowpassed[i] * (-t * 5.0).exp() * 1.6;
                    soft_clip((sub + crack + body) * 1.1, 0.9) * gain
                })
                .collect()
        }
        FxKind::SubDrop => {
            let mut phase = 0.0;
            (0..total)
                .map(|i| {
                    let t = i as f64 / rate;
                    let f = 34.0 + 70.0 * (-t * 2.6).exp();
                    phase += TAU * f / rate;
                    soft_clip(phase.sin() * 1.4, 0.9) * (-t * 1.1).exp() * attack(t, 0.01) * gain
                })
                .collect()
        }
        FxKind::Sparkle | FxKind::ReverseSparkle => {
            let notes: Vec<f64> = chord_hz
                .iter()
                .map(|hz| hz * 2.0)
                .chain(chord_hz.iter().take(2).map(|hz| hz * 4.0))
                .collect();
            let mut out = vec![0.0; total];
            if notes.is_empty() {
                return out;
            }
            let step = (total / (notes.len() + 1)).max(1);
            for (idx, freq) in notes.iter().enumerate() {
                let start = idx * step;
                for (local, slot) in out.iter_mut().skip(start).enumerate() {
                    let t = local as f64 / rate;
                    let tone = (TAU * freq * t).sin() * 0.7 + (TAU * freq * 1.5 * t).sin() * 0.3;
                    *slot += tone * attack(t, 0.015) * (-t * 4.6).exp() * gain;
                }
            }
            if kind == FxKind::ReverseSparkle {
                out.reverse();
                let last = total.saturating_sub(1).max(1) as f64;
                for (i, v) in out.iter_mut().enumerate() {
                    *v *= (i as f64 / last).powf(1.6);
                }
            }
            out
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Checks that every transition effect renders audible, finite audio.
    #[test]
    fn every_effect_renders_audible_finite_audio() {
        let mut rng = Rand::new(2);
        for kind in [
            FxKind::Boom,
            FxKind::Riser,
            FxKind::Downlift,
            FxKind::Impact,
            FxKind::SubDrop,
            FxKind::Sparkle,
            FxKind::ReverseSparkle,
        ] {
            let buf = render(kind, 1.5, 22_050, 0.8, &[220.0, 277.0, 330.0], &mut rng);
            assert!(buf.iter().all(|s| s.is_finite()), "{kind:?}");
            assert!(buf.iter().any(|s| s.abs() > 0.02), "{kind:?}");
        }
    }
}
