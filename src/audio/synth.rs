//! Voice-level synthesis: plucks, bells, formant choirs, drums, pads,
//! strings, brass and cinematic effects. Every function returns one mono
//! note buffer; placement and panning happen in the mixer.

use std::f64::consts::{PI, TAU};

use super::dsp::{BiquadBandpass, attack, one_pole_lowpass, release, soft_clip, varying_lowpass};
use crate::rng::Rand;

/// Formant frequency, resonance and gain for each of three bands.
type Formants = [(f64, f64, f64); 3];

fn vowel_formants(vowel: &str) -> Formants {
    match vowel {
        "EH" => [
            (530.0, 7.5, 1.0),
            (1840.0, 10.0, 0.68),
            (2480.0, 12.0, 0.38),
        ],
        "EO" => [(450.0, 7.5, 1.0), (960.0, 9.0, 0.76), (2380.0, 12.0, 0.32)],
        "EE" => [
            (270.0, 8.0, 1.0),
            (2290.0, 11.0, 0.62),
            (3010.0, 13.0, 0.34),
        ],
        "OH" => [(570.0, 7.5, 1.0), (840.0, 9.0, 0.78), (2410.0, 12.0, 0.30)],
        "OO" => [(300.0, 8.0, 1.0), (870.0, 9.5, 0.65), (2240.0, 12.0, 0.25)],
        _ => [(730.0, 7.5, 1.0), (1090.0, 9.0, 0.72), (2440.0, 12.0, 0.35)],
    }
}

fn sample_count(sample_rate: u32, duration: f64) -> usize {
    ((f64::from(sample_rate) * duration) as usize).max(1)
}

fn noise(rng: &mut Rand, count: usize) -> Vec<f64> {
    (0..count).map(|_| rng.uniform(-1.0, 1.0)).collect()
}

/// Physical-model plucked string with adjustable pick-position brightness.
pub fn karplus_strong(
    duration: f64,
    frequency: f64,
    sample_rate: u32,
    damping: f64,
    gain: f64,
    brightness: f64,
    rng: &mut Rand,
) -> Vec<f64> {
    let sr = f64::from(sample_rate);
    let total = sample_count(sample_rate, duration);
    let delay = ((sr / frequency.max(30.0) - 0.5).round() as usize).max(2);
    let pick_offset = ((delay as f64 * brightness.clamp(0.12, 0.48)) as usize).max(1) % delay;

    let mut local = Rand::new(rng.next_u64());
    let raw = noise(&mut local, delay);
    let mut ring: Vec<f64> = (0..delay)
        .map(|i| raw[i] - 0.65 * raw[(i + delay - pick_offset) % delay])
        .collect();
    let mean = ring.iter().sum::<f64>() / delay as f64;
    ring.iter_mut().for_each(|v| *v -= mean);

    let coefficient = 0.5 * damping;
    let mut history = ring;
    history.resize(delay + total, 0.0);
    for i in 0..total {
        history[delay + i] = coefficient * (history[i] + history[i + 1]);
    }
    let fade_len = (sr * 0.03).max(1.0);
    history[delay..]
        .iter()
        .enumerate()
        .map(|(i, v)| v * gain * ((total - i) as f64 / fade_len).min(1.0))
        .collect()
}

/// Crystalline FM bell used for the recurring melodic hook.
pub fn hook_chime(
    duration: f64,
    frequency: f64,
    sample_rate: u32,
    synth_mode: &str,
    gain: f64,
) -> Vec<f64> {
    let total = sample_count(sample_rate, duration);
    let sr = f64::from(sample_rate);
    let mod_ratio = if matches!(synth_mode, "chime_arp" | "bot_vocoder" | "organ_clock") {
        2.0
    } else {
        1.5
    };
    let mod_index = if matches!(synth_mode, "djent_chainsaw" | "imax_brass") {
        1.6
    } else {
        1.15
    };
    (0..total)
        .map(|i| {
            let t = i as f64 / sr;
            let modulator = (TAU * frequency * mod_ratio * t).sin() * (-t * 9.5).exp() * mod_index;
            let carrier = (TAU * frequency * t + modulator).sin();
            let shimmer = 0.28 * (TAU * frequency * 2.003 * t).sin() * (-t * 5.5).exp();
            let env = attack(t, 0.008) * (-t * 3.8).exp() * release(t, duration, 0.04);
            (carrier + shimmer) * env * gain
        })
        .collect()
}

