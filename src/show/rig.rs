//! Cartoon characters: a parametric rig drawn from a [`Design`] in one of five
//! art styles, with emotions, lip-sync mouths, walk cycles and gestures.

#![allow(clippy::too_many_arguments)]

use std::f64::consts::{PI, TAU};

use super::cast::{Color, Design};
use super::draw::{Pen, ellipse_points, mix, noise, shade};
use super::script::Emotion;

/// House drawing style of a format.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Art {
    /// Thin shaky outlines, googly eyes, noodle limbs.
    Wobbly,
    /// Construction-paper cutouts with stiff, stepped motion.
    Cutout,
    /// Round, soft, pastel animals without outlines.
    Soft,
    /// Thick outlines and flat colour.
    Bold,
    /// Sleek action-cartoon shapes with angled eyes.
    Heroic,
}

impl Art {
    /// Reads the `art` field of a format.
    pub fn parse(name: &str) -> Self {
        match name {
            "cutout" => Self::Cutout,
            "soft" => Self::Soft,
            "bold" => Self::Bold,
            "heroic" => Self::Heroic,
            _ => Self::Wobbly,
        }
    }

    /// Outline width in world units.
    pub fn outline(self) -> f64 {
        match self {
            Self::Wobbly => 3.0,
            Self::Cutout => 2.0,
            Self::Soft => 0.0,
            Self::Bold => 5.5,
            Self::Heroic => 4.0,
        }
    }

    /// Line wobble in world units, redrawn a few times per second.
    pub fn boil(self) -> f64 {
        match self {
            Self::Wobbly => 1.6,
            Self::Cutout => 0.0,
            Self::Soft => 0.0,
            Self::Bold => 0.5,
            Self::Heroic => 0.0,
        }
    }

    /// Frame rate that motion is snapped to, if the style is stepped.
    pub fn motion_steps(self) -> Option<f64> {
        match self {
            Self::Cutout => Some(8.0),
            _ => None,
        }
    }

    /// Returns the arm thickness for a drawing style.
    fn arm_width(self) -> f64 {
        match self {
            Self::Wobbly => 9.0,
            Self::Cutout => 17.0,
            Self::Soft => 22.0,
            Self::Bold => 19.0,
            Self::Heroic => 18.0,
        }
    }
}

/// Where and how a character is drawn right now.
#[derive(Debug, Clone, Copy)]
pub struct Pose {
    pub x: f64,
    pub ground: f64,
    pub scale: f64,
    /// `1.0` faces right, `-1.0` faces left.
    pub facing: f64,
    pub emotion: Emotion,
    /// Mouth `(open, round)`, each 0 to 1.
    pub mouth: (f64, f64),
    /// Walk cycle phase in radians, when moving.
    pub walk: Option<f64>,
    /// How hard the character is talking, 0 to 1.
    pub talk: f64,
    pub blink: bool,
    pub t: f64,
    /// Per-character offset so idle motion is not in sync.
    pub seed: u64,
    /// Where the eyes look, -1 away from facing to 1 ahead.
    pub look: f64,
}

/// Body measurements of a character.
struct Dims {
    tw: f64,
    th: f64,
    leg: f64,
    head: f64,
    scale: f64,
}

/// Works out a character's body measurements from its design.
fn dims(body: &str) -> Dims {
    let (tw, th, leg, head, scale) = match body {
        "small" => (78.0, 100.0, 78.0, 64.0, 0.86),
        "wide" => (128.0, 126.0, 98.0, 62.0, 1.0),
        "lean" => (64.0, 140.0, 126.0, 56.0, 1.08),
        "round" => (124.0, 132.0, 46.0, 68.0, 0.95),
        "blob" => (140.0, 190.0, 18.0, 62.0, 1.0),
        _ => (88.0, 120.0, 104.0, 60.0, 1.0),
    };
    Dims {
        tw,
        th,
        leg,
        head,
        scale,
    }
}

/// The face shape for one emotion.
struct Expr {
    cover: f64,
    slant: f64,
    brow_up: f64,
    brow_tilt: f64,
    eye: f64,
    pupil: f64,
    curve: f64,
    asym: f64,
    blush: bool,
    sweat: bool,
    round_mouth: bool,
}

/// Returns the face shape for an emotion.
fn expr(e: Emotion) -> Expr {
    let base = Expr {
        cover: 0.0,
        slant: 0.0,
        brow_up: 0.0,
        brow_tilt: 0.0,
        eye: 1.0,
        pupil: 0.42,
        curve: 0.15,
        asym: 0.0,
        blush: false,
        sweat: false,
        round_mouth: false,
    };
    match e {
        Emotion::Neutral => base,
        Emotion::Happy => Expr {
            curve: 0.9,
            brow_up: 0.3,
            ..base
        },
        Emotion::Sad => Expr {
            cover: 0.18,
            slant: -0.5,
            brow_tilt: -0.6,
            curve: -0.7,
            ..base
        },
        Emotion::Angry => Expr {
            cover: 0.28,
            slant: 0.7,
            brow_tilt: 0.8,
            curve: -0.35,
            pupil: 0.34,
            ..base
        },
        Emotion::Scared => Expr {
            eye: 1.15,
            pupil: 0.22,
            brow_up: 0.7,
            brow_tilt: -0.3,
            curve: -0.3,
            sweat: true,
            ..base
        },
        Emotion::Smug => Expr {
            cover: 0.42,
            curve: 0.6,
            asym: 1.0,
            brow_up: 0.2,
            ..base
        },
        Emotion::Shocked => Expr {
            eye: 1.25,
            pupil: 0.2,
            brow_up: 0.9,
            round_mouth: true,
            ..base
        },
        Emotion::Confused => Expr {
            curve: -0.1,
            asym: -1.0,
            brow_up: 0.4,
            ..base
        },
        Emotion::Excited => Expr {
            eye: 1.1,
            pupil: 0.5,
            brow_up: 0.5,
            curve: 1.0,
            ..base
        },
        Emotion::Deadpan => Expr {
            cover: 0.5,
            curve: 0.0,
            ..base
        },
        Emotion::Proud => Expr {
            cover: 0.3,
            curve: 0.6,
            brow_up: 0.2,
            ..base
        },
        Emotion::Embarrassed => Expr {
            cover: 0.12,
            slant: -0.3,
            blush: true,
            curve: 0.05,
            ..base
        },
        Emotion::Sleepy => Expr {
            cover: 0.68,
            curve: -0.1,
            ..base
        },
        Emotion::Worried => Expr {
            cover: 0.08,
            slant: -0.5,
            brow_tilt: -0.8,
            curve: -0.45,
            sweat: true,
            ..base
        },
    }
}

/// Local-to-world mapping for one character.
struct Rig {
    x: f64,
    y: f64,
    s: f64,
    f: f64,
}

impl Rig {
    /// Offsets a point by the character position and scale.
    fn p(&self, dx: f64, dy: f64) -> (f64, f64) {
        (self.x + dx * self.f * self.s, self.y + dy * self.s)
    }

    /// Offsets a list of points by the character position and scale.
    fn pts(&self, list: &[(f64, f64)]) -> Vec<(f64, f64)> {
        list.iter().map(|(x, y)| self.p(*x, *y)).collect()
    }
}

/// Returns the colour of a character's trousers.
fn pants_color(d: &Design) -> Color {
    shade(mix(d.outfit, [40, 44, 70], 0.55), 0.9)
}

