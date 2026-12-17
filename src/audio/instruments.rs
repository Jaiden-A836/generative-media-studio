//! Bar performance: decides which voices play on which steps and routes the
//! rendered notes to the six stem buses.

use super::composer::Bar;
use super::synth::{self, DrumKind, FxKind, PadParams};
use super::{ALL_INSTRUMENTS, Instrument, Stereo};
use crate::registry::audio::Groove;
use crate::rng::Rand;

/// The six stereo stem buffers that notes are mixed into.
pub struct StemBus {
    stems: [Stereo; 6],
    sample_rate: u32,
    total_samples: usize,
    stereo_width: f64,
}

impl StemBus {
    /// Allocates silent stems of `total_samples` frames.
    pub fn new(total_samples: usize, sample_rate: u32, stereo_width: f64) -> Self {
        Self {
            stems: std::array::from_fn(|_| Stereo::silent(total_samples)),
            sample_rate,
            total_samples,
            stereo_width,
        }
    }

    /// Adds a mono note to a stem with constant-power panning.
    pub fn mix(&mut self, stem: Instrument, note: &[f64], start_sec: f64, pan: f64, amp: f64) {
        if start_sec < 0.0 {
            return;
        }
        let pan = (pan * self.stereo_width).clamp(-0.95, 0.95);
        let gain_left = (0.5 * (1.0 - pan)).sqrt() * amp;
        let gain_right = (0.5 * (1.0 + pan)).sqrt() * amp;
        let start = (start_sec * f64::from(self.sample_rate)) as usize;
        let end = self.total_samples.min(start + note.len());
        if end <= start {
            return;
        }
        let target = &mut self.stems[stem.index()];
        for (offset, &sample) in note[..end - start].iter().enumerate() {
            target.left[start + offset] += (sample * gain_left) as f32;
            target.right[start + offset] += (sample * gain_right) as f32;
        }
    }

    /// Consumes the bus, returning the stems in [`ALL_INSTRUMENTS`] order.
    pub fn into_stems(self) -> [Stereo; 6] {
        self.stems
    }
}

/// Fixed inputs for performing one bar.
pub struct BarContext<'a> {
    pub bar_idx: usize,
    pub bar: &'a Bar,
    pub bar_start_sec: f64,
    pub beat_sec: f64,
    pub bar_sec: f64,
    pub sample_rate: u32,
    pub oversample: usize,
    pub groove: &'a Groove,
    pub swing: f64,
    pub pluck_damping: f64,
    pub brightness: f64,
    pub synth_mode: &'a str,
}

