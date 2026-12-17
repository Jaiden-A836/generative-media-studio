//! Synthesized cartoon sound effects.

use std::f64::consts::TAU;

use crate::rng::Rand;

/// Names of every effect.
pub const NAMES: [&str; 15] = [
    "boing", "pop", "whoosh", "zap", "portal", "boom", "ding", "squeak", "honk", "splash", "door",
    "cash", "sparkle", "crash", "magic",
];

/// Returns the level of an envelope with an attack and a decay.
fn env(t: f64, attack: f64, decay: f64) -> f64 {
    (t / attack.max(1e-4)).min(1.0) * (-t * decay).exp()
}

/// A noise source with a low-pass state.
struct Noise<'a> {
    rng: &'a mut Rand,
    lp: f64,
}

impl Noise<'_> {
    /// Returns white noise between minus one and one.
    fn white(&mut self) -> f64 {
        self.rng.uniform(-1.0, 1.0)
    }

    /// Returns low-pass filtered noise.
    fn low(&mut self, k: f64) -> f64 {
        let w = self.white();
        self.lp += (w - self.lp) * k;
        self.lp
    }
}

/// Renders a named effect as mono samples. Unknown names ring like a bell.
pub fn render(name: &str, sr: u32, rng: &mut Rand) -> Vec<f64> {
    let sr_f = f64::from(sr);
    let secs = match name {
        "boing" => 0.8,
        "pop" => 0.18,
        "whoosh" => 0.8,
        "zap" => 0.45,
        "portal" => 1.8,
        "boom" | "crash" => 1.3,
        "squeak" => 0.25,
        "honk" => 0.5,
        "splash" => 0.6,
        "door" => 0.45,
        "cash" => 0.7,
        "sparkle" | "magic" => 1.2,
        _ => 1.2,
    };
    let n = (secs * sr_f) as usize;
    let mut noise = Noise { rng, lp: 0.0 };
    let mut phase = 0.0_f64;
    let mut phase2 = 0.0_f64;
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let t = i as f64 / sr_f;
        let u = t / secs;
        let sample = match name {
            "boing" => {
                let f = 170.0
                    + 90.0 * (TAU * 7.0 * t).sin() * (-2.5 * t).exp()
                    + 260.0 * (-6.0 * t).exp();
                phase += TAU * f / sr_f;
                (phase.sin() + 0.35 * (2.0 * phase).sin()) * env(t, 0.003, 4.2)
            }
            "pop" => {
                let f = 900.0 * (-30.0 * t).exp() + 160.0;
                phase += TAU * f / sr_f;
                phase.sin() * env(t, 0.001, 24.0) + noise.white() * 0.4 * (-200.0 * t).exp()
            }
            "whoosh" => {
                let k = 0.04 + 0.5 * (u * std::f64::consts::PI).sin().powi(2);
                noise.low(k) * 3.0 * (u * std::f64::consts::PI).sin().powi(2)
            }
            "zap" => {
                let f = 2400.0 * (-9.0 * t).exp() + 120.0;
                phase += TAU * f / sr_f;
                let saw = (phase / TAU).fract() * 2.0 - 1.0;
                saw * env(t, 0.002, 7.0)
            }
            "portal" => {
                let wob = (TAU * 3.2 * t).sin();
                let f = 180.0 + 120.0 * wob + 380.0 * u;
                phase += TAU * f / sr_f;
                phase2 += TAU * (f * 1.51 + 6.0) / sr_f;
                let fade = (u * 6.0).min(1.0) * (1.0 - u).powf(0.6);
                (phase.sin() * 0.6 + phase2.sin() * 0.4 + noise.low(0.2) * 0.5) * fade
            }
            "boom" | "crash" => {
                let f = 62.0 * (-1.8 * t).exp() + 34.0;
                phase += TAU * f / sr_f;
                let rumble = noise.low(if name == "boom" { 0.05 } else { 0.4 });
                (phase.sin() * 0.9 + rumble * 1.6) * env(t, 0.004, 3.0)
            }
            "ding" => {
                ((TAU * 1318.5 * t).sin()
                    + 0.5 * (TAU * 1975.5 * t).sin()
                    + 0.2 * (TAU * 3136.0 * t).sin())
                    * env(t, 0.002, 4.0)
            }
            "squeak" => {
                let f = 1500.0 + 800.0 * (t / secs) + 90.0 * (TAU * 30.0 * t).sin();
                phase += TAU * f / sr_f;
                phase.sin() * env(t, 0.01, 6.0)
            }
            "honk" => {
                phase += TAU * 330.0 / sr_f;
                phase2 += TAU * 415.0 / sr_f;
                let sq = |p: f64| if p.sin() >= 0.0 { 1.0 } else { -1.0 };
                (sq(phase) + sq(phase2))
                    * 0.4
                    * env(t, 0.01, 3.0)
                    * if t < 0.35 {
                        1.0
                    } else {
                        (1.0 - (t - 0.35) / 0.15).max(0.0)
                    }
            }
            "splash" => {
                let w = noise.white();
                noise.lp += (w - noise.lp) * 0.7;
                (w - noise.lp) * env(t, 0.004, 6.0) * 1.5 + noise.low(0.1) * 0.5 * env(t, 0.01, 8.0)
            }
            "door" => {
                phase += TAU * (110.0 * (-12.0 * t).exp() + 60.0) / sr_f;
                phase.sin() * env(t, 0.002, 12.0) + noise.white() * 0.5 * (-300.0 * t).exp()
            }
            "cash" => {
                let t2 = (t - 0.12).max(0.0);
                ((TAU * 2093.0 * t).sin() * env(t, 0.001, 10.0))
                    + (TAU * 3136.0 * t2).sin()
                        * env(t2, 0.001, 8.0)
                        * f64::from(u8::from(t >= 0.12))
            }
            "sparkle" | "magic" => {
                let mut s = 0.0;
                for k in 0..6 {
                    let start = f64::from(k) * 0.09;
                    let tt = (t - start).max(0.0);
                    let f = 1500.0 * 1.26f64.powi(k);
                    s += (TAU * f * tt).sin()
                        * env(tt, 0.002, 7.0)
                        * f64::from(u8::from(t >= start))
                        * 0.5;
                }
                s
            }
            _ => ((TAU * 880.0 * t).sin() + 0.4 * (TAU * 1320.0 * t).sin()) * env(t, 0.002, 4.0),
        };
        out.push(sample);
    }
    let peak = out.iter().fold(0.0_f64, |a, s| a.max(s.abs())).max(1e-9);
    let fade = (0.01 * sr_f) as usize;
    let len = out.len();
    for (i, s) in out.iter_mut().enumerate() {
        *s *= 0.8 / peak;
        if i + fade > len {
            *s *= (len - i) as f64 / fade as f64;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Checks that every effect is audible, bounded and repeatable.
    #[test]
    fn every_effect_is_audible_bounded_and_deterministic() {
        for name in NAMES.iter().chain(&["mystery"]) {
            let a = render(name, 22_050, &mut Rand::new(5));
            let b = render(name, 22_050, &mut Rand::new(5));
            assert_eq!(a, b, "{name} is not deterministic");
            let peak = a.iter().fold(0.0_f64, |m, s| m.max(s.abs()));
            assert!((0.7..=0.81).contains(&peak), "{name} peak {peak}");
            assert!(a.len() > 2000, "{name} too short");
            assert!(
                a.last().is_some_and(|s| s.abs() < 0.05),
                "{name} ends abruptly"
            );
        }
    }

    /// Checks that a boom is lower in pitch than a ding.
    #[test]
    fn boom_is_lower_than_ding() {
        let centroid = |x: &[f64]| {
            let crossings = x.windows(2).filter(|w| w[0] * w[1] < 0.0).count();
            crossings as f64 / x.len() as f64
        };
        let boom = render("boom", 22_050, &mut Rand::new(1));
        let ding = render("ding", 22_050, &mut Rand::new(1));
        assert!(centroid(&boom) < centroid(&ding));
    }
}