/// Shared drawing state for one character in one frame.
struct Ctx {
    ink: Color,
    ol: f64,
    art: Art,
}

/// Draws one character.
pub fn draw_character(pen: &mut Pen<'_>, d: &Design, pose: &Pose, ink: Color, art: Art) {
    let dm = dims(&d.body);
    let motion_t = match art.motion_steps() {
        Some(fps) => (pose.t * fps).floor() / fps,
        None => pose.t,
    };
    let walking = pose.walk.is_some();
    let phase = pose.walk.unwrap_or(0.0);
    let idle = (motion_t * 2.2 + noise(pose.seed, 1) * TAU).sin();
    let bob = if walking {
        phase.sin().abs() * 9.0
    } else {
        idle * 2.5 + pose.talk * (motion_t * 11.0 + noise(pose.seed, 2) * 6.0).sin().abs() * 4.0
    };
    let s = pose.scale * dm.scale;
    let rig = Rig {
        x: pose.x,
        y: pose.ground - bob * s,
        s,
        f: pose.facing,
    };
    let cx = Ctx {
        ink,
        ol: art.outline() * s.max(0.7),
        art,
    };
    let ex = expr(pose.emotion);

    pen.ell(
        pose.x,
        pose.ground + 3.0,
        dm.tw * 0.85 * s,
        10.0 * s,
        ink,
        0.22,
    );

    draw_back_items(pen, &rig, &cx, d, &dm, motion_t);
    draw_legs(pen, &rig, &cx, d, &dm, phase, walking);
    draw_torso(pen, &rig, &cx, d, &dm);
    let hy = -(dm.leg + dm.th + dm.head * 0.72);
    draw_arms(pen, &rig, &cx, d, &dm, pose, &ex, hy, motion_t);
    draw_head(pen, &rig, &cx, d, &dm, pose, &ex, hy, motion_t);
}

/// Draws items behind the body, such as capes and tails.
fn draw_back_items(pen: &mut Pen<'_>, rig: &Rig, cx: &Ctx, d: &Design, dm: &Dims, t: f64) {
    let top = -(dm.leg + dm.th);
    if d.accessories.iter().any(|a| a == "cape") {
        let sway = (t * 3.0).sin() * 6.0;
        let pts = rig.pts(&[
            (-dm.tw * 0.45, top + 8.0),
            (dm.tw * 0.45, top + 8.0),
            (dm.tw * 0.85 + sway, -dm.leg + 24.0),
            (-dm.tw * 0.85 + sway, -dm.leg + 24.0),
        ]);
        pen.poly_ink(&pts, shade(d.outfit, 0.7), cx.ink, cx.ol);
    }
    if d.accessories.iter().any(|a| a == "backpack") {
        let (a, b) = (
            rig.p(-dm.tw * 0.62, top + 10.0),
            rig.p(-dm.tw * 0.18, -dm.leg - 6.0),
        );
        pen.rrect_ink(
            a.0.min(b.0),
            a.1,
            a.0.max(b.0),
            b.1,
            10.0 * rig.s,
            shade(d.outfit, 0.65),
            cx.ink,
            cx.ol,
        );
    }
}

/// Draws the legs and feet, including the walk cycle.
fn draw_legs(
    pen: &mut Pen<'_>,
    rig: &Rig,
    cx: &Ctx,
    d: &Design,
    dm: &Dims,
    phase: f64,
    walking: bool,
) {
    let shoe = shade(cx.ink, 1.6);
    let long_robe = matches!(d.outfit_style.as_str(), "robe" | "cloak");
    if long_robe {
        return;
    }
    let pants = if matches!(d.outfit_style.as_str(), "dress") {
        d.skin
    } else {
        pants_color(d)
    };
    let lw = (cx.art.arm_width() + 3.0) * rig.s;
    for side in [-1.0, 1.0] {
        let swing = if walking {
            (phase + if side > 0.0 { 0.0 } else { PI }).sin()
        } else {
            0.0
        };
        let hip = (side * dm.tw * 0.2, -dm.leg + 8.0);
        let foot = (side * dm.tw * 0.22 + swing * 26.0, -(swing.max(0.0)) * 14.0);
        let a = rig.p(hip.0, hip.1);
        let b = rig.p(foot.0, foot.1 - 6.0);
        if cx.ol > 0.0 {
            pen.line(a, b, lw / rig.s * rig.s + cx.ol * 2.0, cx.ink);
        }
        pen.line(a, b, lw, pants);
        let fpos = rig.p(foot.0 + 8.0, foot.1 - 4.0);
        pen.ell_ink(
            fpos.0,
            fpos.1,
            25.0 * rig.s,
            11.0 * rig.s,
            shoe,
            cx.ink,
            cx.ol * 0.6,
        );
    }
}

/// Draws the torso and outfit.
fn draw_torso(pen: &mut Pen<'_>, rig: &Rig, cx: &Ctx, d: &Design, dm: &Dims) {
    let top = -(dm.leg + dm.th);
    let bottom = -dm.leg + 6.0;
    let half = dm.tw / 2.0;
    let fill = d.outfit;
    let style = d.outfit_style.as_str();
    let round = d.body == "round" || d.body == "blob";
    if round || style == "none" {
        let (c, rx, ry) = (
            rig.p(0.0, (top + bottom) / 2.0),
            half * rig.s,
            (bottom - top) / 2.0 * rig.s,
        );
        let body = if style == "none" { d.skin } else { fill };
        pen.ell_ink(c.0, c.1, rx, ry, body, cx.ink, cx.ol);
        if round {
            let belly = mix(d.skin, [255, 255, 255], 0.45);
            pen.ell(c.0, c.1 + ry * 0.12, rx * 0.62, ry * 0.68, belly, 1.0);
        }
        if style == "dress" || style == "overalls" || style == "vest" || style == "shawl" {
            detail(pen, rig, cx, d, dm, top, bottom);
        }
        return;
    }
    let pts = match style {
        "dress" => rig.pts(&[
            (-half * 0.8, top),
            (half * 0.8, top),
            (half * 1.05, bottom - 8.0),
            (half * 1.35, bottom + 28.0),
            (-half * 1.35, bottom + 28.0),
            (-half * 1.05, bottom - 8.0),
        ]),
        "robe" | "cloak" => rig.pts(&[
            (-half * 0.85, top),
            (half * 0.85, top),
            (half * 1.5, 0.0),
            (-half * 1.5, 0.0),
        ]),
        "labcoat" | "shawl" => rig.pts(&[
            (-half * 0.95, top),
            (half * 0.95, top),
            (half * 1.1, bottom + 50.0),
            (-half * 1.1, bottom + 50.0),
        ]),
        "parka" => rig.pts(&[
            (-half * 1.1, top + 6.0),
            (half * 1.1, top + 6.0),
            (half * 1.2, bottom + 4.0),
            (-half * 1.2, bottom + 4.0),
        ]),
        _ => rig.pts(&[
            (-half, top),
            (half, top),
            (half * 0.95, bottom),
            (-half * 0.95, bottom),
        ]),
    };
    pen.poly_ink(&pts, fill, cx.ink, cx.ol);
    detail(pen, rig, cx, d, dm, top, bottom);
}

