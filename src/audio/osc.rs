//! Band-limited oscillators, envelopes and a state-variable filter shared by
//! every patch, drum and voice.

use std::f64::consts::TAU;

/// Polynomial band-limited step correction for a discontinuity at phase 0.
fn poly_blep(t: f64, dt: f64) -> f64 {
    if t < dt {
        let x = t / dt;
        x + x - x * x - 1.0
    } else if t > 1.0 - dt {
        let x = (t - 1.0) / dt;
        x * x + x + x + 1.0
    } else {
        0.0
    }
}

/// Phase-accumulating oscillator with selectable band-limited waveforms.
#[derive(Debug, Clone)]
pub struct Osc {
    phase: f64,
}

impl Osc {
    /// Starts at `phase` in `[0, 1)`.
    pub fn new(phase: f64) -> Self {
        Self {
            phase: phase.rem_euclid(1.0),
        }
    }

    /// Moves a phase accumulator forward by one sample and wraps it into 0 to 1.
    fn advance(&mut self, dt: f64) -> f64 {
        let t = self.phase;
        self.phase += dt;
        if self.phase >= 1.0 {
            self.phase -= 1.0;
        }
        t
    }

    /// Band-limited sawtooth in `[-1, 1]`.
    pub fn saw(&mut self, dt: f64) -> f64 {
        let t = self.advance(dt);
        2.0 * t - 1.0 - poly_blep(t, dt)
    }

    /// Band-limited pulse wave with duty cycle `width`.
    pub fn pulse(&mut self, dt: f64, width: f64) -> f64 {
        let t = self.advance(dt);
        let mut y = if t < width { 1.0 } else { -1.0 };
        y += poly_blep(t, dt);
        y -= poly_blep((t + 1.0 - width).rem_euclid(1.0), dt);
        y
    }

    /// Triangle wave in `[-1, 1]`.
    pub fn triangle(&mut self, dt: f64) -> f64 {
        let t = self.advance(dt);
        4.0 * (t - 0.5).abs() - 1.0
    }

    /// Sine wave in `[-1, 1]`.
    pub fn sine(&mut self, dt: f64) -> f64 {
        let t = self.advance(dt);
        (TAU * t).sin()
    }
}

/// Attack-decay-sustain envelope evaluated at time `t` for a note held for
/// `hold` seconds, followed by a release of `rel` seconds.
pub fn adsr(t: f64, hold: f64, a: f64, d: f64, s: f64, rel: f64) -> f64 {
    let held = |t: f64| -> f64 {
        if t < a {
            t / a.max(1e-5)
        } else if t < a + d {
            1.0 - (1.0 - s) * ((t - a) / d.max(1e-5))
        } else {
            s
        }
    };
    if t < hold {
        held(t)
    } else {
        let level = held(hold);
        let k = (t - hold) / rel.max(1e-5);
        if k >= 1.0 {
            0.0
        } else {
            level * (1.0 - k) * (1.0 - k)
        }
    }
}

/// Exponential decay `exp(-t / tau)`.
pub fn decay(t: f64, tau: f64) -> f64 {
    (-t / tau.max(1e-6)).exp()
}

/// Zero-delay-feedback state-variable filter with simultaneous outputs.
#[derive(Debug, Clone)]
pub struct Svf {
    ic1: f64,
    ic2: f64,
    sample_rate: f64,
}

/// Outputs of one [`Svf`] step.
#[derive(Debug, Clone, Copy)]
pub struct SvfOut {
    pub low: f64,
    pub band: f64,
    pub high: f64,
}

impl Svf {
    /// New filter at rest.
    pub fn new(sample_rate: f64) -> Self {
        Self {
            ic1: 0.0,
            ic2: 0.0,
            sample_rate,
        }
    }