/// High-octave harmonic cascade, optionally played as a reverse swell.
pub fn ear_candy_sparkle(
    duration: f64,
    chord_hz: &[f64],
    sample_rate: u32,
    reverse_swell: bool,
    gain: f64,
) -> Vec<f64> {
    let total = sample_count(sample_rate, duration);
    let sr = f64::from(sample_rate);
    let mut output = vec![0.0; total];
    let notes: Vec<f64> = chord_hz
        .iter()
        .map(|hz| hz * 2.0)
        .chain(chord_hz.iter().take(2).map(|hz| hz * 4.0))
        .collect();
    if notes.is_empty() {
        return output;
    }
    let step = (total / (notes.len() + 1)).max(1);
    for (idx, freq) in notes.iter().enumerate() {
        let start = idx * step;
        if start >= total {
            continue;
        }
        for (local, slot) in output[start..].iter_mut().enumerate() {
            let t = local as f64 / sr;
            let tone = (TAU * freq * t).sin() * 0.7 + (TAU * freq * 1.5 * t).sin() * 0.3;
            *slot += tone * attack(t, 0.015) * (-t * 4.6).exp() * gain;
        }
    }
    if reverse_swell {
        output.reverse();
        let last = (total.saturating_sub(1)).max(1) as f64;
        for (i, v) in output.iter_mut().enumerate() {
            *v *= (i as f64 / last).powf(1.6);
        }
    }
    output
}

/// Multi-voice formant choir with breath onset, vibrato and optional
/// octave harmony.
pub fn vocal_choir(
    duration: f64,
    frequency: f64,
    vowel: &str,
    sample_rate: u32,
    synth_mode: &str,
    octave_harmony: bool,
    gain: f64,
) -> Vec<f64> {
    let total = sample_count(sample_rate, duration);
    let sr = f64::from(sample_rate);
    let filters: Vec<(BiquadBandpass, f64)> = vowel_formants(vowel)
        .iter()
        .map(|&(freq, q, band_gain)| (BiquadBandpass::new(freq, q, sr), band_gain))
        .collect();
    let mut noise_gen = Rand::new((frequency * 100.0) as u64);
    let is_bot = synth_mode == "bot_vocoder";
    let (vib_depth, detune) = if is_bot {
        (0.004, 1.008)
    } else {
        (0.010, 1.0042)
    };

    let (mut acc_one, mut acc_two, mut acc_oct) = (0.0_f64, 0.0_f64, 0.0_f64);
    let mut source = Vec::with_capacity(total);
    for i in 0..total {
        let t = i as f64 / sr;
        let scoop = if is_bot {
            1.0
        } else {
            1.0 - 0.028 * (-t * 16.0).exp()
        };
        let vibrato = 1.0 + vib_depth * (TAU * 5.2 * t).sin() * (t * 2.4).min(1.0);
        let inst_freq = frequency * scoop * vibrato;
        acc_one += inst_freq / sr;
        acc_two += inst_freq * detune / sr;
        acc_oct += inst_freq * 2.0 / sr;
        let (p1, p2) = (acc_one.fract(), acc_two.fract());
        let sample = if is_bot {
            let square = if p1 < 0.35 { 1.0 } else { -1.0 };
            square * 0.45 + (2.0 * p2 - 1.0) * 0.45
        } else {
            let glottal = |p: f64| (PI * p).sin().powi(2) - 0.35 * (TAU * p).sin();
            let breath = noise_gen.uniform(-0.10, 0.10) * (-t * 3.5).exp();
            let mut s = (glottal(p1) + glottal(p2)) * 0.52 + breath;
            if octave_harmony {
                s += (PI * acc_oct.fract()).sin().powi(2) * 0.28;
            }
            s
        };
        source.push(sample);
    }

    let mut formant_sum = vec![0.0; total];
    for (filter, band_gain) in &filters {
        for (slot, v) in formant_sum.iter_mut().zip(filter.process(&source)) {
            *slot += v * band_gain;
        }
    }
    formant_sum
        .iter()
        .enumerate()
        .map(|(i, &v)| {
            let t = i as f64 / sr;
            let envelope = attack(t, 0.10) * release(t, duration, 0.14);
            soft_clip(v * 1.55, 0.92) * envelope * gain
        })
        .collect()
}