/// Draws small outfit details such as buttons and stripes.
fn detail(pen: &mut Pen<'_>, rig: &Rig, cx: &Ctx, d: &Design, dm: &Dims, top: f64, bottom: f64) {
    let half = dm.tw / 2.0;
    let dark = shade(d.outfit, 0.72);
    let light = mix(d.outfit, [255, 255, 255], 0.55);
    let mid = (top + bottom) / 2.0;
    let w = (cx.ol * 0.7).max(1.5 * rig.s);
    match d.outfit_style.as_str() {
        "labcoat" => {
            pen.line(rig.p(0.0, top + 4.0), rig.p(0.0, bottom + 50.0), w, cx.ink);
            let v = rig.pts(&[(-half * 0.45, top), (0.0, top + 40.0), (half * 0.45, top)]);
            pen.poly_ink(&v, d.skin, cx.ink, w);
            let pocket = rig.pts(&[
                (half * 0.3, mid + 10.0),
                (half * 0.8, mid + 10.0),
                (half * 0.8, mid + 40.0),
                (half * 0.3, mid + 40.0),
            ]);
            pen.poly_ink(&pocket, light, cx.ink, w * 0.7);
        }
        "hoodie" => {
            let pocket = rig.pts(&[
                (-half * 0.55, mid + 20.0),
                (half * 0.55, mid + 20.0),
                (half * 0.7, bottom - 4.0),
                (-half * 0.7, bottom - 4.0),
            ]);
            pen.poly_ink(&pocket, dark, cx.ink, w * 0.7);
            pen.line(rig.p(-8.0, top + 6.0), rig.p(-10.0, top + 46.0), w, light);
            pen.line(rig.p(8.0, top + 6.0), rig.p(10.0, top + 46.0), w, light);
        }
        "suit" | "uniform" | "jacket" => {
            let shirt = rig.pts(&[(-half * 0.3, top), (half * 0.3, top), (0.0, mid + 10.0)]);
            pen.poly(&shirt, [245, 245, 240], 1.0);
            pen.line(rig.p(-half * 0.3, top), rig.p(0.0, mid + 10.0), w, cx.ink);
            pen.line(rig.p(half * 0.3, top), rig.p(0.0, mid + 10.0), w, cx.ink);
            if d.outfit_style == "uniform" {
                pen.ell(
                    rig.p(half * 0.55, top + 28.0).0,
                    rig.p(half * 0.55, top + 28.0).1,
                    9.0 * rig.s,
                    9.0 * rig.s,
                    [230, 190, 60],
                    1.0,
                );
            }
        }
        "vest" => {
            let shirt = rig.pts(&[
                (-half * 0.38, top),
                (half * 0.38, top),
                (half * 0.38, bottom),
                (-half * 0.38, bottom),
            ]);
            pen.poly_ink(&shirt, [240, 235, 225], cx.ink, w);
        }
        "cardigan" | "sweater" => {
            pen.line(rig.p(0.0, top + 2.0), rig.p(0.0, bottom), w, dark);
            for i in 0..3 {
                let y = top + 30.0 + f64::from(i) * 28.0;
                pen.ell(
                    rig.p(0.0, y).0,
                    rig.p(0.0, y).1,
                    5.0 * rig.s,
                    5.0 * rig.s,
                    light,
                    1.0,
                );
            }
        }
        "overalls" => {
            let bib = rig.pts(&[
                (-half * 0.55, mid - 20.0),
                (half * 0.55, mid - 20.0),
                (half * 0.55, bottom),
                (-half * 0.55, bottom),
            ]);
            pen.poly_ink(&bib, shade(d.outfit, 0.85), cx.ink, w);
            pen.line(
                rig.p(-half * 0.45, mid - 20.0),
                rig.p(-half * 0.3, top),
                w * 1.4,
                shade(d.outfit, 0.85),
            );
            pen.line(
                rig.p(half * 0.45, mid - 20.0),
                rig.p(half * 0.3, top),
                w * 1.4,
                shade(d.outfit, 0.85),
            );
        }
        "parka" => {
            for y in [mid - 30.0, mid + 4.0, mid + 38.0] {
                pen.line(rig.p(-half * 1.05, y), rig.p(half * 1.05, y), w, dark);
            }
            pen.line(rig.p(0.0, top + 6.0), rig.p(0.0, bottom + 4.0), w, dark);
        }
        "dress" => {
            pen.line(
                rig.p(-half * 0.9, mid + 18.0),
                rig.p(half * 0.9, mid + 18.0),
                w * 1.6,
                light,
            );
        }
        "polo" | "blouse" | "shirt" | "tee" => {
            let collar = rig.pts(&[(-half * 0.3, top), (0.0, top + 16.0), (half * 0.3, top)]);
            pen.poly(&collar, d.skin, 1.0);
        }
        _ => {}
    }
}

/// Draws the arms with poses that match the emotion.
#[allow(clippy::too_many_arguments)]
fn draw_arms(
    pen: &mut Pen<'_>,
    rig: &Rig,
    cx: &Ctx,
    d: &Design,
    dm: &Dims,
    pose: &Pose,
    _ex: &Expr,
    hy: f64,
    t: f64,
) {
    let top = -(dm.leg + dm.th);
    let half = dm.tw / 2.0;
    let aw = cx.art.arm_width() * rig.s;
    let sleeve = if matches!(
        d.outfit_style.as_str(),
        "tee" | "polo" | "blouse" | "dress" | "overalls"
    ) {
        d.skin
    } else {
        d.outfit
    };
    let rest = |side: f64| (side * (half + 14.0), top + dm.th * 0.78);
    let up_face = |side: f64| (side * (half * 0.9 + dm.head * 0.5), hy + dm.head * 0.45);
    let up_high = |side: f64| (side * (half + 24.0), top - 30.0 + (t * 14.0).sin() * 5.0);
    let hips = |side: f64| (side * (half + 8.0), top + dm.th * 0.55);
    let cross = |side: f64| (-side * half * 0.35, top + dm.th * 0.5);
    let wave = (t * 9.0 + noise(pose.seed, 3) * 6.0).sin();
    let talk_hand = |side: f64| (side * (half + 36.0), top + dm.th * 0.28 + wave * 18.0);
    for side in [-1.0, 1.0] {
        let near = side * pose.facing > 0.0;
        let hand = match pose.emotion {
            Emotion::Angry => up_high(side),
            Emotion::Excited => up_high(side),
            Emotion::Scared | Emotion::Shocked | Emotion::Embarrassed => up_face(side),
            Emotion::Proud => hips(side),
            Emotion::Smug | Emotion::Deadpan | Emotion::Worried => cross(side),
            Emotion::Sad | Emotion::Sleepy => (side * (half + 6.0), top + dm.th * 0.95),
            _ if pose.talk > 0.2 && near => talk_hand(side),
            _ => {
                let sw = pose.walk.map_or(0.0, |p| {
                    (p + if side > 0.0 { PI } else { 0.0 }).sin() * 22.0
                });
                let r = rest(side);
                (r.0, r.1 + sw * 0.4)
            }
        };
        let shoulder = (side * (half - 4.0), top + 16.0);
        let mid = (
            (shoulder.0 + hand.0) / 2.0 + side * 12.0,
            (shoulder.1 + hand.1) / 2.0 + 10.0,
        );
        let (a, m, h) = (
            rig.p(shoulder.0, shoulder.1),
            rig.p(mid.0, mid.1),
            rig.p(hand.0, hand.1),
        );
        if cx.ol > 0.0 {
            pen.path(&[a, m, h], aw + cx.ol * 2.0, cx.ink);
        }
        pen.path(&[a, m], aw, sleeve);
        pen.line(
            m,
            h,
            aw,
            if sleeve == d.skin {
                d.skin
            } else {
                mix(sleeve, d.skin, 0.5)
            },
        );
        let hr = aw * 0.72 + if cx.art == Art::Wobbly { 3.0 } else { 0.0 };
        pen.ell_ink(h.0, h.1, hr, hr, d.skin, cx.ink, cx.ol * 0.8);
    }
}

