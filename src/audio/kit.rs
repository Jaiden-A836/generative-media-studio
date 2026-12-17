//! Synthesized drum and percussion kits.

use std::f64::consts::TAU;

use super::osc::{Svf, decay, saturate};
use crate::rng::Rand;

/// A complete set of drum sounds with its own character.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kit {
    Acoustic,
    Electro,
    Eight08,
    LoFi,
    Tribal,
    Orchestral,
    Chip,
    Industrial,
}

impl Kit {
    /// Display name used in summaries.
    pub fn name(self) -> &'static str {
        match self {
            Self::Acoustic => "acoustic kit",
            Self::Electro => "electro kit",
            Self::Eight08 => "808 kit",
            Self::LoFi => "lo-fi kit",
            Self::Tribal => "hand drums",
            Self::Orchestral => "concert percussion",
            Self::Chip => "chip drums",
            Self::Industrial => "industrial kit",
        }
    }

    /// Looks a kit up by its data-table key.
    pub fn from_key(key: &str) -> Option<Self> {
        Some(match key {
            "acoustic" => Self::Acoustic,
            "electro" => Self::Electro,
            "808" => Self::Eight08,
            "lofi" => Self::LoFi,
            "tribal" => Self::Tribal,
            "orchestral" => Self::Orchestral,
            "chip" => Self::Chip,
            "industrial" => Self::Industrial,
            _ => return None,
        })
    }
}

/// One struck sound.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Piece {
    Kick,
    Snare,
    Clap,
    Rim,
    HatClosed,
    HatOpen,
    Ride,
    Crash,
    Tom(f64),
    Shaker,
    Tambourine,
    Conga(f64),
    Wood,
    Cowbell,
}

/// Converts a duration in seconds to a whole number of samples.
fn frames(sr: u32, seconds: f64) -> usize {
    (seconds * f64::from(sr)).ceil().max(1.0) as usize
}

/// Renders a sine tone whose pitch sweeps from a start to an end frequency.
fn sweep_tone(sr: u32, len: f64, f0: f64, f1: f64, sweep_tau: f64, amp_tau: f64) -> Vec<f64> {
    let rate = f64::from(sr);
    let mut phase = 0.0;
    (0..frames(sr, len))
        .map(|i| {
            let t = i as f64 / rate;
            let f = f1 + (f0 - f1) * decay(t, sweep_tau);
            phase += TAU * f / rate;
            phase.sin() * decay(t, amp_tau)
        })
        .collect()
}

/// Returns high-pass filtered noise for crisp percussive texture.
fn noise_hp(sr: u32, len: f64, cutoff: f64, tau: f64, rng: &mut Rand) -> Vec<f64> {
    let rate = f64::from(sr);
    let mut filter = Svf::new(rate);
    (0..frames(sr, len))
        .map(|i| {
            let t = i as f64 / rate;
            filter.step(rng.unit() * 2.0 - 1.0, cutoff, 0.7).high * decay(t, tau)
        })
        .collect()
}

/// Returns band-pass filtered noise around a centre frequency.
fn noise_bp(sr: u32, len: f64, center: f64, q: f64, tau: f64, rng: &mut Rand) -> Vec<f64> {
    let rate = f64::from(sr);
    let mut filter = Svf::new(rate);
    (0..frames(sr, len))
        .map(|i| {
            let t = i as f64 / rate;
            filter.step(rng.unit() * 2.0 - 1.0, center, q).band * decay(t, tau) * 2.0
        })
        .collect()
}

/// Renders the inharmonic ring of cymbals and hats by summing detuned square waves.
fn metallic(sr: u32, len: f64, base: &[f64], tau: f64, hp: f64) -> Vec<f64> {
    let rate = f64::from(sr);
    let mut filter = Svf::new(rate);
    (0..frames(sr, len))
        .map(|i| {
            let t = i as f64 / rate;
            let mut x = 0.0;
            for f in base {
                x += if (TAU * f * t).sin() >= 0.0 {
                    1.0
                } else {
                    -1.0
                };
            }
            filter.step(x / base.len() as f64, hp, 0.9).high * decay(t, tau)
        })
        .collect()
}

/// Mixes a sound into a buffer at an offset and gain.
fn add(dst: &mut Vec<f64>, src: &[f64], gain: f64, offset: usize) {
    if dst.len() < offset + src.len() {
        dst.resize(offset + src.len(), 0.0);
    }
    for (i, s) in src.iter().enumerate() {
        dst[offset + i] += s * gain;
    }
}

/// Applies a simple low-pass filter to a buffer.
fn lowpass(buf: &mut [f64], coeff: f64) {
    let mut y = 0.0;
    for s in buf.iter_mut() {
        y += (*s - y) * coeff;
        *s = y;
    }
}