/// Percussion voice.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DrumKind {
    Kick,
    Snare,
    Perc,
    Hat,
}

/// Velocity-sensitive kick, snare, hat or tuned percussion.
pub fn drum(
    kind: DrumKind,
    duration: f64,
    sample_rate: u32,
    synth_mode: &str,
    velocity: f64,
    gain: f64,
    rng: &mut Rand,
) -> Vec<f64> {
    let total = sample_count(sample_rate, duration);
    let sr = f64::from(sample_rate);
    let heavy = matches!(synth_mode, "djent_chainsaw" | "imax_brass");
    let eff_gain = gain * velocity.clamp(0.25, 1.35);
    let time = |i: usize| i as f64 / sr;

    match kind {
        DrumKind::Kick => {
            let (base_hz, sweep_hz) = if heavy { (38.0, 168.0) } else { (43.0, 142.0) };
            let decay = if heavy { 7.4 } else { 8.6 };
            let click_gain = if heavy { 0.36 } else { 0.18 } * velocity;
            let mut phase = 0.0;
            (0..total)
                .map(|i| {
                    let t = time(i);
                    phase += TAU * (base_hz + sweep_hz * (-t * 32.0).exp()) / sr;
                    let envelope = (-t * decay).exp() * (1.0 - (-t * 560.0).exp());
                    let click = (TAU * 2400.0 * t).sin() * (-t * 165.0).exp() * click_gain;
                    soft_clip((phase.sin() * 1.35 + click) * envelope, 0.95) * eff_gain
                })
                .collect()
        }
        DrumKind::Snare => {
            let mut local = Rand::new(rng.next_u64());
            let raw = noise(&mut local, total);
            let lowpassed = one_pole_lowpass(&raw, 0.34);
            let drive = if heavy { 1.18 } else { 0.98 };
            (0..total)
                .map(|i| {
                    let t = time(i);
                    let body_freq = 182.0 * (-t * 16.0).exp();
                    let body = (TAU * body_freq * t).sin() * (-t * 18.0).exp();
                    let rattle = (raw[i] - lowpassed[i]) * (-t * 13.5).exp() * 0.80;
                    soft_clip((body * 0.48 + rattle) * drive, 0.95) * eff_gain
                })
                .collect()
        }
        DrumKind::Perc => {
            let top = if velocity > 0.8 { 430.0 } else { 340.0 };
            (0..total)
                .map(|i| {
                    let t = time(i);
                    let freq = top * (-t * 22.0).exp() + 180.0;
                    let tone = (TAU * freq * t).sin() + 0.38 * (TAU * freq * 2.41 * t).sin();
                    tone * (-t * 24.0).exp() * eff_gain * 0.62
                })
                .collect()
        }
        DrumKind::Hat => {
            let mut local = Rand::new(rng.next_u64());
            let raw = noise(&mut local, total);
            let decay = if velocity > 1.05 { 22.0 } else { 38.0 };
            (0..total)
                .map(|i| {
                    let prev = if i == 0 { 0.0 } else { raw[i - 1] };
                    (raw[i] - 0.82 * prev) * (-time(i) * decay).exp() * eff_gain * 0.44
                })
                .collect()
        }
    }
}