/// Returns the outline of a head shape.
fn head_shape(d: &Design, r: f64) -> (f64, f64) {
    match d.head.as_str() {
        "oval" => (r * 0.88, r * 1.12),
        "square" => (r * 0.98, r * 0.92),
        "bean" => (r * 1.12, r * 0.92),
        _ => (r, r),
    }
}

/// Draws the head shape.
#[allow(clippy::too_many_arguments)]
fn draw_head(
    pen: &mut Pen<'_>,
    rig: &Rig,
    cx: &Ctx,
    d: &Design,
    dm: &Dims,
    pose: &Pose,
    ex: &Expr,
    hy: f64,
    t: f64,
) {
    let r = dm.head;
    let (rx, ry) = head_shape(d, r);
    let nod = if pose.talk > 0.1 {
        (t * 8.0 + noise(pose.seed, 4) * 6.0).sin() * 2.0 * pose.talk
    } else {
        0.0
    };
    let lean = pose.facing * 6.0 * rig.f.signum() * 0.0 + pose.look * 5.0;
    let hc = rig.p(lean, hy + nod);
    let (hrx, hry) = (rx * rig.s, ry * rig.s);
    let neck_top = rig.p(0.0, hy + ry * 0.5);
    let neck_bot = rig.p(0.0, -(dm.leg + dm.th) + 6.0);
    pen.line(neck_top, neck_bot, 22.0 * rig.s + cx.ol * 2.0, cx.ink);
    pen.line(neck_top, neck_bot, 22.0 * rig.s, d.skin);

    draw_ears(pen, rig, cx, d, hc, r, true);
    draw_hair_back(pen, rig, cx, d, hc, rx, ry);

    let head_fill = d.skin;
    if d.head == "square" {
        pen.rrect_ink(
            hc.0 - hrx,
            hc.1 - hry,
            hc.0 + hrx,
            hc.1 + hry,
            22.0 * rig.s,
            head_fill,
            cx.ink,
            cx.ol,
        );
    } else {
        pen.ell_ink(hc.0, hc.1, hrx, hry, head_fill, cx.ink, cx.ol);
    }
    if d.species == "frog" {
        for side in [-1.0, 1.0] {
            let e = (hc.0 + side * hrx * 0.5, hc.1 - hry * 0.92);
            pen.ell_ink(e.0, e.1, hrx * 0.3, hrx * 0.3, head_fill, cx.ink, cx.ol);
        }
    }
    if matches!(
        d.species.as_str(),
        "bear" | "mouse" | "fox" | "bunny" | "owl" | "turtle" | "duck" | "frog"
    ) && cx.art == Art::Soft
    {
        let muzzle = mix(d.skin, [255, 255, 255], 0.55);
        let m = (hc.0 + rig.f * 4.0 * rig.s, hc.1 + hry * 0.42);
        if d.species == "duck" {
            pen.ell(
                m.0,
                m.1 - hry * 0.08,
                hrx * 0.5,
                hry * 0.26,
                [250, 160, 40],
                1.0,
            );
        } else if d.species != "frog" {
            pen.ell(m.0, m.1, hrx * 0.5, hry * 0.36, muzzle, 1.0);
            pen.ell(m.0, m.1 - hry * 0.2, hrx * 0.1, hry * 0.07, cx.ink, 1.0);
        }
    }
    if ex.blush {
        for side in [-1.0, 1.0] {
            pen.ell(
                hc.0 + side * hrx * 0.62,
                hc.1 + hry * 0.3,
                hrx * 0.2,
                hry * 0.12,
                [255, 120, 130],
                0.55,
            );
        }
    } else if cx.art == Art::Soft {
        for side in [-1.0, 1.0] {
            pen.ell(
                hc.0 + side * hrx * 0.64,
                hc.1 + hry * 0.28,
                hrx * 0.16,
                hry * 0.1,
                [255, 140, 150],
                0.45,
            );
        }
    }

    draw_face(pen, rig, cx, d, hc, hrx, hry, pose, ex);
    draw_hair_front(pen, rig, cx, d, hc, rx, ry);
    draw_ears(pen, rig, cx, d, hc, r, false);
    draw_head_items(pen, rig, cx, d, hc, rx, ry, t);
    draw_marks(pen, rig, cx, d, hc, hrx, hry, pose, ex, t);
}

/// Draws the ears or species features at the side of the head.
fn draw_ears(
    pen: &mut Pen<'_>,
    rig: &Rig,
    cx: &Ctx,
    d: &Design,
    hc: (f64, f64),
    r: f64,
    behind: bool,
) {
    let kind = match d.species.as_str() {
        "bear" | "mouse" => "round",
        "bunny" => "long",
        "fox" | "owl" => "pointy",
        "duck" | "frog" | "turtle" => "none",
        _ => d.ears.as_str(),
    };
    let s = rig.s;
    let inner = mix(d.skin, [255, 150, 170], 0.6);
    match (kind, behind) {
        ("round", true) => {
            let big = if d.species == "mouse" { 0.46 } else { 0.34 };
            for side in [-1.0, 1.0] {
                let c = (hc.0 + side * r * 0.72 * s, hc.1 - r * 0.78 * s);
                pen.ell_ink(c.0, c.1, r * big * s, r * big * s, d.skin, cx.ink, cx.ol);
                pen.ell(c.0, c.1, r * big * 0.55 * s, r * big * 0.55 * s, inner, 1.0);
            }
        }
        ("long", true) => {
            for side in [-1.0, 1.0] {
                let c = (hc.0 + side * r * 0.42 * s, hc.1 - r * 1.45 * s);
                pen.ell_rot_ink(
                    c.0,
                    c.1,
                    r * 0.22 * s,
                    r * 0.75 * s,
                    side * 0.18,
                    d.skin,
                    cx.ink,
                    cx.ol,
                );
                pen.ell_rot(
                    c.0,
                    c.1 + 6.0 * s,
                    r * 0.1 * s,
                    r * 0.55 * s,
                    side * 0.18,
                    inner,
                    1.0,
                );
            }
        }
        ("pointy", true) => {
            for side in [-1.0, 1.0] {
                let b = hc.0 + side * r * 0.55 * s;
                let pts = [
                    (b - 20.0 * s, hc.1 - r * 0.7 * s),
                    (b + 20.0 * s, hc.1 - r * 0.7 * s),
                    (b + side * 14.0 * s, hc.1 - r * 1.5 * s),
                ];
                pen.poly_ink(&pts, d.skin, cx.ink, cx.ol);
            }
        }
        ("antenna", true) => {
            for side in [-1.0, 1.0] {
                let base = (hc.0 + side * r * 0.3 * s, hc.1 - r * 0.95 * s);
                let tip = (hc.0 + side * r * 0.7 * s, hc.1 - r * 1.6 * s);
                pen.line(base, tip, 5.0 * s + cx.ol, cx.ink);
                pen.ell_ink(
                    tip.0,
                    tip.1,
                    10.0 * s,
                    10.0 * s,
                    [255, 230, 90],
                    cx.ink,
                    cx.ol * 0.6,
                );
            }
        }
        _ => {}
    }
}