const M808: [f64; 6] = [263.0, 400.0, 421.0, 474.0, 587.0, 845.0];
const METAL_HI: [f64; 6] = [2150.0, 3050.0, 3500.0, 4400.0, 5300.0, 6900.0];

/// Renders a kick drum with the weight and decay of the chosen kit.
fn kick(kit: Kit, sr: u32, rng: &mut Rand) -> Vec<f64> {
    match kit {
        Kit::Acoustic => {
            let mut out = sweep_tone(sr, 0.35, 135.0, 52.0, 0.03, 0.09);
            add(&mut out, &noise_hp(sr, 0.01, 1800.0, 0.003, rng), 0.35, 0);
            out
        }
        Kit::Electro => {
            let mut out = sweep_tone(sr, 0.45, 175.0, 47.0, 0.02, 0.15);
            out.iter_mut().for_each(|s| *s = saturate(*s * 1.3, 1.4));
            add(&mut out, &noise_hp(sr, 0.008, 3000.0, 0.002, rng), 0.45, 0);
            out
        }
        Kit::Eight08 => {
            let mut out = sweep_tone(sr, 0.9, 108.0, 38.0, 0.035, 0.42);
            out.iter_mut().for_each(|s| *s = saturate(*s, 1.7));
            out
        }
        Kit::LoFi => {
            let mut out = sweep_tone(sr, 0.35, 118.0, 56.0, 0.035, 0.1);
            lowpass(&mut out, 0.28);
            out
        }
        Kit::Tribal => {
            let mut out = sweep_tone(sr, 0.6, 98.0, 64.0, 0.04, 0.17);
            add(
                &mut out,
                &sweep_tone(sr, 0.4, 156.0, 102.0, 0.03, 0.08),
                0.4,
                0,
            );
            add(&mut out, &noise_bp(sr, 0.03, 900.0, 1.0, 0.01, rng), 0.3, 0);
            out
        }
        Kit::Orchestral => {
            let mut out = sweep_tone(sr, 1.1, 82.0, 70.0, 0.15, 0.55);
            add(
                &mut out,
                &sweep_tone(sr, 0.8, 105.0, 105.0, 0.1, 0.35),
                0.4,
                0,
            );
            add(
                &mut out,
                &sweep_tone(sr, 0.6, 140.0, 140.0, 0.1, 0.22),
                0.22,
                0,
            );
            add(
                &mut out,
                &noise_bp(sr, 0.05, 700.0, 0.8, 0.015, rng),
                0.35,
                0,
            );
            out
        }
        Kit::Chip => {
            let rate = f64::from(sr);
            let mut phase = 0.0;
            (0..frames(sr, 0.22))
                .map(|i| {
                    let t = i as f64 / rate;
                    phase += TAU * (40.0 + 110.0 * decay(t, 0.04)) / rate;
                    (if phase.sin() >= 0.0 { 0.8 } else { -0.8 }) * decay(t, 0.07)
                })
                .collect()
        }
        Kit::Industrial => {
            let mut out = sweep_tone(sr, 0.4, 150.0, 40.0, 0.025, 0.12);
            out.iter_mut().for_each(|s| *s = saturate(*s * 2.5, 3.5));
            add(&mut out, &noise_hp(sr, 0.03, 2500.0, 0.008, rng), 0.5, 0);
            out
        }
    }
}

