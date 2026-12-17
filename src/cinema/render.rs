//! Perspective renderer: procedural sets, rim-lit silhouettes, volumetric
//! glow, depth fog, weather, vignette, film grain and widescreen letterbox,
//! all projected through a pinhole camera with look-at, lens and Dutch roll.

use std::thread;

use super::camera::{CameraMove, CameraRig, ShotType};
use super::raster::{Frame, Rgb};
use super::story::{Episode, Placement, ShotBeat};
use crate::registry::cinema::{Environment, Palette, RenderQuality, Weather, cinema};
use crate::rng::Rand;

type V3 = [f64; 3];

fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
fn scale(a: V3, s: f64) -> V3 {
    [a[0] * s, a[1] * s, a[2] * s]
}
fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: V3, b: V3) -> V3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
fn normalize(a: V3) -> V3 {
    let n = dot(a, a).sqrt();
    scale(a, 1.0 / if n > 1e-6 { n } else { 1.0 })
}
fn lerp(a: V3, b: V3, t: f64) -> V3 {
    add(scale(a, 1.0 - t), scale(b, t))
}
fn mix(a: Rgb, b: Rgb, t: f64) -> Rgb {
    std::array::from_fn(|i| (f64::from(a[i]) * (1.0 - t) + f64::from(b[i]) * t) as u8)
}

/// Camera frame and lens for one instant.
struct View {
    pos: V3,
    right: V3,
    up: V3,
    forward: V3,
    width: f64,
    height: f64,
    focal: f64,
}

impl View {
    fn new(
        pos: V3,
        look_at: V3,
        dutch_deg: f64,
        fov_deg: f64,
        width: usize,
        height: usize,
    ) -> Self {
        let forward = normalize(sub(look_at, pos));
        let right = normalize(cross(forward, [0.0, 1.0, 0.0]));
        let up = cross(right, forward);
        let (right, up) = if dutch_deg.abs() > 1e-3 {
            let (s, c) = dutch_deg.to_radians().sin_cos();
            (
                add(scale(right, c), scale(up, s)),
                add(scale(right, -s), scale(up, c)),
            )
        } else {
            (right, up)
        };
        let w = width as f64;
        Self {
            pos,
            right,
            up,
            forward,
            width: w,
            height: height as f64,
            focal: (w * 0.5) / (fov_deg.to_radians() * 0.5).tan(),
        }
    }

    /// Projects a world point to `(screen x, screen y, depth)`.
    fn project(&self, point: V3) -> (f64, f64, f64) {
        let rel = sub(point, self.pos);
        let (cx, cy, cz) = (
            dot(rel, self.right),
            dot(rel, self.up),
            dot(rel, self.forward),
        );
        let safe = cz.max(0.2);
        (
            self.width * 0.5 + cx / safe * self.focal,
            self.height * 0.5 - cy / safe * self.focal,
            cz,
        )
    }

    fn depth(&self, point: V3) -> f64 {
        dot(sub(point, self.pos), self.forward)
    }
}

/// An axis-aligned building, pillar, mesa or rib.
#[derive(Debug, Clone, Copy)]
struct WorldBox {
    x: f64,
    z: f64,
    w: f64,
    h: f64,
    d: f64,
    windows: bool,
}