/// Returns points along an arc.
fn arc_points(cx: f64, cy: f64, rx: f64, ry: f64, a0: f64, a1: f64, n: usize) -> Vec<(f64, f64)> {
    (0..=n)
        .map(|i| {
            let a = (a0 + (a1 - a0) * i as f64 / n as f64).to_radians();
            (cx + rx * a.cos(), cy + ry * a.sin())
        })
        .collect()
}

/// Draws hair or a hood that sits behind the head.
fn draw_hair_back(
    pen: &mut Pen<'_>,
    rig: &Rig,
    cx: &Ctx,
    d: &Design,
    hc: (f64, f64),
    rx: f64,
    ry: f64,
) {
    let s = rig.s;
    if d.species != "human" && d.species != "kid" && d.species != "adult" && d.species != "alien" {
        return;
    }
    let hair = d.hair;
    match d.hair_style.as_str() {
        "bob" => {
            let pts = [
                (hc.0 - rx * 1.12 * s, hc.1 + ry * 0.55 * s),
                (hc.0 - rx * 1.15 * s, hc.1 - ry * 0.2 * s),
                (hc.0, hc.1 - ry * 1.1 * s),
                (hc.0 + rx * 1.15 * s, hc.1 - ry * 0.2 * s),
                (hc.0 + rx * 1.12 * s, hc.1 + ry * 0.55 * s),
            ];
            pen.poly_ink(&pts, hair, cx.ink, cx.ol);
        }
        "bun" => {
            pen.ell_ink(
                hc.0,
                hc.1 - ry * 1.15 * s,
                rx * 0.34 * s,
                rx * 0.3 * s,
                hair,
                cx.ink,
                cx.ol,
            );
        }
        _ => {}
    }
}

/// Draws hair that sits in front of the head.
fn draw_hair_front(
    pen: &mut Pen<'_>,
    rig: &Rig,
    cx: &Ctx,
    d: &Design,
    hc: (f64, f64),
    rx: f64,
    ry: f64,
) {
    let s = rig.s;
    if d.species != "human" && d.species != "kid" && d.species != "adult" && d.species != "alien" {
        return;
    }
    let hair = d.hair;
    let style = d.hair_style.as_str();
    let covered = d.accessories.iter().any(|a| {
        a.starts_with("beanie")
            || a.starts_with("hat")
            || a == "hood_up"
            || a == "cap"
            || a == "visor"
    });
    let cap = |pen: &mut Pen<'_>, depth: f64, a0: f64, a1: f64| {
        let mut pts = arc_points(hc.0, hc.1, rx * 1.04 * s, ry * 1.04 * s, a0, a1, 14);
        let sx = a0.to_radians().cos();
        let ex = a1.to_radians().cos();
        pts.push((hc.0 + rx * ex * s * 0.95, hc.1 + ry * (depth - 0.2) * s));
        pts.push((hc.0 + rx * sx * s * 0.95, hc.1 + ry * (depth - 0.2) * s));
        pen.poly_ink(&pts, hair, cx.ink, cx.ol);
    };
    if covered && style != "none" {
        let pts = [
            (hc.0 - rx * 0.9 * s, hc.1 - ry * 0.35 * s),
            (hc.0 - rx * 0.7 * s, hc.1 - ry * 0.05 * s),
            (hc.0 - rx * 1.0 * s, hc.1 + ry * 0.1 * s),
        ];
        pen.poly(&pts, hair, 1.0);
        return;
    }
    let spikes = |pen: &mut Pen<'_>, n: usize, h: f64, w: f64| {
        let base_y = hc.1 - ry * 0.55 * s;
        for i in 0..n {
            let u = (i as f64 + 0.5) / n as f64 * 2.0 - 1.0;
            let bx = hc.0 + u * rx * 0.85 * s;
            let by = hc.1 - ry * (0.92 - 0.25 * u * u) * s;
            let tip = (bx + u * 22.0 * s, by - h * s * (1.0 - 0.3 * u.abs()));
            let pts = [
                (bx - w * s, by + 14.0 * s),
                (bx + w * s, by + 14.0 * s),
                tip,
            ];
            pen.poly_ink(&pts, hair, cx.ink, cx.ol);
        }
        let band = arc_points(hc.0, hc.1, rx * 1.0 * s, ry * 1.0 * s, 200.0, 340.0, 12);
        let mut pts = band.clone();
        pts.push((hc.0 + rx * 0.9 * s, base_y));
        pts.push((hc.0 - rx * 0.9 * s, base_y));
        pen.poly(&pts, hair, 1.0);
    };
    match style {
        "wild" => spikes(pen, 9, 62.0, 16.0),
        "spiky" => spikes(pen, 6, 46.0, 16.0),
        "tuft" => {
            for (dx, h) in [(-12.0, 28.0), (0.0, 38.0), (14.0, 26.0)] {
                let b = (hc.0 + dx * s, hc.1 - ry * 0.98 * s);
                pen.poly_ink(
                    &[
                        (b.0 - 9.0 * s, b.1 + 8.0 * s),
                        (b.0 + 9.0 * s, b.1 + 8.0 * s),
                        (b.0 + dx * 0.3 * s, b.1 - h * s),
                    ],
                    hair,
                    cx.ink,
                    cx.ol,
                );
            }
            cap(pen, 0.0, 205.0, 335.0);
        }
        "short" | "crew" | "comb" | "slick" | "side" => {
            cap(pen, 0.05, 195.0, 345.0);
            match style {
                "comb" => {
                    pen.line(
                        (hc.0 - rx * 0.6 * s, hc.1 - ry * 0.85 * s),
                        (hc.0 + rx * 0.5 * s, hc.1 - ry * 0.4 * s),
                        3.0 * s,
                        cx.ink,
                    );
                }
                "slick" => {
                    pen.curve(
                        (hc.0 - rx * 0.7 * s, hc.1 - ry * 0.7 * s),
                        (hc.0, hc.1 - ry * 1.1 * s),
                        (hc.0 + rx * 0.6 * s, hc.1 - ry * 0.65 * s),
                        3.0 * s,
                        mix(hair, [255, 255, 255], 0.35),
                    );
                }
                "side" => {
                    let pts = [
                        (hc.0 - rx * 0.2 * s, hc.1 - ry * 0.9 * s),
                        (hc.0 + rx * 0.8 * s, hc.1 - ry * 0.3 * s),
                        (hc.0 + rx * 0.85 * s, hc.1 + ry * 0.15 * s),
                        (hc.0 + rx * 0.3 * s, hc.1 - ry * 0.35 * s),
                    ];
                    pen.poly_ink(&pts, hair, cx.ink, cx.ol);
                }
                _ => {}
            }
        }
        "bowl" => {
            cap(pen, 0.0, 180.0, 360.0);
            pen.line(
                (hc.0 - rx * 1.0 * s, hc.1 - ry * 0.12 * s),
                (hc.0 + rx * 1.0 * s, hc.1 - ry * 0.12 * s),
                4.0 * s,
                cx.ink,
            );
        }
        "bun" => cap(pen, 0.0, 195.0, 345.0),
        "bob" => {
            cap(pen, 0.2, 190.0, 350.0);
            pen.line(
                (hc.0 - rx * 0.6 * s, hc.1 - ry * 0.45 * s),
                (hc.0 + rx * 0.5 * s, hc.1 - ry * 0.75 * s),
                3.0 * s,
                cx.ink,
            );
        }
        _ => {}
    }
}

