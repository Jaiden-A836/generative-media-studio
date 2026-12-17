//! Diffused stereo reverb: pre-delay, four cascaded allpass diffusers and a
//! cross-coupled four-line-per-channel feedback delay network with air
//! absorption and slow modulation.

use std::f64::consts::TAU;

fn predelay_ms(quality: &str) -> f64 {
    match quality {
        "pocket_chiptune" => 8.0,
        "retro_16bit" => 12.0,
        "standard" => 18.0,
        "studio" => 24.0,
        "ultra" => 32.0,
        "concert_hall" => 36.0,
        "imax_master" => 38.0,
        "audiophile_pure" => 28.0,
        _ => 20.0,
    }
}

fn feedback(quality: &str) -> f64 {
    match quality {
        "standard" => 0.42,
        "studio" => 0.52,
        "ultra" => 0.62,
        "concert_hall" => 0.68,
        "imax_master" => 0.65,
        "audiophile_pure" => 0.48,
        "cassette_tape" => 0.45,
        "vinyl_warmth" => 0.48,
        "broadcast_radio" => 0.40,
        _ => 0.48,
    }
}

fn air_coefficient(quality: &str) -> f64 {
    match quality {
        "standard" => 0.28,
        "studio" => 0.22,
        "ultra" => 0.16,
        "concert_hall" => 0.14,
        "imax_master" => 0.15,
        "audiophile_pure" => 0.18,
        _ => 0.24,
    }
}

/// One allpass diffusion stage. The internal state is driven by the left
/// input; the right channel reads it one sample late for cross-channel
/// diffusion.
fn allpass_stage(left: &[f64], right: &[f64], delay: usize, gain: f64) -> (Vec<f64>, Vec<f64>) {
    let n = left.len();
    let mut state = vec![0.0; n];
    for i in 0..n {
        let feedback = if i >= delay { state[i - delay] } else { 0.0 };
        state[i] = (1.0 - gain * gain) * left[i] + gain * feedback;
    }
    let out_left = (0..n)
        .map(|i| -gain * left[i] + if i >= delay { state[i - delay] } else { 0.0 })
        .collect();
    let out_right = (0..n)
        .map(|i| -gain * right[i] + if i >= 1 { state[i - 1] } else { 0.0 })
        .collect();
    (out_left, out_right)
}

/// Mixes a reverb tail into `left` and `right` in place.
///
/// Does nothing when `wet` is negligible or the quality is `arcade`.
pub fn apply(left: &mut [f32], right: &mut [f32], sample_rate: u32, wet: f64, quality: &str) {
    if wet <= 0.001 || quality == "arcade" || left.is_empty() {
        return;
    }
    let n = left.len();
    let sr = f64::from(sample_rate);
    let scale = sr / 48_000.0;
    let predelay = ((predelay_ms(quality) * sr / 1000.0) as usize).max(1);

    let scaled = |d: usize, floor: usize| ((d as f64 * scale) as usize).max(floor);
    let ap_delays = [113, 229, 353, 461].map(|d| scaled(d, 2));
    let ap_gains = [0.62, 0.58, 0.55, 0.52];
    let fdn_left = [1559, 1871, 2341, 2953].map(|d| scaled(d, 4));
    let fdn_right = [1601, 1933, 2411, 3041].map(|d| scaled(d, 4));
    let feedback = feedback(quality);
    let air = air_coefficient(quality);
    let mod_depth = if matches!(quality, "ultra" | "concert_hall" | "imax_master") {
        0.0025
    } else {
        0.001
    };
    let mod_rate = 0.7 / sr;

    let wet_gain = (wet * 0.55).min(0.55);
    let dry_gain = 1.0 - wet_gain * 0.55;

    let mut in_left = vec![0.0_f64; n];
    let mut in_right = vec![0.0_f64; n];
    if predelay < n {
        for i in predelay..n {
            in_left[i] = f64::from(left[i - predelay]);
            in_right[i] = f64::from(right[i - predelay]);
        }
    }
    for (delay, gain) in ap_delays.iter().zip(ap_gains) {
        (in_left, in_right) = allpass_stage(&in_left, &in_right, *delay, gain);
    }

    let mut rings_l: Vec<Vec<f64>> = fdn_left.iter().map(|d| vec![0.0; *d]).collect();
    let mut rings_r: Vec<Vec<f64>> = fdn_right.iter().map(|d| vec![0.0; *d]).collect();
    let mut air_l = [0.0_f64; 4];
    let mut air_r = [0.0_f64; 4];

    for i in 0..n {
        let fb = (1.0 + mod_depth * (TAU * mod_rate * i as f64 * 0.37).sin()) * feedback;
        let drive_l = in_left[i] * 0.7;
        let drive_r = in_right[i] * 0.7;
        let (mut tail_l, mut tail_r) = (0.0, 0.0);
        for line in 0..4 {
            let slot_l = i % fdn_left[line];
            let slot_r = i % fdn_right[line];
            // Slots hold the value written exactly one delay length ago.
            let read_l = if i >= fdn_left[line] {
                rings_l[line][slot_l]
            } else {
                0.0
            };
            let read_r = if i >= fdn_right[line] {
                rings_r[line][slot_r]
            } else {
                0.0
            };
            air_l[line] = air * read_l + (1.0 - air) * air_l[line];
            air_r[line] = air * read_r + (1.0 - air) * air_r[line];
            let (damped_l, damped_r) = (air_l[line], air_r[line]);
            tail_l += damped_l;
            tail_r += damped_r;
            rings_l[line][slot_l] = drive_l + (damped_l * 0.6 + damped_r * 0.3) * fb;
            rings_r[line][slot_r] = drive_r + (damped_r * 0.6 + damped_l * 0.3) * fb;
        }
        left[i] = (f64::from(left[i]) * dry_gain + tail_l * 0.28 * wet_gain) as f32;
        right[i] = (f64::from(right[i]) * dry_gain + tail_r * 0.28 * wet_gain) as f32;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn impulse(n: usize) -> (Vec<f32>, Vec<f32>) {
        let mut l = vec![0.0; n];
        l[0] = 1.0;
        (l.clone(), l)
    }

    #[test]
    fn reverb_adds_a_tail_after_the_impulse() {
        let (mut l, mut r) = impulse(48_000);
        apply(&mut l, &mut r, 48_000, 0.5, "ultra");
        let tail: f32 = l[3000..].iter().map(|v| v.abs()).sum();
        assert!(tail > 0.01);
        assert!(l.iter().chain(r.iter()).all(|v| v.is_finite()));
    }

    #[test]
    fn reverb_decays() {
        let (mut l, mut r) = impulse(96_000);
        apply(&mut l, &mut r, 48_000, 0.6, "studio");
        let early: f32 = l[4000..24_000].iter().map(|v| v * v).sum();
        let late: f32 = l[72_000..].iter().map(|v| v * v).sum();
        assert!(late < early);
    }

    #[test]
    fn arcade_and_dry_are_untouched() {
        let (mut l, mut r) = impulse(2000);
        let original = l.clone();
        apply(&mut l, &mut r, 16_000, 0.5, "arcade");
        assert_eq!(l, original);
        apply(&mut l, &mut r, 16_000, 0.0, "ultra");
        assert_eq!(l, original);
    }
}