fn world_boxes(environment: Environment, seed: u64) -> Vec<WorldBox> {
    let mut rng = Rand::new(seed);
    let mut boxes = Vec::new();
    let side = |i: usize| if i.is_multiple_of(2) { -1.0 } else { 1.0 };
    match environment {
        Environment::CyberCity => {
            for i in 0..28 {
                boxes.push(WorldBox {
                    x: side(i) * rng.uniform(4.5, 22.0),
                    z: rng.uniform(5.0, 46.0),
                    w: rng.uniform(2.2, 5.2),
                    h: rng.uniform(6.0, 24.0),
                    d: rng.uniform(2.2, 5.2),
                    windows: true,
                });
            }
        }
        Environment::RuinedCitadel => {
            for i in 0..20 {
                boxes.push(WorldBox {
                    x: side(i) * rng.uniform(4.0, 14.0),
                    z: 4.0 + (i / 2) as f64 * 3.8,
                    w: 1.4,
                    h: rng.uniform(5.5, 13.5),
                    d: 1.4,
                    windows: false,
                });
            }
        }
        Environment::CanyonRidge => {
            for i in 0..18 {
                boxes.push(WorldBox {
                    x: side(i) * rng.uniform(6.0, 26.0),
                    z: rng.uniform(8.0, 48.0),
                    w: rng.uniform(5.0, 11.0),
                    h: rng.uniform(4.0, 14.0),
                    d: rng.uniform(4.0, 8.0),
                    windows: false,
                });
            }
        }
        Environment::MistForest => {
            for _ in 0..34 {
                let x = rng.uniform(-18.0, 18.0);
                let z = rng.uniform(6.0, 42.0);
                if x.abs() < 3.2 && z < 13.0 {
                    continue;
                }
                boxes.push(WorldBox {
                    x,
                    z,
                    w: 0.55,
                    h: rng.uniform(8.0, 18.0),
                    d: 0.55,
                    windows: false,
                });
            }
        }
        Environment::BrutalistCorridor | Environment::OrbitalDeck => {
            for i in 0..16 {
                for s in [-1.0, 1.0] {
                    boxes.push(WorldBox {
                        x: s * 5.2,
                        z: 4.0 + i as f64 * 2.8,
                        w: 1.1,
                        h: 9.0,
                        d: 0.9,
                        windows: i % 2 == 0,
                    });
                }
            }
        }
    }
    boxes
}

fn draw_box(frame: &mut Frame, b: &WorldBox, view: &View, pal: &Palette) {
    let (hw, hd) = (b.w * 0.5, b.d * 0.5);
    let corners = [
        [b.x - hw, 0.0, b.z - hd],
        [b.x + hw, 0.0, b.z - hd],
        [b.x + hw, b.h, b.z - hd],
        [b.x - hw, b.h, b.z - hd],
    ];
    let p: Vec<(f64, f64, f64)> = corners.iter().map(|c| view.project(*c)).collect();
    if p.iter().map(|q| q.2).fold(f64::INFINITY, f64::min) <= 0.6 {
        return;
    }
    let avg_z = p.iter().map(|q| q.2).sum::<f64>() / 4.0;
    let fog_t = ((avg_z - 6.0) / 40.0).clamp(0.0, 0.82);
    let fill = mix(pal.silhouette, pal.fog, fog_t);
    let edge: Rgb = std::array::from_fn(|i| {
        (f64::from(pal.accent[i]) * (0.28 * (1.0 - fog_t))
            + f64::from(fill[i]) * (0.72 + 0.28 * fog_t)) as u8
    });
    let poly: Vec<(f64, f64)> = p.iter().map(|q| (q.0, q.1)).collect();
    frame.polygon(&poly, fill, Some(edge));

    if b.windows && avg_z < 36.0 {
        let win: Rgb = std::array::from_fn(|i| {
            (f64::from(pal.accent[i]) * (0.65 * (1.0 - fog_t))
                + f64::from(pal.fog[i]) * (0.35 + 0.65 * fog_t)) as u8
        });
        let rows = ((b.h / 2.4) as usize).clamp(2, 8);
        for r in 1..rows {
            let frac = r as f64 / (rows as f64 + 0.5);
            let a = (
                p[0].0 + (p[3].0 - p[0].0) * frac,
                p[0].1 + (p[3].1 - p[0].1) * frac,
            );
            let c = (
                p[1].0 + (p[2].0 - p[1].0) * frac,
                p[1].1 + (p[2].1 - p[1].1) * frac,
            );
            frame.line(a, c, win);
        }
    }
}

