//! Per-stem finishing, stem summing and the loudness limiter.

use std::collections::{HashSet, VecDeque};
use std::f64::consts::PI;

use super::dsp::{dc_block, lowpass_f32};
use super::{Instrument, Stereo, reverb};
use crate::registry::audio::Quality;

const LIMITER_BLOCK: usize = 16;

fn lofi(quality_name: &str) -> bool {
    matches!(
        quality_name,
        "arcade" | "pocket_chiptune" | "retro_16bit" | "cassette_tape"
    )
}

/// Quality-aware mastering of one stem, in place.
///
/// Studio-grade tiers keep a clean linear path with gentle warmth and
/// anti-alias smoothing; lo-fi tiers get intentional drive and bit
/// reduction.
pub fn master_stem(stem: &mut Stereo, sample_rate: u32, quality: &Quality, quality_name: &str) {
    let n = stem.len();
    if n == 0 {
        return;
    }
    let sr = f64::from(sample_rate);
    let is_lofi = lofi(quality_name);
    let exciter = if is_lofi {
        quality.exciter * 0.4
    } else {
        quality.exciter
    } as f32;
    let haas = ((quality.haas_ms / 1000.0) * sr) as usize;
    let drive = if is_lofi {
        quality.drive
    } else {
        quality.drive.min(1.08)
    };
    let levels = (2.0_f64.powi(quality.bits as i32 - 1) - 1.0) as f32;

    let apply_tilt = !is_lofi
        && matches!(
            quality_name,
            "studio"
                | "ultra"
                | "concert_hall"
                | "imax_master"
                | "audiophile_pure"
                | "vinyl_warmth"
        );
    let alpha = |hz: f64, cap: f64| (2.0 * PI * hz / sr).min(cap);
    let alpha_body = alpha(90.0, 0.35);
    let alpha_mud = alpha(320.0, 0.45);
    let alpha_air_shelf = alpha(9500.0, 0.55);
    let alpha_sub = alpha(110.0, 0.25);
    let alpha_air = alpha(4200.0, 0.65);
    let apply_aa = sample_rate >= 44_100 && !is_lofi;
    let aa_coeff = alpha(18_500.0, 0.85);

    let raw_left = stem.left.clone();
    let mut raw_right = stem.right.clone();
    if haas > 0 && haas < n {
        raw_right[haas..].copy_from_slice(&stem.right[..n - haas]);
    }

    let in_left = dc_block(&raw_left);
    let in_right = dc_block(&raw_right);

    let lp_sub_l = lowpass_f32(&in_left, alpha_sub);
    let lp_sub_r = lowpass_f32(&in_right, alpha_sub);
    let sub_mono: Vec<f32> = lp_sub_l
        .iter()
        .zip(&lp_sub_r)
        .map(|(a, b)| 0.5 * (a + b))
        .collect();
    let mid_l: Vec<f32> = in_left.iter().zip(&lp_sub_l).map(|(a, b)| a - b).collect();
    let mid_r: Vec<f32> = in_right.iter().zip(&lp_sub_r).map(|(a, b)| a - b).collect();

    let air_of = |mid: &[f32]| -> Vec<f32> {
        let low = lowpass_f32(mid, alpha_air);
        mid.iter()
            .zip(&low)
            .map(|(m, l)| (m - l) * exciter)
            .collect()
    };
    let air_l = air_of(&mid_l);
    let air_r = air_of(&mid_r);

    let mut val_l: Vec<f32> = (0..n).map(|i| sub_mono[i] + mid_l[i] + air_l[i]).collect();
    let mut val_r: Vec<f32> = (0..n).map(|i| sub_mono[i] + mid_r[i] + air_r[i]).collect();

    if apply_tilt {
        // The tilt curve is derived from the left channel and shared by both.
        let lp_body = lowpass_f32(&val_l, alpha_body);
        let lp_mud = lowpass_f32(&val_l, alpha_mud);
        let lp_air = lowpass_f32(&val_l, alpha_air_shelf);
        for i in 0..n {
            let body = lp_body[i] * 0.12;
            let mud = lp_mud[i];
            let shelf = lp_air[i];
            let (l, r) = (val_l[i], val_r[i]);
            val_l[i] = l + body + (l - mud) * -0.06 + (l - shelf) * 0.08;
            val_r[i] = r + body + (r - mud) * -0.06 + (r - shelf) * 0.08;
        }
    }

    let shape = |v: &mut [f32]| {
        for s in v.iter_mut() {
            if is_lofi {
                *s = (*s * drive as f32).tanh();
                if quality.bits < 16 {
                    *s = (*s * levels).round() / levels;
                }
            } else if s.abs() > 0.95 {
                *s = (*s * 1.02).tanh();
            }
        }
    };
    shape(&mut val_l);
    shape(&mut val_r);

    if apply_aa {
        val_l = lowpass_f32(&val_l, aa_coeff);
        val_r = lowpass_f32(&val_r, aa_coeff);
    }
    stem.left = val_l;
    stem.right = val_r;
}