/// Parameters for [`pad_and_bass`].
pub struct PadParams<'a> {
    pub duration: f64,
    pub chord_hz: &'a [f64],
    pub bass_hz: f64,
    pub sample_rate: u32,
    pub brightness: f64,
    pub synth_mode: &'a str,
    pub oversample: usize,
    pub gain: f64,
}

/// Unison pads, warm keys, organs or chainsaw bass under a sub oscillator.
pub fn pad_and_bass(p: &PadParams<'_>) -> Vec<f64> {
    let over = p.oversample.max(1);
    let os_rate = f64::from(p.sample_rate) * over as f64;
    let total_os = ((os_rate * p.duration) as usize).max(1);
    let output_len = sample_count(p.sample_rate, p.duration);
    let voices = p.chord_hz.len().max(1) as f64;
    let saw = |phase: f64| 2.0 * phase.rem_euclid(1.0) - 1.0;

    let mut raw = vec![0.0; total_os];
    let mut sub = vec![0.0; total_os];
    let bass = p.bass_hz;
    match p.synth_mode {
        "djent_chainsaw" => {
            for i in 0..total_os {
                let t = i as f64 / os_rate;
                raw[i] = (PI * (saw(bass * t) * 1.6 + saw(bass * 1.498 * t) * 0.9)).sin() * 0.72;
                sub[i] = (TAU * bass * 0.5 * t).sin() * 0.52;
            }
        }
        "organ_clock" => {
            for i in 0..total_os {
                let t = i as f64 / os_rate;
                let mut acc = 0.0;
                for f in p.chord_hz {
                    acc += (TAU * f * t).sin() * 0.5
                        + (TAU * f * 2.0 * t).sin() * 0.3
                        + (TAU * f * 4.0 * t).sin() * 0.2;
                }
                raw[i] = acc / voices;
                sub[i] = (TAU * bass * 0.5 * t).sin() * 0.46;
            }
        }
        "woodland_drone" => {
            for i in 0..total_os {
                let t = i as f64 / os_rate;
                let mut acc = 0.0;
                for (v, f) in p.chord_hz.iter().enumerate() {
                    let drift = 1.0 + 0.018 * (1.7 * t + v as f64).sin();
                    acc += (TAU * f * drift * t).sin();
                }
                raw[i] = acc / voices;
                sub[i] = (TAU * bass * 0.5 * t).sin() * 0.50;
            }
        }
        "warm_ep" => {
            for i in 0..total_os {
                let t = i as f64 / os_rate;
                let decay = (-t * 2.5).exp();
                let mut acc = 0.0;
                for f in p.chord_hz {
                    acc += (TAU * f * t).sin() * 0.65 + (TAU * f * 3.0 * t).sin() * 0.22 * decay;
                }
                raw[i] = acc / voices;
                sub[i] = (TAU * bass * t).sin() * 0.42;
            }
        }
        _ => {
            const DETUNES: [f64; 4] = [-0.014, -0.005, 0.005, 0.014];
            let total_voices = (p.chord_hz.len() * DETUNES.len()).max(1) as f64;
            for i in 0..total_os {
                let t = i as f64 / os_rate;
                let mut acc = 0.0;
                for (idx, f) in p.chord_hz.iter().enumerate() {
                    let phase_start = (idx as f64 * 0.23) % 1.0;
                    for d in DETUNES {
                        acc += saw(phase_start + f * (1.0 + d) * t);
                    }
                }
                raw[i] = acc / total_voices;
                sub[i] = (TAU * bass * t).sin() * 0.38;
            }
        }
    }

    let cutoff: Vec<f64> = (0..total_os)
        .map(|i| {
            let t = i as f64 / os_rate;
            let sweep = (PI * (t / p.duration.max(0.01)).min(1.0)).sin();
            ((0.06 + 0.12 * sweep) * p.brightness / over as f64).min(0.45)
        })
        .collect();
    let lowpassed = varying_lowpass(&raw, &cutoff);

    let mut output = vec![0.0; output_len];
    let usable = output_len.min(total_os / over);
    for (frame, slot) in output.iter_mut().enumerate().take(usable) {
        let mut acc = 0.0;
        for k in 0..over {
            let i = frame * over + k;
            let t = i as f64 / os_rate;
            let envelope = attack(t, 0.18) * release(t, p.duration, 0.22);
            acc += (lowpassed[i] + sub[i]) * envelope * p.gain;
        }
        *slot = acc / over as f64;
    }
    output
}