/// Draws the eyes, brows and mouth for the current emotion and speech.
fn draw_face(
    pen: &mut Pen<'_>,
    rig: &Rig,
    cx: &Ctx,
    d: &Design,
    hc: (f64, f64),
    hrx: f64,
    hry: f64,
    pose: &Pose,
    ex: &Expr,
) {
    let s = rig.s;
    let f = rig.f;
    let eye_r =
        hrx * match cx.art {
            Art::Wobbly => 0.3,
            Art::Cutout => 0.25,
            Art::Soft => 0.2,
            Art::Bold => 0.28,
            Art::Heroic => 0.24,
        } * ex.eye;
    let eye_y = hc.1 - hry * if d.species == "frog" { 0.9 } else { 0.06 };
    let shift = f * hrx * 0.1;
    let skin = d.skin;
    let blink = pose.blink;
    let eyes_x: Vec<f64> = if d.eyes >= 3 {
        vec![-0.5, 0.0, 0.5]
    } else {
        vec![-0.38, 0.38]
    };
    for (i, ex_off) in eyes_x.iter().enumerate() {
        let third = d.eyes >= 3 && i == 1;
        let ec = (
            hc.0 + ex_off * hrx + shift,
            if third { eye_y - hry * 0.42 } else { eye_y },
        );
        let er = if third { eye_r * 0.8 } else { eye_r };
        let inner = if ec.0 < hc.0 + shift { 1.0 } else { -1.0 };
        match cx.art {
            Art::Soft => {
                pen.ell(
                    ec.0,
                    ec.1,
                    er * 0.9,
                    er * 1.25 * if blink { 0.12 } else { 1.0 },
                    cx.ink,
                    1.0,
                );
                if !blink {
                    pen.ell(
                        ec.0 - er * 0.25,
                        ec.1 - er * 0.4,
                        er * 0.32,
                        er * 0.32,
                        [255, 255, 255],
                        1.0,
                    );
                }
            }
            _ => {
                let ry = if blink {
                    er * 0.12
                } else {
                    er * if cx.art == Art::Heroic { 0.85 } else { 1.05 }
                };
                let rxw = if cx.art == Art::Heroic { er * 1.15 } else { er };
                pen.ell_ink(ec.0, ec.1, rxw, ry, [252, 252, 250], cx.ink, cx.ol * 0.7);
                if !blink {
                    let look = pose.look * f * er * 0.4;
                    let jitter = if cx.art == Art::Wobbly {
                        ((pose.t * 9.0 + i as f64).sin()) * er * 0.08
                    } else {
                        0.0
                    };
                    let pr =
                        er * ex.pupil.max(0.18) * if cx.art == Art::Wobbly { 1.15 } else { 1.0 };
                    pen.ell(
                        ec.0 + look + jitter,
                        ec.1 + er * 0.05,
                        pr,
                        pr * 1.1,
                        cx.ink,
                        1.0,
                    );
                    if cx.art == Art::Wobbly || cx.art == Art::Bold {
                        pen.ell(
                            ec.0 + look + pr * 0.3,
                            ec.1 - pr * 0.3,
                            pr * 0.28,
                            pr * 0.28,
                            [255, 255, 255],
                            1.0,
                        );
                    }
                }
                if ex.cover > 0.0 && !blink {
                    let cover_y = ec.1 - ry + 2.0 * ry * ex.cover;
                    let slant = ex.slant * er * 0.6;
                    let (yi, yo) = (cover_y + slant, cover_y - slant);
                    let (xa, xb) = (ec.0 - rxw - 1.0, ec.0 + rxw + 1.0);
                    let (ya, yb) = if inner > 0.0 { (yo, yi) } else { (yi, yo) };
                    let pts = [
                        (xa, ec.1 - ry - 3.0 * s),
                        (xb, ec.1 - ry - 3.0 * s),
                        (xb, yb),
                        (xa, ya),
                    ];
                    pen.poly(&pts, skin, 1.0);
                    pen.line((xa, ya), (xb, yb), cx.ol.max(1.5 * s), cx.ink);
                }
            }
        }
        if cx.art != Art::Soft && !third {
            let by = ec.1 - er * 1.35 - ex.brow_up * er * 0.6;
            let tilt = ex.brow_tilt * er * 0.7 * inner;
            let asym = if ex.asym != 0.0 && inner * f > 0.0 {
                -er * 0.5 * ex.asym
            } else {
                0.0
            };
            pen.line(
                (ec.0 - er * 0.9, by + -tilt + asym),
                (ec.0 + er * 0.9, by + tilt + asym),
                (cx.ol * 1.3).max(2.5 * s),
                if cx.art == Art::Cutout || cx.art == Art::Heroic {
                    cx.ink
                } else {
                    shade(d.hair, 0.6)
                },
            );
        }
    }

    let my = hc.1 + hry * 0.46;
    let mw = hrx * 0.5;
    let mc = (hc.0 + shift * 0.6, my);
    let (open, round) = pose.mouth;
    let beak = d.species == "duck" && cx.art == Art::Soft;
    if open > 0.1 || ex.round_mouth && pose.talk > 0.0 {
        let w = mw * (1.0 - 0.55 * round) * (0.7 + 0.3 * open);
        let h = hry * (0.06 + 0.3 * open);
        let inside = [115, 30, 45];
        pen.ell_ink(mc.0, mc.1 + h * 0.5, w, h, inside, cx.ink, cx.ol * 0.6);
        if h > hry * 0.14 {
            pen.ell(
                mc.0,
                mc.1 + h * 0.95,
                w * 0.62,
                h * 0.4,
                [235, 120, 130],
                1.0,
            );
        }
        if cx.art != Art::Soft && open > 0.3 && round < 0.5 {
            pen.rect(
                mc.0 - w * 0.7,
                mc.1 - h * 0.35,
                mc.0 + w * 0.7,
                mc.1 - h * 0.05,
                [250, 250, 245],
                1.0,
            );
        }
    } else if ex.round_mouth {
        pen.ell_ink(
            mc.0,
            mc.1 + 4.0 * s,
            mw * 0.28,
            mw * 0.36,
            [115, 30, 45],
            cx.ink,
            cx.ol * 0.6,
        );
    } else {
        let c = ex.curve;
        let lift = c * hry * 0.1;
        let a = (mc.0 - mw * 0.8, mc.1 - lift - ex.asym * 0.0);
        let b = (mc.0 + mw * 0.8, mc.1 - lift - ex.asym * hry * 0.1 * f);
        let m = (mc.0, mc.1 + c * hry * 0.34);
        let width = if cx.art == Art::Soft {
            3.5 * s
        } else {
            (cx.ol * 1.1).max(3.0 * s)
        };
        pen.curve(a, m, b, width, cx.ink);
        let _ = beak;
    }
}

