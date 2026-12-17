//! Visual effects drawn over a scene: portals, explosions, sparkles and more.

use std::f64::consts::TAU;

use super::cast::Color;
use super::draw::{Pen, WORLD_H, WORLD_W, mix, noise};

/// How long an effect lasts, in seconds.
pub fn duration(kind: &str) -> f64 {
    match kind {
        "portal" => 4.0,
        "explosion" => 1.1,
        "sparkle" | "hearts" | "stars" => 1.8,
        "flash" => 0.35,
        "confetti" => 2.4,
        "shake" => 0.9,
        _ => 1.0,
    }
}

/// Camera shake in world units at progress `p` of an effect, 0 to 1.
pub fn shake(kind: &str, p: f64) -> f64 {
    match kind {
        "shake" => 18.0 * (1.0 - p),
        "explosion" => 26.0 * (1.0 - p).powi(2),
        _ => 0.0,
    }
}

/// Draws an effect at progress `p` (0 to 1); `t` is absolute time for motion.
pub fn draw(pen: &mut Pen<'_>, kind: &str, p: f64, t: f64, accent: Color, focus: (f64, f64)) {
    match kind {
        "portal" => portal(pen, p, t, accent),
        "explosion" => explosion(pen, p, focus),
        "sparkle" => sparkle(pen, p, t, focus),
        "stars" => dizzy(pen, p, t, focus),
        "flash" => {
            let (x0, y0, x1, y1) = pen.view();
            pen.rect(x0, y0, x1, y1, [255, 255, 255], (1.0 - p).powi(2));
        }
        "confetti" => confetti(pen, p, t),
        "hearts" => hearts(pen, p, t, focus),
        _ => {}
    }
}

/// Draws a swirling portal that opens and closes.
fn portal(pen: &mut Pen<'_>, p: f64, t: f64, accent: Color) {
    let grow = (p / 0.12).min(1.0);
    let fade = ((1.0 - p) / 0.15).min(1.0);
    let (cx, cy) = (1230.0, 520.0);
    let (rx, ry) = (130.0 * grow, 200.0 * grow);
    let glow = mix(accent, [255, 255, 255], 0.2);
    for k in 0..4 {
        let f = f64::from(k);
        pen.ell(
            cx,
            cy,
            rx + 34.0 - f * 8.0,
            ry + 34.0 - f * 8.0,
            glow,
            0.08 * fade,
        );
    }
    pen.ell(cx, cy, rx, ry, mix(accent, [10, 10, 30], 0.75), 0.95 * fade);
    for arm in 0..4 {
        let mut prev: Option<(f64, f64)> = None;
        for i in 0..24 {
            let u = f64::from(i) / 23.0;
            let ang = t * 2.4 + f64::from(arm) * TAU / 4.0 + u * 5.0;
            let q = (cx + ang.cos() * rx * u, cy + ang.sin() * ry * u);
            if let Some(a) = prev {
                pen.line(
                    a,
                    q,
                    6.0 * (1.0 - u * 0.6),
                    mix(accent, [255, 255, 255], u * 0.6),
                );
            }
            prev = Some(q);
        }
    }
    pen.ring(cx, cy, rx.max(2.0), 10.0, accent, fade);
}

/// Draws a fireball with smoke and sparks.
fn explosion(pen: &mut Pen<'_>, p: f64, focus: (f64, f64)) {
    let (x, y) = (focus.0, focus.1 - 120.0);
    if p < 0.18 {
        let (x0, y0, x1, y1) = pen.view();
        pen.rect(x0, y0, x1, y1, [255, 248, 210], 0.8 * (1.0 - p / 0.18));
    }
    let r = 40.0 + 330.0 * (1.0 - (1.0 - p).powi(3));
    let a = (1.0 - p).clamp(0.0, 1.0);
    pen.ell(x, y, r, r * 0.85, [255, 120, 30], 0.9 * a);
    pen.ell(x, y, r * 0.72, r * 0.6, [255, 200, 60], a);
    pen.ell(x, y, r * 0.4, r * 0.34, [255, 250, 200], a);
    for k in 0..14u32 {
        let ang = TAU * f64::from(k) / 14.0 + noise(3, u64::from(k)) * 0.3;
        let (r0, r1) = (r * 0.8, r * (1.15 + 0.3 * noise(4, u64::from(k))));
        pen.line(
            (x + ang.cos() * r0, y + ang.sin() * r0),
            (x + ang.cos() * r1, y + ang.sin() * r1),
            14.0 * a,
            [255, 220, 90],
        );
    }
    for k in 0..6 {
        let ang = TAU * f64::from(k) / 6.0 + 0.3;
        let d = r * (0.9 + 0.2 * f64::from(k % 2));
        pen.ell(
            x + ang.cos() * d,
            y + ang.sin() * d - 40.0 * p,
            50.0 * p + 20.0,
            40.0 * p + 16.0,
            [90, 86, 96],
            0.55 * a,
        );
    }
}