    /// Processes one sample at `cutoff` Hz with resonance `q` (0.5 is flat).
    pub fn step(&mut self, x: f64, cutoff: f64, q: f64) -> SvfOut {
        let fc = cutoff.clamp(20.0, self.sample_rate * 0.45);
        let g = (std::f64::consts::PI * fc / self.sample_rate).tan();
        let k = 1.0 / q.max(0.3);
        let a1 = 1.0 / (1.0 + g * (g + k));
        let a2 = g * a1;
        let a3 = g * a2;
        let v3 = x - self.ic2;
        let v1 = a1 * self.ic1 + a2 * v3;
        let v2 = self.ic2 + a2 * self.ic1 + a3 * v3;
        self.ic1 = 2.0 * v1 - self.ic1;
        self.ic2 = 2.0 * v2 - self.ic2;
        SvfOut {
            low: v2,
            band: v1,
            high: x - k * v1 - v2,
        }
    }
}

/// Soft saturation with unity small-signal gain.
pub fn saturate(x: f64, drive: f64) -> f64 {
    let d = drive.max(0.05);
    (x * d).tanh() / d.tanh()
}

/// Fractional-delay chorus applied to a mono buffer.
pub fn chorus(
    samples: &[f64],
    sample_rate: u32,
    depth_ms: f64,
    rate_hz: f64,
    mix: f64,
) -> Vec<f64> {
    let sr = f64::from(sample_rate);
    let base = 0.012 * sr;
    let depth = depth_ms * 0.001 * sr;
    (0..samples.len())
        .map(|i| {
            let lfo = (TAU * rate_hz * i as f64 / sr).sin();
            let pos = i as f64 - (base + depth * lfo);
            let wet = if pos >= 0.0 {
                let lo = pos.floor() as usize;
                let frac = pos - lo as f64;
                let a = samples[lo.min(samples.len() - 1)];
                let b = samples[(lo + 1).min(samples.len() - 1)];
                a + (b - a) * frac
            } else {
                0.0
            };
            samples[i] * (1.0 - mix * 0.5) + wet * mix
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Checks that the saw wave never exceeds full scale and repeats at the requested pitch.
    #[test]
    fn saw_stays_bounded_and_has_expected_period() {
        let mut osc = Osc::new(0.0);
        let dt = 100.0 / 44_100.0;
        let samples: Vec<f64> = (0..4410).map(|_| osc.saw(dt)).collect();
        assert!(samples.iter().all(|s| s.abs() <= 1.2));
        let crossings = samples
            .windows(2)
            .filter(|w| w[0] > 0.0 && w[1] <= 0.0)
            .count();
        assert!((crossings as i32 - 10).abs() <= 1, "crossings {crossings}");
    }

    /// Checks that an envelope climbs after note-on and falls to silence after release.
    #[test]
    fn envelope_rises_and_releases_to_zero() {
        assert!(adsr(0.0, 1.0, 0.1, 0.1, 0.5, 0.2) < 0.01);
        assert!((adsr(0.1, 1.0, 0.1, 0.1, 0.5, 0.2) - 1.0).abs() < 1e-9);
        assert!((adsr(0.9, 1.0, 0.1, 0.1, 0.5, 0.2) - 0.5).abs() < 1e-9);
        assert_eq!(adsr(1.3, 1.0, 0.1, 0.1, 0.5, 0.2), 0.0);
    }

    /// Checks that the low-pass filter reduces high frequencies much more than low ones.
    #[test]
    fn lowpass_attenuates_high_frequencies() {
        let sr = 44_100.0;
        let energy = |hz: f64| -> f64 {
            let mut f = Svf::new(sr);
            let mut sum = 0.0;
            for i in 0..4410 {
                let x = (TAU * hz * f64::from(i) / sr).sin();
                let y = f.step(x, 800.0, 0.7).low;
                if i > 1000 {
                    sum += y * y;
                }
            }
            sum
        };
        assert!(energy(200.0) > 20.0 * energy(8000.0));
    }
}