/// Renders a snare drum as a tuned body plus noise rattle.
fn snare(kit: Kit, sr: u32, rng: &mut Rand) -> Vec<f64> {
    match kit {
        Kit::Acoustic => {
            let mut out = sweep_tone(sr, 0.2, 200.0, 185.0, 0.02, 0.07);
            add(
                &mut out,
                &sweep_tone(sr, 0.15, 335.0, 330.0, 0.02, 0.04),
                0.4,
                0,
            );
            add(&mut out, &noise_hp(sr, 0.3, 1400.0, 0.1, rng), 0.75, 0);
            add(
                &mut out,
                &noise_bp(sr, 0.3, 5200.0, 0.6, 0.09, rng),
                0.35,
                0,
            );
            out
        }
        Kit::Electro => {
            let mut out = sweep_tone(sr, 0.2, 260.0, 215.0, 0.015, 0.06);
            add(&mut out, &noise_hp(sr, 0.3, 1800.0, 0.14, rng), 0.95, 0);
            out.iter_mut().for_each(|s| *s = saturate(*s, 1.3));
            out
        }
        Kit::Eight08 => {
            let mut out = sweep_tone(sr, 0.25, 190.0, 175.0, 0.02, 0.09);
            add(&mut out, &noise_hp(sr, 0.2, 2200.0, 0.07, rng), 0.7, 0);
            out
        }
        Kit::LoFi => {
            let mut out = sweep_tone(sr, 0.25, 185.0, 170.0, 0.02, 0.08);
            add(&mut out, &noise_hp(sr, 0.25, 1200.0, 0.09, rng), 0.6, 0);
            lowpass(&mut out, 0.32);
            out
        }
        Kit::Tribal => {
            let mut out = sweep_tone(sr, 0.25, 280.0, 240.0, 0.02, 0.11);
            add(&mut out, &noise_bp(sr, 0.1, 2400.0, 0.9, 0.03, rng), 0.5, 0);
            out
        }
        Kit::Orchestral => {
            let mut out = sweep_tone(sr, 0.4, 175.0, 165.0, 0.03, 0.14);
            add(&mut out, &noise_hp(sr, 0.5, 1000.0, 0.22, rng), 0.8, 0);
            out
        }
        Kit::Chip => {
            let mut hold = 0.0;
            (0..frames(sr, 0.16))
                .map(|i| {
                    if i % 6 == 0 {
                        hold = rng.unit() * 2.0 - 1.0;
                    }
                    hold * decay(i as f64 / f64::from(sr), 0.05)
                })
                .collect()
        }
        Kit::Industrial => {
            let mut out = noise_hp(sr, 0.35, 900.0, 0.16, rng);
            add(
                &mut out,
                &sweep_tone(sr, 0.2, 220.0, 170.0, 0.02, 0.07),
                0.6,
                0,
            );
            out.iter_mut().for_each(|s| *s = saturate(*s * 2.0, 3.0));
            out
        }
    }
}

/// Renders a hand clap as several short noise bursts and a tail.
fn clap(sr: u32, rng: &mut Rand) -> Vec<f64> {
    let mut out = Vec::new();
    for k in 0..4 {
        let burst = noise_bp(sr, 0.03, 1250.0, 0.9, 0.006, rng);
        add(&mut out, &burst, 0.7, frames(sr, 0.009 * f64::from(k)));
    }
    add(
        &mut out,
        &noise_bp(sr, 0.3, 1150.0, 0.8, 0.09, rng),
        0.8,
        frames(sr, 0.03),
    );
    out
}

/// Renders a closed or open hi-hat.
fn hat(kit: Kit, open: bool, sr: u32, rng: &mut Rand) -> Vec<f64> {
    let (len, tau) = if open { (0.45, 0.14) } else { (0.09, 0.022) };
    let tau = match kit {
        Kit::Acoustic if open => 0.2,
        Kit::LoFi => tau * 1.2,
        Kit::Chip => tau * 0.8,
        _ => tau,
    };
    match kit {
        Kit::Chip => noise_hp(sr, len, 6000.0, tau, rng),
        Kit::Acoustic | Kit::LoFi | Kit::Tribal | Kit::Orchestral => {
            let mut out = noise_hp(sr, len, 7200.0, tau, rng);
            add(
                &mut out,
                &metallic(sr, len, &METAL_HI, tau * 0.9, 6500.0),
                0.3,
                0,
            );
            if kit == Kit::LoFi {
                lowpass(&mut out, 0.45);
            }
            out
        }
        Kit::Electro | Kit::Eight08 | Kit::Industrial => {
            let mut out = metallic(sr, len, &M808, tau, 7000.0);
            add(
                &mut out,
                &noise_hp(sr, len, 9000.0, tau * 0.8, rng),
                0.35,
                0,
            );
            out
        }
    }
}

/// Renders a crash or ride cymbal with a long metallic decay.
fn cymbal(crash: bool, sr: u32, rng: &mut Rand) -> Vec<f64> {
    let (len, tau) = if crash { (2.2, 0.55) } else { (1.6, 0.35) };
    let mut out = noise_hp(sr, len, 5500.0, tau, rng);
    add(&mut out, &metallic(sr, len, &METAL_HI, tau, 4500.0), 0.5, 0);
    if !crash {
        add(
            &mut out,
            &sweep_tone(sr, 0.6, 3300.0, 3300.0, 0.1, 0.18),
            0.15,
            0,
        );
    }
    out
}