fn draw_character(frame: &mut Frame, pos: V3, is_speaker: bool, view: &View, pal: &Palette) {
    let [x, y, z] = pos;
    let feet = view.project([x, y, z]);
    if feet.2 <= 0.5 {
        return;
    }
    let shoulders = view.project([x, y + 1.38, z]);
    let head = view.project([x, y + 1.68, z]);
    let shoulder_ref = view.project([x + 0.34, y + 1.38, z]);

    let px = feet.0;
    let sh_w = (shoulder_ref.0 - px).abs().max(8.0);
    let head_r = ((shoulders.1 - head.1).abs() * 0.52).max(5.0);
    let fog_t = ((feet.2 - 5.0) / 28.0).clamp(0.0, 0.55);
    let sil = mix(pal.silhouette, pal.fog, fog_t);
    let rim_src = if is_speaker { pal.rim } else { pal.accent };
    let rim = mix(rim_src, pal.fog, fog_t * 0.5);
    let offset = if is_speaker { 2.5 } else { 1.5 };

    let body = |dx: f64, color: Rgb, frame: &mut Frame| {
        frame.ellipse(
            px - head_r + dx,
            head.1 - head_r,
            px + head_r + dx,
            head.1 + head_r,
            color,
        );
        frame.polygon(
            &[
                (px - sh_w + dx, shoulders.1),
                (px + sh_w + dx, shoulders.1),
                (px + sh_w * 0.72 + dx, feet.1),
                (px - sh_w * 0.72 + dx, feet.1),
            ],
            color,
            None,
        );
    };
    body(offset, rim, frame);
    body(0.0, sil, frame);
}

fn camera_position(rig: &CameraRig, beat: &ShotBeat, local_t: f64, frame_idx: u64) -> V3 {
    let mut pos = lerp(rig.pos_start, rig.pos_end, local_t);
    if rig.camera_move == CameraMove::Handheld {
        let f = frame_idx as f64;
        pos = add(
            pos,
            [
                (f * 1.9).sin() * 0.08 * beat.tension,
                (f * 2.3).cos() * 0.05 * beat.tension,
                0.0,
            ],
        );
    }
    pos
}

fn ascii_truncate(text: &str, max_chars: usize) -> String {
    text.chars().take(max_chars).collect()
}