/// Bowed strings with vibrato and octave air, plus optional brass swell.
pub fn orchestral(
    duration: f64,
    chord_hz: &[f64],
    bass_hz: f64,
    sample_rate: u32,
    swell_brass: bool,
    gain: f64,
) -> Vec<f64> {
    let total = sample_count(sample_rate, duration);
    let sr = f64::from(sample_rate);
    let mut strings: Vec<f64> = chord_hz.to_vec();
    if let Some(first) = chord_hz.first() {
        strings.push(first * 2.0);
    }
    let count = strings.len().max(1) as f64;

    let string_sum: Vec<f64> = (0..total)
        .map(|i| {
            let t = i as f64 / sr;
            let vibrato = 1.0 + 0.006 * (TAU * 4.8 * t).sin();
            strings
                .iter()
                .map(|f| {
                    let phase = f * vibrato * t;
                    (2.0 * phase.rem_euclid(1.0) - 1.0) * 0.58 + (TAU * phase).sin() * 0.42
                })
                .sum::<f64>()
                / count
        })
        .collect();
    let lp_strings = one_pole_lowpass(&string_sum, 0.15);
    let mut value: Vec<f64> = lp_strings
        .iter()
        .enumerate()
        .map(|(i, v)| {
            let t = i as f64 / sr;
            v * attack(t, 0.34) * release(t, duration, 0.32) * gain
        })
        .collect();

    if swell_brass {
        let swell: Vec<f64> = (0..total)
            .map(|i| {
                let t = i as f64 / sr;
                attack(t, 0.22) * release(t, duration, 0.20)
            })
            .collect();
        let brass_in: Vec<f64> = (0..total)
            .map(|i| {
                let t = i as f64 / sr;
                let saw = 2.0 * (bass_hz * 2.0 * t).rem_euclid(1.0) - 1.0;
                let fifth = 2.0 * (bass_hz * 2.996 * t).rem_euclid(1.0) - 1.0;
                saw * 0.72 + fifth * 0.28
            })
            .collect();
        let coefficients: Vec<f64> = swell.iter().map(|s| 0.05 + 0.26 * s.powf(1.4)).collect();
        let lp_brass = varying_lowpass(&brass_in, &coefficients);
        for (i, slot) in value.iter_mut().enumerate() {
            *slot += soft_clip(lp_brass[i] * 1.45, 0.9) * swell[i] * gain * 0.80;
        }
    }
    value
}

/// Cinematic effect voice.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FxKind {
    Boom,
    Riser,
}