/// Applies reverb (for stems that share it) and mastering to one stem.
///
/// Silent stems are returned untouched.
pub fn finish_stem(
    instrument: Instrument,
    stem: &mut Stereo,
    sample_rate: u32,
    reverb_wet: f64,
    quality: &Quality,
    quality_name: &str,
) {
    if stem.is_silent() {
        return;
    }
    if let Some(scale) = instrument.reverb_scale() {
        reverb::apply(
            &mut stem.left,
            &mut stem.right,
            sample_rate,
            reverb_wet * scale,
            quality_name,
        );
    }
    master_stem(stem, sample_rate, quality, quality_name);
}

/// Maximum of `magnitude[i..i + window]` for every `i`, in linear time.
fn sliding_window_peak(magnitude: &[f32], window: usize) -> Vec<f32> {
    let n = magnitude.len();
    let mut out = vec![0.0; n];
    let mut deque: VecDeque<usize> = VecDeque::new();
    // Walk right to left so each output looks ahead `window` samples.
    for i in (0..n).rev() {
        while deque.back().is_some_and(|&j| magnitude[j] <= magnitude[i]) {
            deque.pop_back();
        }
        deque.push_back(i);
        while deque.front().is_some_and(|&j| j >= i + window) {
            deque.pop_front();
        }
        out[i] = deque.front().map_or(0.0, |&j| magnitude[j]);
    }
    out
}

/// Settings for [`loudness_and_limit`].
#[derive(Debug, Clone, Copy)]
pub struct LimiterSettings {
    pub target_rms: f64,
    pub ceiling: f32,
    pub master_volume: f64,
    pub lookahead_ms: f64,
    pub sample_rate: u32,
}

impl Default for LimiterSettings {
    fn default() -> Self {
        Self {
            target_rms: 0.20,
            ceiling: 0.945,
            master_volume: 1.0,
            lookahead_ms: 5.0,
            sample_rate: 48_000,
        }
    }
}

/// RMS makeup gain followed by a lookahead peak limiter with smooth attack
/// and slow release. Preserves crest factor so kicks stay punchy.
pub fn loudness_and_limit(master: &mut Stereo, settings: LimiterSettings) {
    let n = master.len();
    if n == 0 {
        return;
    }
    let mean_square: f64 = master
        .left
        .iter()
        .zip(&master.right)
        .map(|(l, r)| 0.5 * (f64::from(*l).powi(2) + f64::from(*r).powi(2)))
        .sum::<f64>()
        / n as f64;
    let current_rms = mean_square.sqrt();
    let makeup = if current_rms > 1e-6 {
        (settings.target_rms / current_rms).clamp(0.30, 2.4)
    } else {
        1.0
    };
    let total_gain = (makeup * settings.master_volume.clamp(0.0, 2.0)) as f32;
    master.left.iter_mut().for_each(|s| *s *= total_gain);
    master.right.iter_mut().for_each(|s| *s *= total_gain);

    let lookahead =
        ((settings.lookahead_ms * f64::from(settings.sample_rate) / 1000.0) as usize).max(1);
    let magnitude: Vec<f32> = master
        .left
        .iter()
        .zip(&master.right)
        .map(|(l, r)| l.abs().max(r.abs()))
        .collect();
    let peaks = sliding_window_peak(&magnitude, lookahead);

    let ceiling = settings.ceiling;
    let block_count = n.div_ceil(LIMITER_BLOCK);
    let mut block_targets = vec![1.0_f32; block_count];
    for (i, peak) in peaks.iter().enumerate() {
        if *peak > ceiling {
            let slot = &mut block_targets[i / LIMITER_BLOCK];
            *slot = slot.min(ceiling / peak);
        }
    }

    let attack = 1.0 - (1.0 - 0.15_f64).powi(LIMITER_BLOCK as i32);
    let release = 1.0 - (1.0 - 0.0018_f64).powi(LIMITER_BLOCK as i32);
    let mut envelope = 1.0_f64;
    let block_envelope: Vec<f64> = block_targets
        .iter()
        .map(|&target| {
            let target = f64::from(target);
            let rate = if target < envelope { attack } else { release };
            envelope = rate * target + (1.0 - rate) * envelope;
            envelope
        })
        .collect();

    let centre = |k: usize| (k as f64 + 0.5) * LIMITER_BLOCK as f64;
    let mut k = 0;
    for i in 0..n {
        let x = i as f64;
        while k + 1 < block_count && centre(k + 1) <= x {
            k += 1;
        }
        let gain = if x <= centre(0) {
            block_envelope[0]
        } else if k + 1 >= block_count {
            block_envelope[block_count - 1]
        } else {
            let t = (x - centre(k)) / (centre(k + 1) - centre(k));
            block_envelope[k] * (1.0 - t) + block_envelope[k + 1] * t
        } as f32;
        master.left[i] = (master.left[i] * gain).clamp(-ceiling, ceiling);
        master.right[i] = (master.right[i] * gain).clamp(-ceiling, ceiling);
    }
}

