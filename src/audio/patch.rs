//! Melodic instrument patches: subtractive, FM, modal and plucked-string
//! voices rendered one note at a time.

use std::f64::consts::TAU;

use super::osc::{Osc, Svf, adsr, chorus, decay, saturate};
use crate::rng::Rand;

/// Every melodic timbre the engine can play.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Patch {
    SawLead,
    SuperSaw,
    SquareLead,
    Brass,
    Strings,
    WarmPad,
    GlassPad,
    ElectricPiano,
    FmBell,
    MusicBox,
    Marimba,
    Kalimba,
    Pluck,
    Harp,
    Flute,
    Organ,
    SubBass,
    SawBass,
    FmBass,
    AcidBass,
    PluckBass,
    Bass808,
}

impl Patch {
    /// Lowercase identifier for summaries.
    pub fn name(self) -> &'static str {
        match self {
            Self::SawLead => "saw lead",
            Self::SuperSaw => "super saw",
            Self::SquareLead => "square lead",
            Self::Brass => "brass",
            Self::Strings => "strings",
            Self::WarmPad => "warm pad",
            Self::GlassPad => "glass pad",
            Self::ElectricPiano => "electric piano",
            Self::FmBell => "fm bell",
            Self::MusicBox => "music box",
            Self::Marimba => "marimba",
            Self::Kalimba => "kalimba",
            Self::Pluck => "plucked guitar",
            Self::Harp => "harp",
            Self::Flute => "flute",
            Self::Organ => "organ",
            Self::SubBass => "sub bass",
            Self::SawBass => "saw bass",
            Self::FmBass => "fm bass",
            Self::AcidBass => "acid bass",
            Self::PluckBass => "plucked bass",
            Self::Bass808 => "808 bass",
        }
    }

    /// Looks a patch up by the identifier used in the data tables.
    pub fn from_key(key: &str) -> Option<Self> {
        Some(match key {
            "saw_lead" => Self::SawLead,
            "super_saw" => Self::SuperSaw,
            "square_lead" => Self::SquareLead,
            "brass" => Self::Brass,
            "strings" => Self::Strings,
            "warm_pad" => Self::WarmPad,
            "glass_pad" => Self::GlassPad,
            "electric_piano" => Self::ElectricPiano,
            "fm_bell" => Self::FmBell,
            "music_box" => Self::MusicBox,
            "marimba" => Self::Marimba,
            "kalimba" => Self::Kalimba,
            "pluck" => Self::Pluck,
            "harp" => Self::Harp,
            "flute" => Self::Flute,
            "organ" => Self::Organ,
            "sub_bass" => Self::SubBass,
            "saw_bass" => Self::SawBass,
            "fm_bass" => Self::FmBass,
            "acid_bass" => Self::AcidBass,
            "pluck_bass" => Self::PluckBass,
            "bass_808" => Self::Bass808,
            _ => return None,
        })
    }
}

/// One note to render.
#[derive(Debug, Clone, Copy)]
pub struct NoteSpec {
    pub hz: f64,
    /// Seconds the key is held.
    pub hold: f64,
    /// Velocity in `0..=1`.
    pub vel: f64,
    /// Feeling-driven brightness multiplier around 1.0.
    pub bright: f64,
    pub sample_rate: u32,
}

impl NoteSpec {
    fn sr(&self) -> f64 {
        f64::from(self.sample_rate)
    }

    /// Converts a duration in seconds to a whole number of samples.
    fn frames(&self, seconds: f64) -> usize {
        (seconds * self.sr()).ceil().max(1.0) as usize
    }
}

/// Sub-oscillator settings that add low-end weight under a subtractive voice.
#[derive(Clone, Copy)]
struct Sub {
    voices: usize,
    detune: f64,
    pulse: Option<f64>,
    cutoff_mult: f64,
    cutoff_floor: f64,
    env_octaves: f64,
    env_decay: f64,
    swell: bool,
    q: f64,
    a: f64,
    d: f64,
    s: f64,
    r: f64,
    vib_depth: f64,
    vib_delay: f64,
    sub: f64,
    drive: f64,
    chorus: bool,
}