/// Sub-booms and tension risers.
pub fn cinematic_fx(kind: FxKind, duration: f64, sample_rate: u32, gain: f64) -> Vec<f64> {
    let total = sample_count(sample_rate, duration);
    let sr = f64::from(sample_rate);
    let mut local = Rand::new(909);
    let raw = noise(&mut local, total);

    match kind {
        FxKind::Boom => {
            let lowpassed = one_pole_lowpass(&raw, 0.04);
            let mut phase = 0.0;
            (0..total)
                .map(|i| {
                    let t = i as f64 / sr;
                    phase += TAU * (30.0 + 82.0 * (-t * 6.5).exp()) / sr;
                    let sub_boom = phase.sin() * 1.25 * (-t * 1.8).exp();
                    let rumble = lowpassed[i] * 1.50 * (-t * 2.4).exp();
                    soft_clip((sub_boom + rumble) * 1.05, 0.95) * gain
                })
                .collect()
        }
        FxKind::Riser => {
            let progress: Vec<f64> = (0..total)
                .map(|i| (i as f64 / sr) / duration.max(0.01))
                .collect();
            let coefficients: Vec<f64> = progress.iter().map(|p| 0.02 + 0.44 * p * p).collect();
            let lowpassed = varying_lowpass(&raw, &coefficients);
            let mut phase = 0.0;
            (0..total)
                .map(|i| {
                    let t = i as f64 / sr;
                    phase += TAU * 110.0 * 2.0_f64.powf(progress[i] * 3.1) / sr;
                    let envelope = progress[i].powf(2.2) * release(t, duration, 0.05);
                    (phase.sin() * 0.4 + lowpassed[i] * 1.15) * envelope * gain
                })
                .collect()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SR: u32 = 16_000;

    fn peak(v: &[f64]) -> f64 {
        v.iter().fold(0.0_f64, |a, x| a.max(x.abs()))
    }

    #[test]
    fn plucks_decay_and_are_finite() {
        let mut rng = Rand::new(1);
        let buf = karplus_strong(0.5, 220.0, SR, 0.994, 0.5, 0.4, &mut rng);
        assert_eq!(buf.len(), 8000);
        assert!(buf.iter().all(|v| v.is_finite()));
        let early = peak(&buf[..800]);
        let late = peak(&buf[7000..]);
        assert!(early > late);
    }

    #[test]
    fn every_vowel_and_mode_produces_sound() {
        for vowel in ["AH", "EH", "EO", "EE", "OH", "OO"] {
            let buf = vocal_choir(0.4, 220.0, vowel, SR, "supersaw", true, 0.6);
            assert!(peak(&buf) > 0.001, "{vowel} was silent");
            assert!(buf.iter().all(|v| v.is_finite()));
        }
        let bot = vocal_choir(0.4, 220.0, "AH", SR, "bot_vocoder", false, 0.6);
        assert!(peak(&bot) > 0.001);
    }

    #[test]
    fn all_drums_are_bounded() {
        let mut rng = Rand::new(3);
        for kind in [
            DrumKind::Kick,
            DrumKind::Snare,
            DrumKind::Perc,
            DrumKind::Hat,
        ] {
            let buf = drum(kind, 0.3, SR, "supersaw", 1.0, 0.8, &mut rng);
            assert!(peak(&buf) > 0.01, "{kind:?} was silent");
            assert!(peak(&buf) < 2.0);
        }
    }

    #[test]
    fn pad_modes_render_and_match_length() {
        for mode in [
            "supersaw",
            "djent_chainsaw",
            "organ_clock",
            "woodland_drone",
            "warm_ep",
        ] {
            let buf = pad_and_bass(&PadParams {
                duration: 0.5,
                chord_hz: &[220.0, 277.0, 330.0],
                bass_hz: 110.0,
                sample_rate: SR,
                brightness: 1.0,
                synth_mode: mode,
                oversample: 2,
                gain: 0.45,
            });
            assert_eq!(buf.len(), 8000);
            assert!(peak(&buf) > 0.001, "{mode} was silent");
        }
    }

    #[test]
    fn orchestra_fx_and_sparkle_render() {
        let strings = orchestral(0.5, &[220.0, 277.0, 330.0], 110.0, SR, true, 0.5);
        assert!(peak(&strings) > 0.001);
        for kind in [FxKind::Boom, FxKind::Riser] {
            assert!(peak(&cinematic_fx(kind, 0.8, SR, 0.8)) > 0.001);
        }
        let sparkle = ear_candy_sparkle(0.6, &[220.0, 277.0], SR, true, 0.3);
        assert!(peak(&sparkle) > 0.0001);
        assert!(
            ear_candy_sparkle(0.5, &[], SR, false, 0.3)
                .iter()
                .all(|v| *v == 0.0)
        );
        assert!(peak(&hook_chime(0.3, 440.0, SR, "chime_arp", 0.4)) > 0.01);
    }
}