/// Sums unmuted stems with calibrated weights, then applies loudness and
/// limiting.
pub fn mix_stems(
    stems: &[(Instrument, Stereo)],
    muted: &HashSet<Instrument>,
    master_volume: f64,
) -> Stereo {
    let frames = stems.first().map_or(0, |(_, s)| s.len());
    let mut master = Stereo::silent(frames);
    let mut active = 0usize;
    let head = frames.min(48_000);
    for (instrument, stem) in stems {
        if muted.contains(instrument) {
            continue;
        }
        let weight = instrument.mix_weight();
        let head_peak = stem.left[..head]
            .iter()
            .chain(&stem.right[..head])
            .fold(0.0_f32, |a, s| a.max(s.abs()));
        if head_peak > 1e-5 {
            active += 1;
        }
        for i in 0..frames {
            master.left[i] += stem.left[i] * weight;
            master.right[i] += stem.right[i] * weight;
        }
    }
    let density = (1.0 / (active.max(1) as f64 * 0.62).sqrt()) as f32;
    master.left.iter_mut().for_each(|s| *s *= density);
    master.right.iter_mut().for_each(|s| *s *= density);
    loudness_and_limit(
        &mut master,
        LimiterSettings {
            master_volume,
            ..LimiterSettings::default()
        },
    );
    master
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::registry::audio;

    #[test]
    fn sliding_peak_looks_ahead() {
        let mag = [0.1, 0.2, 0.9, 0.1, 0.1, 0.3, 0.1];
        let out = sliding_window_peak(&mag, 3);
        assert_eq!(out, vec![0.9, 0.9, 0.9, 0.3, 0.3, 0.3, 0.1]);
    }

    #[test]
    fn limiter_holds_the_ceiling_and_reaches_target_loudness() {
        let n = 48_000;
        let tone: Vec<f32> = (0..n).map(|i| 3.0 * (i as f32 * 0.05).sin()).collect();
        let mut stereo = Stereo {
            left: tone.clone(),
            right: tone,
        };
        loudness_and_limit(&mut stereo, LimiterSettings::default());
        assert!(stereo.peak() <= 0.945 + 1e-6);
        let rms = (stereo
            .left
            .iter()
            .map(|s| f64::from(*s).powi(2))
            .sum::<f64>()
            / n as f64)
            .sqrt();
        assert!(rms > 0.10, "rms was {rms}");
    }

    #[test]
    fn muting_everything_gives_silence() {
        let stem = Stereo {
            left: vec![0.5; 1000],
            right: vec![0.5; 1000],
        };
        let stems = vec![(Instrument::Drums, stem)];
        let muted: HashSet<Instrument> = [Instrument::Drums].into_iter().collect();
        assert!(mix_stems(&stems, &muted, 1.0).is_silent());
    }

    #[test]
    fn mastering_keeps_samples_finite_on_every_tier() {
        for (name, quality) in &audio().qualities {
            let tone: Vec<f32> = (0..8000).map(|i| 0.8 * (i as f32 * 0.02).sin()).collect();
            let mut stem = Stereo {
                left: tone.clone(),
                right: tone,
            };
            finish_stem(
                Instrument::Synths,
                &mut stem,
                quality.sr,
                0.3,
                quality,
                name,
            );
            assert!(stem.left.iter().all(|s| s.is_finite()), "{name}");
        }
    }
}