/// Draws twinkling stars rising around a character.
fn sparkle(pen: &mut Pen<'_>, p: f64, t: f64, focus: (f64, f64)) {
    for i in 0..22u32 {
        let (u, v) = (noise(7, u64::from(i)), noise(8, u64::from(i)));
        let start = u * 0.5;
        let life = ((p - start) / 0.5).clamp(0.0, 1.0);
        if life <= 0.0 || life >= 1.0 {
            continue;
        }
        let x = focus.0 + (v - 0.5) * 520.0;
        let y = focus.1 - 100.0 - u * 380.0 - life * 40.0;
        let s = (life * std::f64::consts::PI).sin() * (12.0 + 14.0 * noise(9, u64::from(i)));
        let c = [255, 245, 160];
        pen.poly(
            &[
                (x, y - s),
                (x + s * 0.3, y - s * 0.3),
                (x + s, y),
                (x + s * 0.3, y + s * 0.3),
                (x, y + s),
                (x - s * 0.3, y + s * 0.3),
                (x - s, y),
                (x - s * 0.3, y - s * 0.3),
            ],
            c,
            0.95,
        );
        let _ = t;
    }
}

/// Draws spinning stars above a dizzy character.
fn dizzy(pen: &mut Pen<'_>, p: f64, t: f64, focus: (f64, f64)) {
    let fade = ((1.0 - p) / 0.2).min(1.0);
    for k in 0..4 {
        let ang = t * 5.0 + f64::from(k) * TAU / 4.0;
        let (x, y) = (
            focus.0 + ang.cos() * 70.0,
            focus.1 - 380.0 + ang.sin() * 18.0,
        );
        let s = 16.0;
        let pts: Vec<(f64, f64)> = (0..10)
            .map(|i| {
                let a = TAU * f64::from(i) / 10.0 - std::f64::consts::FRAC_PI_2;
                let r = if i % 2 == 0 { s } else { s * 0.45 };
                (x + a.cos() * r, y + a.sin() * r)
            })
            .collect();
        pen.poly(&pts, [255, 226, 70], fade);
    }
}

/// Draws falling confetti.
fn confetti(pen: &mut Pen<'_>, p: f64, t: f64) {
    let palette: [Color; 5] = [
        [255, 90, 110],
        [255, 210, 70],
        [90, 200, 255],
        [130, 230, 120],
        [200, 120, 250],
    ];
    for i in 0..60u32 {
        let (u, v) = (noise(12, u64::from(i)), noise(13, u64::from(i)));
        let x = u * WORLD_W + (t * 2.0 + v * 6.0).sin() * 30.0;
        let y = -40.0 + (p * 1.2 + v * 0.3) * (WORLD_H + 80.0) * (0.6 + 0.6 * u);
        if y > WORLD_H + 20.0 {
            continue;
        }
        let a = t * 4.0 + f64::from(i);
        pen.ell_rot(x, y, 10.0, 5.0, a, palette[(i % 5) as usize], 1.0);
    }
}

/// Draws hearts floating up from a character.
fn hearts(pen: &mut Pen<'_>, p: f64, t: f64, focus: (f64, f64)) {
    for i in 0..8u32 {
        let (u, v) = (noise(15, u64::from(i)), noise(16, u64::from(i)));
        let life = ((p - u * 0.4) / 0.6).clamp(0.0, 1.0);
        if life <= 0.0 || life >= 1.0 {
            continue;
        }
        let x = focus.0 + (v - 0.5) * 300.0 + (t * 3.0 + f64::from(i)).sin() * 14.0;
        let y = focus.1 - 200.0 - life * 260.0;
        let s = 18.0 + 10.0 * u;
        let a = 1.0 - life;
        pen.ell(x - s * 0.5, y, s * 0.55, s * 0.55, [255, 100, 140], a);
        pen.ell(x + s * 0.5, y, s * 0.55, s * 0.55, [255, 100, 140], a);
        pen.poly(
            &[
                (x - s * 1.0, y + s * 0.15),
                (x + s * 1.0, y + s * 0.15),
                (x, y + s * 1.2),
            ],
            [255, 100, 140],
            a,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::show::draw::Canvas;

    /// Checks that every effect draws at every stage without panicking.
    #[test]
    fn every_effect_draws_at_every_stage_without_panicking() {
        for kind in [
            "portal",
            "explosion",
            "sparkle",
            "stars",
            "flash",
            "confetti",
            "hearts",
            "shake",
            "unknown",
        ] {
            for step in 0..=10 {
                let p = f64::from(step) / 10.0;
                let mut cv = Canvas::new(160, 90);
                let mut pen = Pen::new(&mut cv, 800.0, 450.0, 1.0);
                draw(
                    &mut pen,
                    kind,
                    p,
                    p * duration(kind),
                    [120, 255, 120],
                    (800.0, 700.0),
                );
                assert!(shake(kind, p) >= 0.0);
            }
        }
    }

    /// Checks that an explosion lights up the scene.
    #[test]
    fn explosion_lights_up_the_scene() {
        let mut cv = Canvas::new(160, 90);
        cv.clear([0, 0, 0]);
        let mut pen = Pen::new(&mut cv, 800.0, 450.0, 1.0);
        draw(&mut pen, "explosion", 0.4, 0.4, [0, 0, 0], (800.0, 700.0));
        let lit = cv
            .downsample(1)
            .rgb
            .as_chunks::<3>()
            .0
            .iter()
            .filter(|p| p[0] > 200)
            .count();
        assert!(lit > 100, "{lit}");
    }
}