/// Renders one widescreen frame of `beat`. `local_t` is progress through the
/// shot in `[0, 1]`; `frame_idx` seeds weather and grain so every frame is
/// reproducible.
pub fn render_frame(
    episode: &Episode,
    beat: &ShotBeat,
    local_t: f64,
    frame_idx: u64,
    quality: &RenderQuality,
    overlays: bool,
) -> Frame {
    let reg = cinema();
    let pal = reg
        .palettes
        .get(&episode.palette)
        .or_else(|| reg.palettes.get("monochrome_silver"))
        .expect("monochrome_silver palette is part of the embedded registry");
    let (w, h) = (quality.width, quality.height);
    let rig = &beat.camera;
    let cam_pos = camera_position(rig, beat, local_t, frame_idx);
    let view = View::new(cam_pos, rig.look_at, rig.dutch_deg, rig.fov_deg, w, h);

    let horizon_point = add(
        cam_pos,
        scale([view.forward[0], 0.0, view.forward[2]], 100.0),
    );
    let horizon_y = (view.project(horizon_point).1 as i64)
        .clamp((h as f64 * 0.18) as i64, (h as f64 * 0.82) as i64) as usize;

    let mut frame = Frame::new(w, h);
    let sky_top = pal.sky_top.map(f64::from);
    let sky_bot = pal.sky_bot.map(f64::from);
    let ground = pal.ground.map(f64::from);
    let accent = pal.accent.map(f64::from);
    let glow_cx = w as f64 * (0.5 + 0.10 * (beat.index as f64 * 1.1).sin());
    let glow_cy = horizon_y as f64 * 0.85;
    let glow_gain = 0.32 + 0.24 * beat.tension;
    for y in 0..h {
        let base: [f64; 3] = if y < horizon_y {
            let t = (y as f64 / horizon_y.max(1) as f64).clamp(0.0, 1.0);
            std::array::from_fn(|c| sky_top[c] + (sky_bot[c] - sky_top[c]) * t)
        } else {
            let t = ((y - horizon_y) as f64 / (h - horizon_y).max(1) as f64).clamp(0.0, 1.0);
            std::array::from_fn(|c| sky_bot[c] * 0.55 + (ground[c] - sky_bot[c] * 0.55) * t)
        };
        let dy = (y as f64 - glow_cy) / (h as f64 * 0.42);
        for x in 0..w {
            let dx = (x as f64 - glow_cx) / (w as f64 * 0.40);
            let glow = (1.0 - (dx * dx + dy * dy).sqrt()).clamp(0.0, 1.0).powf(2.3);
            let i = (y * w + x) * 3;
            for c in 0..3 {
                frame.rgb[i + c] = (base[c] + glow * accent[c] * glow_gain).clamp(0.0, 255.0) as u8;
            }
        }
    }

    let grid: Rgb = std::array::from_fn(|i| {
        (f64::from(pal.accent[i]) * 0.22 + f64::from(pal.ground[i]) * 0.78) as u8
    });
    for gz in (4..34).step_by(4) {
        let a = view.project([-16.0, 0.0, f64::from(gz)]);
        let b = view.project([16.0, 0.0, f64::from(gz)]);
        if a.2 > 0.6 && b.2 > 0.6 {
            frame.line((a.0, a.1), (b.0, b.1), grid);
        }
    }

    enum Item {
        Box(WorldBox),
        Char(Placement),
    }
    let boxes = world_boxes(
        episode.environment,
        episode.seed.wrapping_add(beat.index as u64 * 13),
    );
    let close = matches!(rig.shot_type, ShotType::CloseUp | ShotType::ExtremeCloseUp);
    let mut queue: Vec<(f64, Item)> = Vec::new();
    for b in boxes {
        let depth = view.depth([b.x, 0.0, b.z]);
        if depth > 0.8 {
            queue.push((depth, Item::Box(b)));
        }
    }
    for placement in &beat.present {
        if close && placement.char_id != beat.speaker_id {
            continue;
        }
        let depth = view.depth(placement.pos);
        if depth > 0.6 {
            queue.push((depth, Item::Char(*placement)));
        }
    }
    queue.sort_by(|a, b| b.0.total_cmp(&a.0));
    for (_, item) in &queue {
        match item {
            Item::Box(b) => draw_box(&mut frame, b, &view, pal),
            Item::Char(p) => {
                draw_character(&mut frame, p.pos, p.char_id == beat.speaker_id, &view, pal)
            }
        }
    }

    let mut rng = Rand::new(episode.seed.wrapping_add(frame_idx.wrapping_mul(19)));
    match beat.weather {
        Weather::Rain => {
            let count = (w / 7).max(45);
            for _ in 0..count {
                let rx = rng.below(w) as i64;
                let ry = rng.below(h.saturating_sub(10).max(1)) as i64;
                for dy in 0..9 {
                    frame.put(rx + dy / 3, ry + dy, [175, 198, 220]);
                }
            }
        }
        Weather::Snow | Weather::Ash | Weather::Stars | Weather::Dust => {
            let count = (w / 9).max(36);
            let color = if matches!(beat.weather, Weather::Ash | Weather::Dust) {
                pal.accent
            } else {
                [228, 236, 245]
            };
            for _ in 0..count {
                let (px, py) = (rng.below(w) as i64, rng.below(h) as i64);
                frame.put(px, py, color);
            }
        }
        Weather::Fog | Weather::Clear => {}
    }

    let grain_sigma = 255.0 * quality.grain;
    for y in 0..h {
        let ny = (y as f64 - h as f64 * 0.5) / (h as f64 * 0.62);
        for x in 0..w {
            let nx = (x as f64 - w as f64 * 0.5) / (w as f64 * 0.62);
            let vignette = (1.0 - 0.52 * (nx * nx + ny * ny)).clamp(0.38, 1.0);
            let grain = rng.gaussian(0.0, grain_sigma);
            let i = (y * w + x) * 3;
            for c in 0..3 {
                frame.rgb[i + c] =
                    (f64::from(frame.rgb[i + c]) * vignette + grain).clamp(0.0, 255.0) as u8;
            }
        }
    }

    let bar_h = ((h as f64 * 0.11) as usize).max(16);
    if quality.letterbox {
        frame.fill_rect(0, 0, w as i64, bar_h as i64, [6, 7, 9]);
        frame.fill_rect(0, (h - bar_h.min(h)) as i64, w as i64, h as i64, [6, 7, 9]);
    }

    if overlays {
        let text_scale = (w / 640).max(1);
        let glyph = 8 * text_scale;
        let columns = (w.saturating_sub(24)) / glyph;
        let speaker_name = episode
            .character(beat.speaker_id)
            .map_or("???", |c| c.name.as_str())
            .to_uppercase();
        let hud = format!(
            "[EP{} | {}] {} | {} / {} ({}mm)",
            beat.episode,
            beat.act,
            beat.location.to_uppercase(),
            rig.shot_type.label(),
            rig.camera_move.label(),
            rig.fov_deg as i64
        );
        let hud_y = (bar_h / 2).saturating_sub(4 * text_scale).max(2) as i64;
        frame.text(
            12,
            hud_y,
            &ascii_truncate(&hud, columns),
            [195, 208, 224],
            text_scale,
        );
        if let Some(node) = &beat.choice_node {
            let badge = format!(
                "FORK [{}]: {}",
                node.chosen().stance.name().to_uppercase(),
                node.chosen().label
            );
            frame.text(
                12,
                bar_h as i64 + 6,
                &ascii_truncate(&badge, columns),
                pal.accent,
                text_scale,
            );
        }
        let sub = format!("{speaker_name}: {}", beat.dialogue);
        let sub_y =
            (h - bar_h.min(h)) as i64 + (bar_h / 2).saturating_sub(4 * text_scale).max(2) as i64;
        frame.text(
            12,
            sub_y,
            &ascii_truncate(&sub, columns),
            [246, 249, 253],
            text_scale,
        );
    }
    frame
}