/// Performs every active instrument, hook, fill and effect for one bar.
pub fn perform_bar(ctx: &BarContext<'_>, bus: &mut StemBus, rng: &mut Rand) {
    let bar = ctx.bar;
    let sr = ctx.sample_rate;
    let mode = ctx.synth_mode;
    let energy = bar.energy;
    let sixteenth = ctx.beat_sec / 4.0;
    let is_climax = bar.section.is_peak();
    let plays = |inst: Instrument| bar.instruments.contains(&inst);
    let step_time = |step: usize| {
        let swing = if step % 2 == 1 {
            ctx.swing * sixteenth
        } else {
            0.0
        };
        ctx.bar_start_sec + step as f64 * sixteenth + swing
    };

    if plays(Instrument::Vocals) {
        for (idx, note) in bar.phrase.iter().enumerate() {
            let pan = if idx % 2 == 0 { -0.14 } else { 0.14 };
            let buf = synth::vocal_choir(
                note.beat_duration * ctx.beat_sec,
                note.hz,
                &note.vowel,
                sr,
                mode,
                is_climax,
                0.66 * energy,
            );
            bus.mix(
                Instrument::Vocals,
                &buf,
                ctx.bar_start_sec + note.beat_offset * ctx.beat_sec,
                pan,
                1.0,
            );
        }
    }

    if plays(Instrument::Drums) {
        for step in 0..16 {
            let fill = bar.is_fill_bar && (12..=15).contains(&step);
            if ctx.groove.kick[step] != 0 || (fill && matches!(step, 12 | 14)) {
                let velocity = if matches!(step, 0 | 8) { 1.08 } else { 0.88 };
                let buf = synth::drum(DrumKind::Kick, 0.40, sr, mode, velocity, 0.88 * energy, rng);
                bus.mix(Instrument::Drums, &buf, step_time(step), 0.0, 1.0);
            }
            if ctx.groove.snare[step] != 0 || (fill && matches!(step, 13 | 15)) {
                let velocity = if fill && step == 13 { 0.72 } else { 1.05 };
                let buf = synth::drum(
                    DrumKind::Snare,
                    0.28,
                    sr,
                    mode,
                    velocity,
                    0.80 * energy,
                    rng,
                );
                bus.mix(Instrument::Drums, &buf, step_time(step), 0.06, 1.0);
            }
        }
    }

    if plays(Instrument::Beats) {
        for step in 0..16 {
            if ctx.groove.hat[step] != 0 {
                let open = matches!(step, 2 | 6 | 10 | 14) && is_climax;
                let velocity = if open {
                    1.15
                } else if step % 4 == 0 {
                    0.95
                } else {
                    0.65
                };
                let length = if open { 0.16 } else { 0.12 };
                let buf = synth::drum(
                    DrumKind::Hat,
                    length,
                    sr,
                    mode,
                    velocity,
                    0.62 * energy,
                    rng,
                );
                let pan = if step % 2 == 0 { -0.28 } else { -0.16 };
                bus.mix(Instrument::Beats, &buf, step_time(step), pan, 1.0);
            }
            if ctx.groove.perc[step] != 0 || (bar.is_fill_bar && matches!(step, 11 | 13 | 15)) {
                let velocity = if step % 4 == 0 { 0.95 } else { 0.75 };
                let buf = synth::drum(DrumKind::Perc, 0.17, sr, mode, velocity, 0.60 * energy, rng);
                bus.mix(Instrument::Beats, &buf, step_time(step), 0.30, 1.0);
            }
        }
    }

    if plays(Instrument::Synths) {
        let pad = synth::pad_and_bass(&PadParams {
            duration: ctx.bar_sec * 0.98,
            chord_hz: &bar.chord_hz,
            bass_hz: bar.bass_hz,
            sample_rate: sr,
            brightness: ctx.brightness,
            synth_mode: mode,
            oversample: ctx.oversample,
            gain: 0.45 * energy,
        });
        bus.mix(Instrument::Synths, &pad, ctx.bar_start_sec, -0.16, 1.0);

        for step in 0..16 {
            if ctx.groove.arp_mask[step] == 0 {
                continue;
            }
            let hz = bar.arp_hz[(step + ctx.bar_idx) % bar.arp_hz.len()];
            let pluck = synth::karplus_strong(
                sixteenth * 2.8,
                hz,
                sr,
                ctx.pluck_damping,
                0.42 * energy,
                ctx.brightness * 0.45,
                rng,
            );
            let pan = if step % 2 == 0 { 0.26 } else { -0.22 };
            bus.mix(Instrument::Synths, &pluck, step_time(step), pan, 1.0);
        }

        for (idx, note) in bar.hook.iter().enumerate() {
            let chime = synth::hook_chime(
                note.beat_duration * ctx.beat_sec * 1.15,
                note.hz,
                sr,
                mode,
                0.44 * energy,
            );
            let lead_pan = if idx % 2 == 0 { -0.20 } else { 0.20 };
            let start = ctx.bar_start_sec + note.beat_offset * ctx.beat_sec;
            bus.mix(Instrument::Synths, &chime, start, lead_pan, 1.0);
            let echo = start + sixteenth * 3.0;
            if echo < ctx.bar_start_sec + ctx.bar_sec {
                bus.mix(Instrument::Synths, &chime, echo, -lead_pan * 1.6, 0.36);
            }
        }
    }

    if plays(Instrument::Orchestral) {
        let swell =
            is_climax || bar.section == super::composer::Section::Outro || mode == "imax_brass";
        let buf = synth::orchestral(
            ctx.bar_sec * 1.02,
            &bar.chord_hz,
            bar.bass_hz,
            sr,
            swell,
            0.58 * energy,
        );
        bus.mix(Instrument::Orchestral, &buf, ctx.bar_start_sec, 0.14, 1.0);
    }

    if plays(Instrument::Cinematic) {
        if bar.is_section_start || bar.accent {
            let boom = synth::cinematic_fx(
                FxKind::Boom,
                (ctx.bar_sec * 1.1).min(2.4),
                sr,
                0.84 * energy,
            );
            bus.mix(Instrument::Cinematic, &boom, ctx.bar_start_sec, 0.0, 1.0);
        }
        let builds = matches!(
            bar.section,
            super::composer::Section::Intro | super::composer::Section::Build
        );
        if bar.is_section_end && builds {
            let riser = synth::cinematic_fx(FxKind::Riser, ctx.bar_sec, sr, 0.58);
            bus.mix(Instrument::Cinematic, &riser, ctx.bar_start_sec, 0.0, 1.0);
        }
        if bar.is_section_start || bar.accent || (is_climax && ctx.bar_idx.is_multiple_of(2)) {
            let sparkle = synth::ear_candy_sparkle(
                (ctx.bar_sec * 0.75).min(1.6),
                &bar.chord_hz,
                sr,
                bar.is_section_end,
                0.32 * energy,
            );
            let pan = if ctx.bar_idx.is_multiple_of(2) {
                0.35
            } else {
                -0.35
            };
            bus.mix(
                Instrument::Cinematic,
                &sparkle,
                ctx.bar_start_sec + ctx.beat_sec * 0.5,
                pan,
                1.0,
            );
        }
    }
}

/// Instruments in stem order, for iterating alongside [`StemBus::into_stems`].
pub fn stem_order() -> [Instrument; 6] {
    ALL_INSTRUMENTS
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mixing_respects_bounds_and_pan() {
        let mut bus = StemBus::new(100, 1000, 1.0);
        bus.mix(Instrument::Synths, &[1.0; 50], 0.08, 0.9, 1.0);
        bus.mix(Instrument::Synths, &[1.0; 10], 5.0, 0.0, 1.0);
        let stems = bus.into_stems();
        let synths = &stems[Instrument::Synths.index()];
        assert_eq!(synths.left[79], 0.0);
        assert!(synths.right[80] > synths.left[80]);
        assert_eq!(synths.left[99], synths.left[80]);
    }
}