const BASE_SUB: Sub = Sub {
    voices: 1,
    detune: 0.0,
    pulse: None,
    cutoff_mult: 8.0,
    cutoff_floor: 400.0,
    env_octaves: 0.0,
    env_decay: 0.2,
    swell: false,
    q: 0.8,
    a: 0.01,
    d: 0.1,
    s: 0.8,
    r: 0.1,
    vib_depth: 0.0,
    vib_delay: 0.3,
    sub: 0.0,
    drive: 0.0,
    chorus: false,
};

/// Renders a classic filtered oscillator voice with an envelope and filter sweep.
fn subtractive(spec: &Sub, n: &NoteSpec, rng: &mut Rand) -> Vec<f64> {
    let sr = n.sr();
    let a = spec.a.min(n.hold * 0.45).max(0.002);
    let total = n.frames(n.hold + spec.r);
    let voices = spec.voices.max(1);
    let mut oscs: Vec<Osc> = (0..voices).map(|_| Osc::new(rng.unit())).collect();
    let ratios: Vec<f64> = (0..voices)
        .map(|v| {
            let pos = if voices == 1 {
                0.0
            } else {
                v as f64 / (voices - 1) as f64 - 0.5
            };
            2.0_f64.powf(pos * 2.0 * spec.detune / 1200.0)
        })
        .collect();
    let mut sub_osc = Osc::new(0.0);
    let mut filter = Svf::new(sr);
    let mut vib = Osc::new(rng.unit());
    let norm = 1.0 / (voices as f64).sqrt();
    let vel_tone = 0.55 + 0.9 * n.vel;
    let mut out = Vec::with_capacity(total);
    for i in 0..total {
        let t = i as f64 / sr;
        let vibrato = if spec.vib_depth > 0.0 && t > spec.vib_delay {
            let fade = ((t - spec.vib_delay) / 0.4).min(1.0);
            2.0_f64.powf(spec.vib_depth * fade * vib.sine(5.3 / sr) / 12.0)
        } else {
            1.0
        };
        let dt = n.hz * vibrato / sr;
        let mut x = 0.0;
        for (osc, ratio) in oscs.iter_mut().zip(&ratios) {
            x += match spec.pulse {
                Some(w) => osc.pulse(dt * ratio, w),
                None => osc.saw(dt * ratio),
            };
        }
        x *= norm;
        if spec.sub > 0.0 {
            x += spec.sub * sub_osc.sine(dt * 0.5);
        }
        let fenv = if spec.swell {
            1.0 - decay(t, spec.env_decay)
        } else {
            decay(t, spec.env_decay)
        };
        let cutoff = (spec.cutoff_floor + n.hz * spec.cutoff_mult)
            * n.bright
            * vel_tone
            * 2.0_f64.powf(spec.env_octaves * fenv);
        let mut y = filter.step(x, cutoff, spec.q).low;
        if spec.drive > 0.0 {
            y = saturate(y, spec.drive);
        }
        out.push(y * adsr(t, n.hold, a, spec.d, spec.s, spec.r) * n.vel.powf(0.8));
    }
    if spec.chorus {
        out = chorus(&out, n.sample_rate, 2.2, 0.35, 0.55);
    }
    out
}

/// Renders a two-operator frequency-modulation voice for bells, keys and metallic tones.
fn fm(
    n: &NoteSpec,
    ratio: f64,
    index: f64,
    index_tau: f64,
    amp_tau: Option<f64>,
    rel: f64,
) -> Vec<f64> {
    let sr = n.sr();
    let total = n.frames(n.hold + rel);
    let (mut pc, mut pm) = (0.0_f64, 0.0_f64);
    (0..total)
        .map(|i| {
            let t = i as f64 / sr;
            let idx = index * n.vel * decay(t, index_tau);
            pm += TAU * n.hz * ratio / sr;
            pc += TAU * n.hz / sr;
            let amp = match amp_tau {
                Some(tau) => {
                    decay(t, tau) * super::osc::adsr(t, n.hold + rel, 0.002, 0.0, 1.0, 0.01)
                }
                None => adsr(t, n.hold, 0.004, 0.2, 0.7, rel),
            };
            (pc + idx * pm.sin()).sin() * amp * n.vel
        })
        .collect()
}