/// Renders one drum hit. Output peaks near `vel`.
pub fn hit(kit: Kit, piece: Piece, vel: f64, sr: u32, rng: &mut Rand) -> Vec<f64> {
    let mut out = match piece {
        Piece::Kick => kick(kit, sr, rng),
        Piece::Snare => snare(kit, sr, rng),
        Piece::Clap => clap(sr, rng),
        Piece::Rim => {
            let mut out = sweep_tone(sr, 0.06, 1750.0, 1700.0, 0.01, 0.008);
            add(
                &mut out,
                &noise_bp(sr, 0.05, 3500.0, 1.0, 0.006, rng),
                0.5,
                0,
            );
            out
        }
        Piece::HatClosed => hat(kit, false, sr, rng),
        Piece::HatOpen => hat(kit, true, sr, rng),
        Piece::Ride => cymbal(false, sr, rng),
        Piece::Crash => cymbal(true, sr, rng),
        Piece::Tom(hz) => {
            let mut out = sweep_tone(sr, 0.5, hz * 1.5, hz, 0.04, 0.16);
            add(
                &mut out,
                &noise_bp(sr, 0.02, 1500.0, 1.0, 0.006, rng),
                0.25,
                0,
            );
            out
        }
        Piece::Shaker => {
            let rate = f64::from(sr);
            let mut filter = Svf::new(rate);
            (0..frames(sr, 0.14))
                .map(|i| {
                    let t = i as f64 / rate;
                    filter.step(rng.unit() * 2.0 - 1.0, 6500.0, 1.1).band
                        * (t / 0.012).min(1.0)
                        * decay(t, 0.04)
                        * 1.6
                })
                .collect()
        }
        Piece::Tambourine => {
            let mut out = metallic(sr, 0.35, &METAL_HI, 0.09, 5000.0);
            add(&mut out, &noise_hp(sr, 0.3, 7000.0, 0.07, rng), 0.5, 0);
            out
        }
        Piece::Conga(hz) => {
            let mut out = sweep_tone(sr, 0.3, hz * 1.35, hz, 0.02, 0.1);
            add(
                &mut out,
                &noise_bp(sr, 0.04, 1600.0, 1.2, 0.01, rng),
                0.35,
                0,
            );
            out
        }
        Piece::Wood => {
            let mut out = sweep_tone(sr, 0.12, 1800.0, 1780.0, 0.01, 0.022);
            add(
                &mut out,
                &sweep_tone(sr, 0.1, 2900.0, 2900.0, 0.01, 0.015),
                0.4,
                0,
            );
            out
        }
        Piece::Cowbell => {
            let rate = f64::from(sr);
            let mut filter = Svf::new(rate);
            (0..frames(sr, 0.4))
                .map(|i| {
                    let t = i as f64 / rate;
                    let sq = |f: f64| {
                        if (TAU * f * t).sin() >= 0.0 {
                            1.0
                        } else {
                            -1.0
                        }
                    };
                    filter.step(0.5 * (sq(562.0) + sq(845.0)), 1400.0, 1.6).band
                        * (decay(t, 0.015) * 0.7 + decay(t, 0.12) * 0.3)
                        * 2.0
                })
                .collect()
        }
    };
    let peak = out.iter().fold(0.0_f64, |a, s| a.max(s.abs()));
    if peak > 1e-9 {
        let gain = vel / peak * 0.9;
        out.iter_mut().for_each(|s| *s *= gain);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const KITS: [Kit; 8] = [
        Kit::Acoustic,
        Kit::Electro,
        Kit::Eight08,
        Kit::LoFi,
        Kit::Tribal,
        Kit::Orchestral,
        Kit::Chip,
        Kit::Industrial,
    ];

    /// Checks that every piece of every kit is finite and peaks at a sensible level.
    #[test]
    fn every_kit_piece_is_finite_and_normalised() {
        let mut rng = Rand::new(3);
        let pieces = [
            Piece::Kick,
            Piece::Snare,
            Piece::Clap,
            Piece::Rim,
            Piece::HatClosed,
            Piece::HatOpen,
            Piece::Ride,
            Piece::Crash,
            Piece::Tom(120.0),
            Piece::Shaker,
            Piece::Tambourine,
            Piece::Conga(200.0),
            Piece::Wood,
            Piece::Cowbell,
        ];
        for kit in KITS {
            for piece in pieces {
                let buf = hit(kit, piece, 1.0, 22_050, &mut rng);
                assert!(!buf.is_empty());
                assert!(buf.iter().all(|s| s.is_finite()), "{kit:?} {piece:?}");
                let peak = buf.iter().fold(0.0_f64, |a, s| a.max(s.abs()));
                assert!((0.5..=1.0).contains(&peak), "{kit:?} {piece:?} peak {peak}");
            }
        }
    }

    /// Checks that kits differ in how long their low end rings.
    #[test]
    fn kits_differ_in_low_end_decay() {
        let mut rng = Rand::new(5);
        let mut tail = |kit| {
            let b = hit(kit, Piece::Kick, 1.0, 22_050, &mut rng);
            b[b.len() / 2..].iter().map(|s| s * s).sum::<f64>()
        };
        let long = tail(Kit::Eight08);
        let short = tail(Kit::Acoustic);
        assert!(long > 20.0 * short);
    }
}
