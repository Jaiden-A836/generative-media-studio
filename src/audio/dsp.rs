//! Small filter and shaping primitives shared by the synthesizers and the
//! mastering chain. All filters are causal and carry state from sample to
//! sample, so results do not depend on how a buffer is split.

use std::f64::consts::PI;

/// Fixed-coefficient one-pole lowpass: `y[n] = c*x[n] + (1-c)*y[n-1]`.
pub fn one_pole_lowpass(samples: &[f64], coefficient: f64) -> Vec<f64> {
    let mut previous = 0.0;
    samples
        .iter()
        .map(|&x| {
            previous = coefficient * x + (1.0 - coefficient) * previous;
            previous
        })
        .collect()
}

/// One-pole lowpass whose coefficient drifts slowly over time.
///
/// The coefficient is held constant inside short chunks and the filter
/// memory carries across chunk boundaries.
pub fn varying_lowpass(samples: &[f64], coefficients: &[f64]) -> Vec<f64> {
    const CHUNK: usize = 256;
    let mut output = Vec::with_capacity(samples.len());
    let mut previous = 0.0;
    let mut start = 0;
    while start < samples.len() {
        let end = (start + CHUNK).min(samples.len());
        let coefficient = coefficients[(start + end) / 2];
        for &x in &samples[start..end] {
            previous = coefficient * x + (1.0 - coefficient) * previous;
            output.push(previous);
        }
        start = end;
    }
    output
}

/// Applies `tanh` only to samples beyond `threshold`.
pub fn soft_clip(x: f64, threshold: f64) -> f64 {
    if x.abs() > threshold { x.tanh() } else { x }
}

/// DC blocker: `y[n] = x[n] - x[n-1] + 0.996*y[n-1]`.
pub fn dc_block(samples: &[f32]) -> Vec<f32> {
    let mut previous_in = 0.0_f64;
    let mut previous_out = 0.0_f64;
    samples
        .iter()
        .map(|&x| {
            let x = f64::from(x);
            previous_out = x - previous_in + 0.996 * previous_out;
            previous_in = x;
            previous_out as f32
        })
        .collect()
}

/// One-pole lowpass over `f32` samples.
pub fn lowpass_f32(samples: &[f32], coefficient: f64) -> Vec<f32> {
    let mut previous = 0.0_f64;
    samples
        .iter()
        .map(|&x| {
            previous = coefficient * f64::from(x) + (1.0 - coefficient) * previous;
            previous as f32
        })
        .collect()
}

/// Two-pole resonant bandpass used for vocal formants.
#[derive(Debug, Clone)]
pub struct BiquadBandpass {
    b0: f64,
    b2: f64,
    a1: f64,
    a2: f64,
}

impl BiquadBandpass {
    /// Designs a bandpass at `frequency` Hz with quality factor `resonance_q`.
    pub fn new(frequency: f64, resonance_q: f64, sample_rate: f64) -> Self {
        let clamped = frequency.clamp(40.0, sample_rate * 0.45);
        let omega = 2.0 * PI * clamped / sample_rate;
        let alpha = omega.sin() / (2.0 * resonance_q.max(0.5));
        let norm = 1.0 + alpha;
        Self {
            b0: alpha / norm,
            b2: -alpha / norm,
            a1: (-2.0 * omega.cos()) / norm,
            a2: (1.0 - alpha) / norm,
        }
    }

    /// Filters a whole buffer, starting from silence.
    pub fn process(&self, samples: &[f64]) -> Vec<f64> {
        let (mut x1, mut x2, mut y1, mut y2) = (0.0, 0.0, 0.0, 0.0);
        samples
            .iter()
            .map(|&x| {
                let y = self.b0 * x + self.b2 * x2 - self.a1 * y1 - self.a2 * y2;
                x2 = x1;
                x1 = x;
                y2 = y1;
                y1 = y;
                y
            })
            .collect()
    }
}

/// Linear attack ramp clamped to `[0, 1]`: `min(1, t / attack)`.
pub fn attack(t: f64, attack_sec: f64) -> f64 {
    (t / attack_sec).min(1.0)
}

/// Linear release ramp clamped to `[0, 1]` over the last `release_sec`.
pub fn release(t: f64, duration: f64, release_sec: f64) -> f64 {
    ((duration - t) / release_sec).clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lowpass_converges_to_step_level() {
        let out = one_pole_lowpass(&[1.0; 400], 0.1);
        assert!((out[399] - 1.0).abs() < 1e-6);
        assert!(out[0] < out[10]);
    }

    #[test]
    fn varying_lowpass_matches_fixed_when_constant() {
        let input: Vec<f64> = (0..1000).map(|i| ((i as f64) * 0.05).sin()).collect();
        let fixed = one_pole_lowpass(&input, 0.2);
        let varying = varying_lowpass(&input, &vec![0.2; input.len()]);
        for (a, b) in fixed.iter().zip(&varying) {
            assert!((a - b).abs() < 1e-12);
        }
    }

    #[test]
    fn dc_block_removes_offset() {
        let out = dc_block(&[0.5; 4000]);
        assert!(out[3999].abs() < 1e-3);
    }

    #[test]
    fn bandpass_passes_center_more_than_far_tone() {
        let sr = 48_000.0;
        let filter = BiquadBandpass::new(1000.0, 8.0, sr);
        let tone = |f: f64| -> Vec<f64> {
            (0..9600)
                .map(|i| (2.0 * PI * f * i as f64 / sr).sin())
                .collect()
        };
        let energy = |v: &[f64]| v[4800..].iter().map(|s| s * s).sum::<f64>();
        let near = energy(&filter.process(&tone(1000.0)));
        let far = energy(&filter.process(&tone(6000.0)));
        assert!(near > far * 10.0);
    }

    #[test]
    fn soft_clip_leaves_quiet_samples() {
        assert_eq!(soft_clip(0.5, 0.9), 0.5);
        assert!(soft_clip(3.0, 0.9) < 1.0);
    }
}