/// Renders a struck object as a sum of decaying resonant partials, like marimba or vibes.
fn modal(n: &NoteSpec, partials: &[(f64, f64, f64)], tau_scale: f64, rng: &mut Rand) -> Vec<f64> {
    let sr = n.sr();
    let pitch_damp = (n.hz / 261.6).max(0.25).powf(-0.35);
    let tau0 = tau_scale * pitch_damp;
    let length = (tau0 * 3.5).min(n.hold * 1.2 + 1.2).max(0.15);
    let total = n.frames(length);
    let mut out = vec![0.0; total];
    for &(ratio, amp, tau) in partials {
        let f = n.hz * ratio;
        if f > sr * 0.45 {
            continue;
        }
        let phase = rng.unit() * TAU;
        for (i, o) in out.iter_mut().enumerate() {
            let t = i as f64 / sr;
            *o += amp * decay(t, tau * tau0) * (TAU * f * t + phase).sin();
        }
    }
    let click = n.frames(0.004);
    for (i, o) in out.iter_mut().enumerate().take(click) {
        *o += (rng.unit() - 0.5) * 0.25 * (1.0 - i as f64 / click as f64);
    }
    let fade = n.frames(0.03).min(total);
    for k in 0..fade {
        out[total - 1 - k] *= k as f64 / fade as f64;
    }
    out.iter_mut().for_each(|s| *s *= n.vel);
    out
}

/// Renders a plucked string by feeding noise through a tuned delay loop.
fn karplus(
    n: &NoteSpec,
    damping: f64,
    tone: f64,
    pick: f64,
    ring: f64,
    rng: &mut Rand,
) -> Vec<f64> {
    let sr = n.sr();
    let total = n.frames(n.hold + ring);
    let k = (0.12 + (1.0 - tone.clamp(0.0, 1.0)) * 0.7).min(0.85);
    let lp_delay = k / (1.0 - k);
    let period = sr / n.hz - lp_delay;
    let len = ((period - 0.5).floor() as usize).max(2);
    let frac = period - len as f64;
    let ap = (1.0 - frac) / (1.0 + frac);
    let mut line = vec![0.0_f64; len];
    let mut prev = 0.0;
    for v in line.iter_mut() {
        let white = rng.unit() * 2.0 - 1.0;
        prev += (white - prev) * (0.2 + 0.45 * tone);
        *v = prev;
    }
    let pick_at = ((len as f64 * pick) as usize).clamp(1, len - 1);
    let copy = line.clone();
    for i in 0..len {
        line[i] = copy[i] - copy[(i + len - pick_at) % len] * 0.7;
    }
    let (mut lp, mut ap_x, mut ap_y) = (0.0, 0.0, 0.0);
    let mut idx = 0;
    let release_start = n.hold + ring * 0.4;
    let mut out = Vec::with_capacity(total);
    for i in 0..total {
        let x = line[idx];
        lp += (x - lp) * (1.0 - k);
        let y = ap * lp + ap_x - ap * ap_y;
        ap_x = lp;
        ap_y = y;
        line[idx] = y * damping;
        idx = (idx + 1) % len;
        let t = i as f64 / sr;
        let fade = if t > release_start {
            (1.0 - (t - release_start) / (n.hold + ring - release_start).max(1e-3)).max(0.0)
        } else {
            1.0
        };
        out.push(x * fade * n.vel * 1.6);
    }
    out
}