/// One frame to render: which beat, how far into it, and a stable index.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FramePlan {
    pub beat: usize,
    pub local_t: f64,
    pub index: u64,
}

/// Lists every frame of an episode at `fps`.
pub fn plan_frames(episode: &Episode, fps: u32) -> Vec<FramePlan> {
    let mut plans = Vec::new();
    let mut index = 0u64;
    for (beat_idx, beat) in episode.beats.iter().enumerate() {
        let count = ((beat.duration_sec * f64::from(fps)).round() as usize).max(2);
        for i in 0..count {
            plans.push(FramePlan {
                beat: beat_idx,
                local_t: i as f64 / (count - 1).max(1) as f64,
                index,
            });
            index += 1;
        }
    }
    plans
}

/// Renders `plans` across worker threads, returning frames in order.
pub fn render_batch(
    episode: &Episode,
    plans: &[FramePlan],
    quality: &RenderQuality,
    overlays: bool,
) -> Vec<Frame> {
    let workers = thread::available_parallelism()
        .map_or(1, |n| n.get())
        .clamp(1, 8);
    let chunk = plans.len().div_ceil(workers).max(1);
    thread::scope(|scope| {
        let handles: Vec<_> = plans
            .chunks(chunk)
            .map(|part| {
                scope.spawn(move || {
                    part.iter()
                        .map(|p| {
                            render_frame(
                                episode,
                                &episode.beats[p.beat],
                                p.local_t,
                                p.index,
                                quality,
                                overlays,
                            )
                        })
                        .collect::<Vec<Frame>>()
                })
            })
            .collect();
        handles
            .into_iter()
            .flat_map(|h| h.join().expect("render worker panicked"))
            .collect()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cinema::story::{StoryEngine, StoryParams};

    fn episode(format: &str, genre: &str, seed: u64) -> Episode {
        StoryEngine::new()
            .generate(
                &StoryParams {
                    format: format.into(),
                    genre: genre.into(),
                    seed,
                    beats: Some(6),
                    ..StoryParams::default()
                },
                None,
            )
            .expect("story")
            .episodes
            .remove(0)
    }

    fn quality() -> RenderQuality {
        RenderQuality {
            width: 160,
            height: 90,
            fps: 10,
            grain: 0.03,
            letterbox: true,
        }
    }

    #[test]
    fn renders_every_genre_with_valid_dimensions() {
        for genre in cinema().genres.keys() {
            let ep = episode("cutscene", genre, 5);
            for beat in &ep.beats {
                let frame = render_frame(&ep, beat, 0.5, 3, &quality(), true);
                assert_eq!((frame.width, frame.height), (160, 90));
                assert_eq!(frame.rgb.len(), 160 * 90 * 3);
            }
        }
    }

    #[test]
    fn frames_are_deterministic_and_vary_over_time() {
        let ep = episode("show", "thriller", 9);
        let beat = &ep.beats[2];
        let a = render_frame(&ep, beat, 0.2, 7, &quality(), true);
        let b = render_frame(&ep, beat, 0.2, 7, &quality(), true);
        assert_eq!(a, b);
        let c = render_frame(&ep, beat, 0.9, 40, &quality(), true);
        assert_ne!(a, c);
    }

    #[test]
    fn letterbox_bars_are_dark() {
        let ep = episode("scene", "space_opera", 2);
        let frame = render_frame(&ep, &ep.beats[0], 0.0, 0, &quality(), false);
        assert_eq!(frame.get(80, 0), [6, 7, 9]);
        assert_eq!(frame.get(80, 89), [6, 7, 9]);
        let mid = frame.get(80, 45);
        assert_ne!(mid, [6, 7, 9]);
    }

    #[test]
    fn overlays_add_visible_text() {
        let ep = episode("cutscene", "dark_fantasy", 12);
        let plain = render_frame(&ep, &ep.beats[1], 0.5, 1, &quality(), false);
        let hud = render_frame(&ep, &ep.beats[1], 0.5, 1, &quality(), true);
        assert_ne!(plain, hud);
    }

    #[test]
    fn plan_matches_batch_output() {
        let ep = episode("scene", "western_frontier", 3);
        let plans = plan_frames(&ep, 10);
        assert!(plans.len() >= ep.beats.len() * 2);
        assert_eq!(plans[0].local_t, 0.0);
        let sample: Vec<FramePlan> = plans.iter().take(5).copied().collect();
        let frames = render_batch(&ep, &sample, &quality(), true);
        assert_eq!(frames.len(), 5);
        let direct = render_frame(
            &ep,
            &ep.beats[sample[3].beat],
            sample[3].local_t,
            sample[3].index,
            &quality(),
            true,
        );
        assert_eq!(frames[3], direct);
    }

    #[test]
    fn view_projects_symmetrically_about_the_axis() {
        let view = View::new([0.0, 1.6, 0.0], [0.0, 1.6, 10.0], 0.0, 50.0, 100, 100);
        let left = view.project([-1.0, 1.6, 5.0]).0;
        let right = view.project([1.0, 1.6, 5.0]).0;
        assert!((left - 50.0 + (right - 50.0)).abs() < 1e-9);
        assert!(right > 50.0 && left < 50.0 || right < 50.0 && left > 50.0);
    }
}