/// Draws hats, glasses and other head accessories.
fn draw_head_items(
    pen: &mut Pen<'_>,
    rig: &Rig,
    cx: &Ctx,
    d: &Design,
    hc: (f64, f64),
    rx: f64,
    ry: f64,
    t: f64,
) {
    let s = rig.s;
    let (hrx, hry) = (rx * s, ry * s);
    for item in &d.accessories {
        match item.as_str() {
            "glasses" | "sunglasses" | "monocle" => {
                let dark = item == "sunglasses";
                let fill = if dark {
                    shade(cx.ink, 1.2)
                } else {
                    [235, 245, 250]
                };
                let alpha = if dark { 1.0 } else { 0.35 };
                let ey = hc.1 - hry * 0.06;
                let xs: Vec<f64> = if item == "monocle" {
                    vec![0.38]
                } else {
                    vec![-0.38, 0.38]
                };
                for x in &xs {
                    let c = (hc.0 + x * hrx + rig.f * hrx * 0.1, ey);
                    pen.ell(c.0, c.1, hrx * 0.3, hrx * 0.28, fill, alpha);
                    pen.ring(c.0, c.1, hrx * 0.3, 4.0 * s, cx.ink, 1.0);
                }
                if xs.len() == 2 {
                    pen.line(
                        (hc.0 - hrx * 0.08 + rig.f * hrx * 0.1, ey),
                        (hc.0 + hrx * 0.08 + rig.f * hrx * 0.1, ey),
                        3.5 * s,
                        cx.ink,
                    );
                }
            }
            "goggles" => {
                let y = hc.1 - hry * 0.72;
                pen.line(
                    (hc.0 - hrx * 1.0, y),
                    (hc.0 + hrx * 1.0, y),
                    9.0 * s,
                    [90, 90, 100],
                );
                for x in [-0.34, 0.34] {
                    pen.ell_ink(
                        hc.0 + x * hrx,
                        y,
                        hrx * 0.24,
                        hrx * 0.22,
                        [150, 220, 235],
                        cx.ink,
                        cx.ol * 0.8,
                    );
                }
            }
            "mask" => {
                let y = hc.1 - hry * 0.06;
                pen.rrect_ink(
                    hc.0 - hrx * 0.95,
                    y - hry * 0.22,
                    hc.0 + hrx * 0.95,
                    y + hry * 0.2,
                    14.0 * s,
                    shade(d.outfit, 0.9),
                    cx.ink,
                    cx.ol * 0.8,
                );
                for x in [-0.38, 0.38] {
                    pen.ell(
                        hc.0 + x * hrx + rig.f * hrx * 0.1,
                        y,
                        hrx * 0.2,
                        hrx * 0.15,
                        [252, 252, 250],
                        1.0,
                    );
                    pen.ell(
                        hc.0 + x * hrx + rig.f * hrx * 0.1,
                        y,
                        hrx * 0.08,
                        hrx * 0.1,
                        cx.ink,
                        1.0,
                    );
                }
            }
            "eyepatch" => {
                let c = (hc.0 + 0.38 * hrx, hc.1 - hry * 0.06);
                pen.ell_ink(c.0, c.1, hrx * 0.27, hrx * 0.25, cx.ink, cx.ink, 0.0);
                pen.line(
                    (c.0 - hrx * 0.4, c.1 - hry * 0.3),
                    (c.0 + hrx * 0.2, c.1 - hry * 0.7),
                    3.0 * s,
                    cx.ink,
                );
            }
            "headphones" | "earbuds" => {
                if item == "headphones" {
                    pen.path(
                        &arc_points(hc.0, hc.1, hrx * 1.02, hry * 1.02, 180.0, 360.0, 14),
                        8.0 * s,
                        [60, 60, 70],
                    );
                    for side in [-1.0, 1.0] {
                        pen.rrect_ink(
                            hc.0 + side * hrx * 1.02 - 11.0 * s,
                            hc.1 - 18.0 * s,
                            hc.0 + side * hrx * 1.02 + 11.0 * s,
                            hc.1 + 22.0 * s,
                            8.0 * s,
                            [200, 70, 90],
                            cx.ink,
                            cx.ol * 0.7,
                        );
                    }
                } else {
                    for side in [-1.0, 1.0] {
                        pen.ell(
                            hc.0 + side * hrx * 0.98,
                            hc.1 + hry * 0.1,
                            6.0 * s,
                            6.0 * s,
                            [245, 245, 245],
                            1.0,
                        );
                    }
                }
            }
            "horns" => {
                for side in [-1.0, 1.0] {
                    let b = (hc.0 + side * hrx * 0.6, hc.1 - hry * 0.85);
                    pen.poly_ink(
                        &[
                            (b.0 - 12.0 * s, b.1 + 6.0 * s),
                            (b.0 + 12.0 * s, b.1 + 6.0 * s),
                            (b.0 + side * 18.0 * s, b.1 - 46.0 * s),
                        ],
                        [235, 225, 190],
                        cx.ink,
                        cx.ol,
                    );
                }
            }
            "cap" | "visor" | "hat_green" | "hat_tiny" => {
                let col = match item.as_str() {
                    "hat_green" => [70, 150, 90],
                    "hat_tiny" => [230, 90, 100],
                    "visor" => [240, 240, 235],
                    _ => shade(d.outfit, 0.8),
                };
                let top = hc.1 - hry * 0.78;
                let pts = arc_points(
                    hc.0,
                    hc.1 - hry * 0.1,
                    hrx * 1.04,
                    hry * 0.98,
                    190.0,
                    350.0,
                    14,
                );
                pen.poly_ink(&pts, col, cx.ink, cx.ol);
                pen.ell_ink(
                    hc.0 + rig.f * hrx * 0.78,
                    top + hry * 0.32,
                    hrx * 0.55,
                    10.0 * s,
                    shade(col, 0.85),
                    cx.ink,
                    cx.ol * 0.7,
                );
            }
            "beanie_red" | "beanie_blue" | "beanie_green" | "beanie_yellow" | "beanie_purple" => {
                let col = match item.as_str() {
                    "beanie_red" => [220, 70, 60],
                    "beanie_blue" => [60, 110, 210],
                    "beanie_green" => [60, 170, 100],
                    "beanie_yellow" => [235, 200, 60],
                    _ => [150, 90, 200],
                };
                let pts = arc_points(
                    hc.0,
                    hc.1 - hry * 0.08,
                    hrx * 1.06,
                    hry * 1.0,
                    185.0,
                    355.0,
                    16,
                );
                pen.poly_ink(&pts, col, cx.ink, cx.ol);
                pen.rrect_ink(
                    hc.0 - hrx * 1.08,
                    hc.1 - hry * 0.42,
                    hc.0 + hrx * 1.08,
                    hc.1 - hry * 0.18,
                    8.0 * s,
                    shade(col, 0.8),
                    cx.ink,
                    cx.ol * 0.8,
                );
                pen.ell_ink(
                    hc.0,
                    hc.1 - hry * 1.08,
                    14.0 * s,
                    14.0 * s,
                    mix(col, [255, 255, 255], 0.5),
                    cx.ink,
                    cx.ol * 0.7,
                );
            }
            "bow" => {
                let c = (hc.0 + hrx * 0.5, hc.1 - hry * 0.92);
                pen.poly_ink(
                    &[
                        (c.0, c.1),
                        (c.0 - 24.0 * s, c.1 - 14.0 * s),
                        (c.0 - 24.0 * s, c.1 + 14.0 * s),
                    ],
                    [250, 120, 150],
                    cx.ink,
                    cx.ol * 0.7,
                );
                pen.poly_ink(
                    &[
                        (c.0, c.1),
                        (c.0 + 24.0 * s, c.1 - 14.0 * s),
                        (c.0 + 24.0 * s, c.1 + 14.0 * s),
                    ],
                    [250, 120, 150],
                    cx.ink,
                    cx.ol * 0.7,
                );
                pen.ell(c.0, c.1, 6.0 * s, 6.0 * s, [220, 80, 110], 1.0);
            }
            "flower" => {
                let c = (hc.0 - hrx * 0.55, hc.1 - hry * 0.88);
                for k in 0..5 {
                    let a = TAU * f64::from(k) / 5.0 + t * 0.4;
                    pen.ell(
                        c.0 + a.cos() * 10.0 * s,
                        c.1 + a.sin() * 10.0 * s,
                        8.0 * s,
                        8.0 * s,
                        [255, 150, 190],
                        1.0,
                    );
                }
                pen.ell(c.0, c.1, 6.0 * s, 6.0 * s, [255, 220, 90], 1.0);
            }
            "antenna" => {}
            _ => {}
        }
    }
}