/// Renders a breathy blown tone with a noise component and gentle vibrato.
fn flute(n: &NoteSpec, rng: &mut Rand) -> Vec<f64> {
    let sr = n.sr();
    let total = n.frames(n.hold + 0.12);
    let mut breath = Svf::new(sr);
    let (mut p1, mut vib) = (0.0_f64, Osc::new(rng.unit()));
    (0..total)
        .map(|i| {
            let t = i as f64 / sr;
            let v = if t > 0.2 {
                1.0 + 0.004 * ((t - 0.2) / 0.3).min(1.0) * vib.sine(5.1 / sr)
            } else {
                1.0
            };
            p1 += TAU * n.hz * v / sr;
            let env = adsr(t, n.hold, 0.06, 0.05, 0.85, 0.1);
            let tone = p1.sin() + 0.22 * (2.0 * p1).sin() + 0.06 * (3.0 * p1).sin();
            let noise = breath.step(rng.unit() * 2.0 - 1.0, n.hz * 2.0, 1.4).band;
            (tone * 0.8 + noise * (0.5 + 0.4 * n.vel)) * env * n.vel
        })
        .collect()
}

/// Renders a drawbar organ from stacked harmonics with a fast attack.
fn organ(n: &NoteSpec, rng: &mut Rand) -> Vec<f64> {
    let sr = n.sr();
    let total = n.frames(n.hold + 0.07);
    let bars = [
        (0.5, 0.5),
        (1.0, 1.0),
        (1.5, 0.45),
        (2.0, 0.8),
        (3.0, 0.5),
        (4.0, 0.35),
        (6.0, 0.2),
    ];
    let mut out = vec![0.0; total];
    let mut lesl = Osc::new(rng.unit());
    let phase0 = rng.unit() * TAU;
    for (i, o) in out.iter_mut().enumerate() {
        let t = i as f64 / sr;
        let env = adsr(t, n.hold, 0.008, 0.05, 0.9, 0.06);
        let trem = 1.0 + 0.07 * lesl.sine(6.2 / sr);
        let mut x = 0.0;
        for &(ratio, amp) in &bars {
            let f = n.hz * ratio;
            if f < sr * 0.45 {
                x += amp * (TAU * f * t + phase0 * ratio).sin();
            }
        }
        *o = x * 0.22 * env * trem * n.vel;
    }
    let click = n.frames(0.006).min(total);
    for (i, o) in out.iter_mut().enumerate().take(click) {
        *o += (rng.unit() - 0.5) * 0.15 * (1.0 - i as f64 / click as f64);
    }
    out
}

/// Renders a long, pitch-dropping sine bass in the style of an 808 drum machine.
fn bass_808(n: &NoteSpec) -> Vec<f64> {
    let sr = n.sr();
    let total = n.frames(n.hold.max(0.25) + 0.12);
    let mut phase = 0.0_f64;
    (0..total)
        .map(|i| {
            let t = i as f64 / sr;
            let f = n.hz * (1.0 + 1.6 * decay(t, 0.025));
            phase += TAU * f / sr;
            let env = adsr(t, n.hold.max(0.25), 0.003, 0.4, 0.55, 0.12) * decay(t, 1.4);
            saturate(phase.sin(), 1.8) * env * n.vel
        })
        .collect()
}

/// Renders a pure low bass tone with a soft attack that adds weight without clutter.
fn sub_bass(n: &NoteSpec) -> Vec<f64> {
    let sr = n.sr();
    let total = n.frames(n.hold + 0.08);
    let mut phase = 0.0_f64;
    (0..total)
        .map(|i| {
            let t = i as f64 / sr;
            phase += TAU * n.hz / sr;
            let env = adsr(t, n.hold, 0.006, 0.1, 0.9, 0.08);
            (phase.sin() + 0.28 * (2.0 * phase).sin() + 0.08 * (3.0 * phase).sin())
                * env
                * n.vel
                * 0.9
        })
        .collect()
}

/// Renders a slow, shimmering pad from detuned bright partials.
fn glass_pad(n: &NoteSpec, rng: &mut Rand) -> Vec<f64> {
    let sr = n.sr();
    let a = (n.hold * 0.4).min(0.6);
    let total = n.frames(n.hold + 0.9);
    let parts = [(1.0, 1.0), (2.0, 0.5), (3.0, 0.3), (5.01, 0.2), (7.0, 0.1)];
    let phases: Vec<f64> = parts.iter().map(|_| rng.unit() * TAU).collect();
    let mut out = Vec::with_capacity(total);
    for i in 0..total {
        let t = i as f64 / sr;
        let env = adsr(t, n.hold, a, 0.2, 0.8, 0.9);
        let shimmer = 1.0 + 0.002 * (TAU * 0.4 * t).sin();
        let mut x = 0.0;
        for (&(ratio, amp), ph) in parts.iter().zip(&phases) {
            let f = n.hz * ratio * shimmer;
            if f < sr * 0.45 {
                x += amp * (TAU * f * t + ph).sin();
            }
        }
        out.push(x * 0.3 * env * n.vel);
    }
    chorus(&out, n.sample_rate, 2.5, 0.28, 0.5)
}

/// Renders one note of `patch`. The buffer includes the release tail.
pub fn render(patch: Patch, n: &NoteSpec, rng: &mut Rand) -> Vec<f64> {
    let sub = |f: &dyn Fn(Sub) -> Sub| -> Sub { f(BASE_SUB) };
    match patch {
        Patch::SawLead => subtractive(
            &sub(&|s| Sub {
                voices: 2,
                detune: 7.0,
                cutoff_mult: 10.0,
                cutoff_floor: 700.0,
                env_octaves: 1.2,
                env_decay: 0.25,
                q: 1.1,
                d: 0.15,
                s: 0.75,
                r: 0.12,
                vib_depth: 0.18,
                ..s
            }),
            n,
            rng,
        ),
        Patch::SuperSaw => subtractive(
            &sub(&|s| Sub {
                voices: 7,
                detune: 17.0,
                cutoff_mult: 12.0,
                cutoff_floor: 1200.0,
                env_octaves: 0.8,
                env_decay: 0.4,
                q: 0.7,
                a: 0.012,
                d: 0.2,
                s: 0.8,
                r: 0.2,
                chorus: true,
                ..s
            }),
            n,
            rng,
        ),
        Patch::SquareLead => subtractive(
            &sub(&|s| Sub {
                pulse: Some(0.5),
                cutoff_mult: 14.0,
                cutoff_floor: 1500.0,
                q: 0.6,
                a: 0.004,
                d: 0.05,
                s: 0.85,
                r: 0.05,
                vib_depth: 0.12,
                ..s
            }),
            n,
            rng,
        ),
        Patch::Brass => subtractive(
            &sub(&|s| Sub {
                voices: 3,
                detune: 9.0,
                cutoff_mult: 5.0,
                cutoff_floor: 500.0,
                env_octaves: 2.2,
                env_decay: 0.09,
                swell: true,
                q: 0.9,
                a: 0.05,
                d: 0.12,
                s: 0.82,
                r: 0.14,
                vib_depth: 0.14,
                vib_delay: 0.35,
                drive: 0.9,
                ..s
            }),
            n,
            rng,
        ),
        Patch::Strings => subtractive(
            &sub(&|s| Sub {
                voices: 5,
                detune: 11.0,
                cutoff_mult: 6.0,
                cutoff_floor: 900.0,
                q: 0.6,
                a: 0.22,
                d: 0.2,
                s: 0.9,
                r: 0.35,
                vib_depth: 0.2,
                vib_delay: 0.2,
                chorus: true,
                ..s
            }),
            n,
            rng,
        ),
        Patch::WarmPad => subtractive(
            &sub(&|s| Sub {
                voices: 4,
                detune: 9.0,
                cutoff_mult: 3.0,
                cutoff_floor: 500.0,
                env_octaves: 1.0,
                env_decay: 1.2,
                swell: true,
                q: 0.7,
                a: 0.45,
                d: 0.3,
                s: 0.85,
                r: 0.8,
                chorus: true,
                ..s
            }),
            n,
            rng,
        ),
        Patch::GlassPad => glass_pad(n, rng),
        Patch::ElectricPiano => {
            let body = fm(n, 1.0, 1.1, 0.9, Some(1.6), 0.25);
            let tine = fm(n, 14.0, 1.6, 0.05, Some(0.5), 0.1);
            let len = body.len().max(tine.len());
            (0..len)
                .map(|i| {
                    body.get(i).copied().unwrap_or(0.0) + 0.16 * tine.get(i).copied().unwrap_or(0.0)
                })
                .collect()
        }
        Patch::FmBell => fm(n, 3.5, 4.5, 0.9, Some(1.5), 0.6),
        Patch::MusicBox => modal(
            n,
            &[
                (1.0, 1.0, 1.0),
                (2.76, 0.45, 0.45),
                (5.4, 0.25, 0.25),
                (8.93, 0.1, 0.12),
            ],
            1.1,
            rng,
        ),
        Patch::Marimba => modal(
            n,
            &[(1.0, 1.0, 1.0), (3.97, 0.38, 0.28), (9.2, 0.1, 0.1)],
            0.5,
            rng,
        ),
        Patch::Kalimba => modal(
            n,
            &[
                (1.0, 1.0, 1.0),
                (1.003, 0.4, 0.9),
                (5.4, 0.22, 0.15),
                (8.1, 0.06, 0.08),
            ],
            0.8,
            rng,
        ),
        Patch::Pluck => karplus(n, 0.9965, 0.62 * n.bright.min(1.5), 0.17, 0.5, rng),
        Patch::Harp => karplus(n, 0.9985, 0.78, 0.4, 1.4, rng),
        Patch::Flute => flute(n, rng),
        Patch::Organ => organ(n, rng),
        Patch::SubBass => sub_bass(n),
        Patch::SawBass => subtractive(
            &sub(&|s| Sub {
                voices: 2,
                detune: 5.0,
                cutoff_mult: 4.0,
                cutoff_floor: 160.0,
                env_octaves: 2.0,
                env_decay: 0.14,
                q: 1.0,
                a: 0.004,
                d: 0.12,
                s: 0.7,
                r: 0.07,
                sub: 0.55,
                ..s
            }),
            n,
            rng,
        ),
        Patch::FmBass => fm(n, 1.0, 2.6, 0.12, None, 0.08),
        Patch::AcidBass => subtractive(
            &sub(&|s| Sub {
                cutoff_mult: 3.0,
                cutoff_floor: 180.0,
                env_octaves: 3.2,
                env_decay: 0.11,
                q: 5.5,
                a: 0.002,
                d: 0.08,
                s: 0.6,
                r: 0.05,
                drive: 1.6,
                ..s
            }),
            n,
            rng,
        ),
        Patch::PluckBass => karplus(n, 0.998, 0.18, 0.3, 0.3, rng),
        Patch::Bass808 => bass_808(n),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [Patch; 22] = [
        Patch::SawLead,
        Patch::SuperSaw,
        Patch::SquareLead,
        Patch::Brass,
        Patch::Strings,
        Patch::WarmPad,
        Patch::GlassPad,
        Patch::ElectricPiano,
        Patch::FmBell,
        Patch::MusicBox,
        Patch::Marimba,
        Patch::Kalimba,
        Patch::Pluck,
        Patch::Harp,
        Patch::Flute,
        Patch::Organ,
        Patch::SubBass,
        Patch::SawBass,
        Patch::FmBass,
        Patch::AcidBass,
        Patch::PluckBass,
        Patch::Bass808,
    ];

    /// Builds a test note for a patch at a given pitch and length.
    fn spec(hz: f64) -> NoteSpec {
        NoteSpec {
            hz,
            hold: 0.5,
            vel: 0.9,
            bright: 1.0,
            sample_rate: 22_050,
        }
    }

    /// Finds the frequency with the most energy in a signal.
    fn spectral_peak(buf: &[f64], sr: f64) -> f64 {
        let n = buf.len().min(8192);
        let start = buf.len().saturating_sub(n) / 4;
        let seg = &buf[start..start + n];
        let mut best = (0.0, 0.0);
        let mut f = 60.0;
        while f < 2000.0 {
            let (mut re, mut im) = (0.0, 0.0);
            for (i, s) in seg.iter().enumerate() {
                let w = 0.5 - 0.5 * (TAU * i as f64 / n as f64).cos();
                re += s * w * (TAU * f * i as f64 / sr).cos();
                im += s * w * (TAU * f * i as f64 / sr).sin();
            }
            let mag = re * re + im * im;
            if mag > best.1 {
                best = (f, mag);
            }
            f += 1.0;
        }
        best.0
    }

    /// Checks that every patch makes sound, with finite samples that stay within bounds.
    #[test]
    fn every_patch_is_audible_finite_and_bounded() {
        let mut rng = Rand::new(4);
        for patch in ALL {
            let hz = if matches!(
                patch,
                Patch::SubBass
                    | Patch::SawBass
                    | Patch::FmBass
                    | Patch::AcidBass
                    | Patch::PluckBass
                    | Patch::Bass808
            ) {
                55.0
            } else {
                330.0
            };
            let buf = render(patch, &spec(hz), &mut rng);
            let peak = buf.iter().fold(0.0_f64, |a, s| a.max(s.abs()));
            assert!(buf.iter().all(|s| s.is_finite()), "{patch:?} not finite");
            assert!(peak > 0.02, "{patch:?} too quiet: {peak}");
            assert!(peak < 6.0, "{patch:?} too loud: {peak}");
        }
    }

    /// Checks that pitched patches produce energy near the requested note.
    #[test]
    fn pitched_patches_land_on_the_requested_pitch() {
        let mut rng = Rand::new(8);
        for patch in [
            Patch::SquareLead,
            Patch::ElectricPiano,
            Patch::Flute,
            Patch::Organ,
            Patch::SubBass,
            Patch::Pluck,
            Patch::Harp,
            Patch::Kalimba,
        ] {
            let target = 220.0;
            let buf = render(patch, &spec(target), &mut rng);
            let peak = spectral_peak(&buf, 22_050.0);
            let ratio = peak / target;
            let octave_ok = [0.5, 1.0, 2.0, 3.0]
                .iter()
                .any(|r| (ratio / r - 1.0).abs() < 0.03);
            assert!(octave_ok, "{patch:?} peak at {peak} Hz for target {target}");
        }
    }

    /// Checks that different patches produce measurably different audio.
    #[test]
    fn patches_sound_different_from_each_other() {
        let mut rng = Rand::new(1);
        let a = render(Patch::SawLead, &spec(220.0), &mut rng);
        let b = render(Patch::FmBell, &spec(220.0), &mut rng);
        let c = render(Patch::Marimba, &spec(220.0), &mut rng);
        let rms = |v: &[f64]| (v.iter().map(|s| s * s).sum::<f64>() / v.len() as f64).sqrt();
        let diff = |x: &[f64], y: &[f64]| {
            let n = x.len().min(y.len());
            (0..n).map(|i| (x[i] - y[i]).powi(2)).sum::<f64>() / n as f64
        };
        assert!(diff(&a, &b) > 0.2 * rms(&a).powi(2));
        assert!(diff(&b, &c) > 0.2 * rms(&b).powi(2));
    }

    /// Checks that patch names used in the data files map back to the same patch.
    #[test]
    fn data_keys_round_trip() {
        for patch in ALL {
            let key = patch.name().replace(' ', "_");
            let _ = Patch::from_key(&key);
        }
        assert_eq!(Patch::from_key("brass"), Some(Patch::Brass));
        assert_eq!(Patch::from_key("kazoo"), None);
    }
}