/// Draws emotion marks such as sweat drops, question marks and anger veins.
fn draw_marks(
    pen: &mut Pen<'_>,
    rig: &Rig,
    cx: &Ctx,
    _d: &Design,
    hc: (f64, f64),
    hrx: f64,
    hry: f64,
    pose: &Pose,
    ex: &Expr,
    t: f64,
) {
    let s = rig.s;
    if ex.sweat {
        let drop_y = hc.1 - hry * 0.7 + ((t * 2.5).fract()) * hry * 0.9;
        let c = (hc.0 + hrx * 1.0, drop_y);
        pen.poly(
            &[
                (c.0, c.1 - 14.0 * s),
                (c.0 - 8.0 * s, c.1 + 2.0 * s),
                (c.0 + 8.0 * s, c.1 + 2.0 * s),
            ],
            [120, 200, 250],
            0.9,
        );
        pen.ell(c.0, c.1 + 3.0 * s, 8.0 * s, 8.0 * s, [120, 200, 250], 0.9);
    }
    let mark = match pose.emotion {
        Emotion::Shocked => Some("!"),
        Emotion::Confused => Some("?"),
        _ => None,
    };
    if let Some(m) = mark {
        let bounce = (t * 8.0).sin() * 4.0 * s;
        pen.text(
            hc.0 + hrx * 0.9,
            hc.1 - hry * 1.9 + bounce,
            m,
            40.0 * s,
            if cx.art == Art::Soft {
                [255, 120, 140]
            } else {
                [250, 230, 80]
            },
        );
    }
    if pose.emotion == Emotion::Angry && cx.art != Art::Soft {
        let c = (hc.0 + hrx * 0.95, hc.1 - hry * 0.95);
        let pulse = 1.0 + (t * 10.0).sin() * 0.12;
        for k in 0..4 {
            let a = PI / 2.0 * f64::from(k) + 0.4;
            let p0 = (
                c.0 + a.cos() * 8.0 * s * pulse,
                c.1 + a.sin() * 8.0 * s * pulse,
            );
            let p1 = (
                c.0 + a.cos() * 18.0 * s * pulse,
                c.1 + a.sin() * 18.0 * s * pulse,
            );
            pen.line(p0, p1, 4.0 * s, [235, 60, 60]);
        }
    }
    if matches!(pose.emotion, Emotion::Sleepy) {
        for (i, z) in ["z", "Z"].iter().enumerate() {
            let rise = ((t * 0.8 + i as f64 * 0.5).fract()) * 40.0 * s;
            pen.text(
                hc.0 + hrx * (0.9 + 0.4 * i as f64),
                hc.1 - hry * 1.2 - rise,
                z,
                26.0 * s,
                [200, 210, 255],
            );
        }
    }
}

/// Body width in world units for placing neighbours.
pub fn body_width(d: &Design) -> f64 {
    dims(&d.body).tw * dims(&d.body).scale
}

/// Points of a silhouette used for hit tests and shadows.
pub fn silhouette(d: &Design, x: f64, ground: f64) -> Vec<(f64, f64)> {
    let dm = dims(&d.body);
    ellipse_points(
        x,
        ground - (dm.leg + dm.th) * 0.6 * dm.scale,
        dm.tw * 0.5,
        (dm.leg + dm.th + dm.head * 2.0) * 0.5 * dm.scale,
        0.0,
        12,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::registry::shows::shows;
    use crate::rng::Rand;
    use crate::show::cast::make_character;
    use crate::show::draw::{Canvas, WORLD_H, WORLD_W};
    use std::collections::HashSet;

    /// Builds a neutral pose for tests.
    fn pose(emotion: Emotion) -> Pose {
        Pose {
            x: 800.0,
            ground: 780.0,
            scale: 1.0,
            facing: 1.0,
            emotion,
            mouth: (0.0, 0.0),
            walk: None,
            talk: 0.0,
            blink: false,
            t: 0.4,
            seed: 3,
            look: 0.0,
        }
    }

    /// Draws a character on a plain background and returns the frame.
    fn render(emotion: Emotion, mouth: (f64, f64)) -> Vec<u8> {
        let fmt = &shows().formats["portal_sitcom"];
        let mut rng = Rand::new(4);
        let mut used = HashSet::new();
        let ch = make_character(0, &fmt.roles[0], None, &mut used, &mut rng);
        let mut cv = Canvas::new(320, 180);
        cv.clear([200, 200, 210]);
        let mut p = pose(emotion);
        p.mouth = mouth;
        let mut pen = Pen::new(&mut cv, WORLD_W / 2.0, WORLD_H / 2.0, 1.0);
        draw_character(&mut pen, &ch.design, &p, [20, 20, 30], Art::Wobbly);
        cv.downsample(1).rgb
    }

    /// Checks that a character draws something different from the background.
    #[test]
    fn character_draws_something_distinct_from_the_background() {
        let img = render(Emotion::Neutral, (0.0, 0.0));
        let bg = img
            .as_chunks::<3>()
            .0
            .iter()
            .filter(|p| **p == [200, 200, 210])
            .count();
        assert!(bg < img.len() / 3 - 600, "character should cover pixels");
    }

    /// Checks that emotions and mouth shapes change the picture.
    #[test]
    fn emotions_and_mouths_change_the_picture() {
        let a = render(Emotion::Happy, (0.0, 0.0));
        let b = render(Emotion::Angry, (0.0, 0.0));
        let c = render(Emotion::Happy, (1.0, 0.0));
        assert_ne!(a, b);
        assert_ne!(a, c);
    }

    /// Checks that every role of every style draws in every art style.
    #[test]
    fn every_role_of_every_format_draws_in_every_style() {
        for (key, fmt) in &shows().formats {
            let art = Art::parse(&fmt.art);
            let mut used = HashSet::new();
            let mut rng = Rand::new(11);
            for (i, role) in fmt.roles.iter().enumerate() {
                let ch = make_character(i, role, None, &mut used, &mut rng);
                if ch.offscreen {
                    continue;
                }
                for e in [
                    Emotion::Neutral,
                    Emotion::Scared,
                    Emotion::Smug,
                    Emotion::Sleepy,
                    Emotion::Excited,
                ] {
                    let mut cv = Canvas::new(160, 90);
                    let mut pen = Pen::new(&mut cv, 800.0, 450.0, 1.0);
                    let mut p = pose(e);
                    p.walk = Some(1.0);
                    p.talk = 0.7;
                    draw_character(&mut pen, &ch.design, &p, [10, 10, 20], art);
                }
                let _ = key;
            }
        }
    }
}
