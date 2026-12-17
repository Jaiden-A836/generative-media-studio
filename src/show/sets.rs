//! Backgrounds: rooms, streets, meadows and alien skylines drawn from a
//! format's palette.

use std::f64::consts::TAU;

use super::cast::Color;
use super::draw::{Pen, WORLD_H, WORLD_W, mix, noise, shade};
use super::rig::Art;

/// Where characters stand.
pub const FLOOR_Y: f64 = 700.0;

/// Colours and style used for every set of a format.
#[derive(Debug, Clone, Copy)]
pub struct Look {
    pub sky_top: Color,
    pub sky_bottom: Color,
    pub ground: Color,
    pub ink: Color,
    pub accent: Color,
    pub art: Art,
}

/// Drawing state for one background.
struct S<'a, 'b> {
    pen: &'a mut Pen<'b>,
    look: &'a Look,
    t: f64,
    ol: f64,
}

impl S<'_, '_> {
    /// Fills an area with a vertical gradient.
    fn grad(&mut self, x0: f64, y0: f64, x1: f64, y1: f64, top: Color, bottom: Color) {
        let n = 24;
        let h = (y1 - y0) / f64::from(n);
        for i in 0..n {
            let c = mix(top, bottom, f64::from(i) / f64::from(n - 1));
            self.pen.rect(
                x0,
                y0 + h * f64::from(i),
                x1,
                y0 + h * f64::from(i + 1) + 1.0,
                c,
                1.0,
            );
        }
    }

    /// Draws a rounded box with an outline.
    fn bx(&mut self, x0: f64, y0: f64, x1: f64, y1: f64, fill: Color) {
        let ink = self.look.ink;
        self.pen.rrect_ink(x0, y0, x1, y1, 5.0, fill, ink, self.ol);
    }

    /// Draws an outlined ellipse.
    fn el(&mut self, cx: f64, cy: f64, rx: f64, ry: f64, fill: Color) {
        let ink = self.look.ink;
        self.pen.ell_ink(cx, cy, rx, ry, fill, ink, self.ol);
    }

    /// Draws an outlined polygon.
    fn pl(&mut self, pts: &[(f64, f64)], fill: Color) {
        let ink = self.look.ink;
        self.pen.poly_ink(pts, fill, ink, self.ol);
    }

    /// Draws a line.
    fn ln(&mut self, a: (f64, f64), b: (f64, f64), w: f64, c: Color) {
        self.pen.line(a, b, w, c);
    }

    /// Returns the wall colour of the style.
    fn wall(&self) -> Color {
        mix(self.look.sky_bottom, self.look.ground, 0.4)
    }

    /// Draws a room with a wall, floor and skirting.
    fn room(&mut self, wall: Color, floor: Color) {
        self.pen
            .rect(-200.0, -200.0, WORLD_W + 200.0, FLOOR_Y, wall, 1.0);
        self.pen.rect(
            -200.0,
            FLOOR_Y,
            WORLD_W + 200.0,
            WORLD_H + 200.0,
            floor,
            1.0,
        );
        self.pen.rect(
            -200.0,
            FLOOR_Y - 14.0,
            WORLD_W + 200.0,
            FLOOR_Y + 4.0,
            shade(wall, 0.78),
            1.0,
        );
        self.ln(
            (-200.0, FLOOR_Y + 4.0),
            (WORLD_W + 200.0, FLOOR_Y + 4.0),
            self.ol,
            self.look.ink,
        );
        for i in 0..9 {
            let x = f64::from(i) * 200.0;
            self.ln(
                (x, FLOOR_Y + 4.0),
                (800.0 + (x - 800.0) * 1.5, WORLD_H + 100.0),
                2.0,
                shade(floor, 0.85),
            );
        }
    }

    /// Draws a sky and ground.
    fn outdoor(&mut self, ground: Color) {
        let (top, bottom) = (self.look.sky_top, self.look.sky_bottom);
        self.grad(-200.0, -200.0, WORLD_W + 200.0, FLOOR_Y, top, bottom);
        self.pen.rect(
            -200.0,
            FLOOR_Y - 30.0,
            WORLD_W + 200.0,
            WORLD_H + 200.0,
            ground,
            1.0,
        );
    }

    /// Draws a drifting cloud.
    fn cloud(&mut self, x: f64, y: f64, s: f64) {
        let drift = (x + self.t * 14.0 * s).rem_euclid(WORLD_W + 600.0) - 300.0;
        for (dx, dy, r) in [
            (-50.0, 6.0, 34.0),
            (0.0, -10.0, 46.0),
            (52.0, 4.0, 36.0),
            (14.0, 14.0, 34.0),
        ] {
            self.pen.ell(
                drift + dx * s,
                y + dy * s,
                r * s,
                r * 0.8 * s,
                [255, 255, 255],
                0.92,
            );
        }
    }

    /// Draws a window with panes.
    fn window(&mut self, x: f64, y: f64, w: f64, h: f64, view: Color) {
        self.bx(x, y, x + w, y + h, view);
        let (mx, my) = (x + w / 2.0, y + h / 2.0);
        self.ln((mx, y), (mx, y + h), self.ol * 1.2, self.look.ink);
        self.ln((x, my), (x + w, my), self.ol * 1.2, self.look.ink);
    }

    /// Draws a house with a roof, door and windows.
    fn house(&mut self, x: f64, w: f64, h: f64, wall: Color, roof: Color, seed: u64) {
        let base = FLOOR_Y - 20.0;
        self.bx(x, base - h, x + w, base, wall);
        self.pl(
            &[
                (x - 14.0, base - h),
                (x + w / 2.0, base - h - w * 0.3),
                (x + w + 14.0, base - h),
            ],
            roof,
        );
        let door = x + w * 0.5 - 22.0;
        self.bx(door, base - 90.0, door + 44.0, base, shade(wall, 0.6));
        for k in 0..2 {
            let wx = x + 16.0 + f64::from(k) * (w - 80.0);
            let lit = noise(seed, k as u64) > 0.5;
            self.bx(
                wx,
                base - h + 34.0,
                wx + 48.0,
                base - h + 90.0,
                if lit {
                    [255, 232, 150]
                } else {
                    [170, 210, 235]
                },
            );
        }
    }

    /// Draws a round tree.
    fn tree(&mut self, x: f64, base: f64, h: f64, leaf: Color) {
        let trunk = [120, 82, 52];
        self.bx(x - 16.0, base - h * 0.5, x + 16.0, base, trunk);
        self.el(x, base - h * 0.75, h * 0.34, h * 0.3, leaf);
        self.el(
            x - h * 0.2,
            base - h * 0.62,
            h * 0.22,
            h * 0.2,
            shade(leaf, 0.92),
        );
        self.el(
            x + h * 0.2,
            base - h * 0.62,
            h * 0.22,
            h * 0.2,
            shade(leaf, 1.05),
        );
    }

    /// Draws a pine tree, optionally with snow.
    fn pine(&mut self, x: f64, base: f64, h: f64, leaf: Color, snow: bool) {
        self.bx(x - 10.0, base - h * 0.2, x + 10.0, base, [105, 75, 50]);
        for k in 0..3 {
            let f = f64::from(k);
            let (yb, w) = (base - h * 0.15 - f * h * 0.27, h * (0.38 - f * 0.08));
            self.pl(&[(x - w, yb), (x + w, yb), (x, yb - h * 0.42)], leaf);
            if snow {
                self.pen.poly(
                    &[
                        (x - w * 0.55, yb - h * 0.2),
                        (x + w * 0.55, yb - h * 0.2),
                        (x, yb - h * 0.42),
                    ],
                    [250, 252, 255],
                    1.0,
                );
            }
        }
    }

    /// Draws a row of mountains.
    fn mountains(&mut self, base: f64, color: Color, snow: bool, seed: u64) {
        let peaks = 5;
        for i in 0..peaks {
            let x = f64::from(i) * 400.0 - 100.0 + noise(seed, i as u64) * 120.0;
            let h = 220.0 + noise(seed + 1, i as u64) * 200.0;
            self.pl(
                &[(x - 280.0, base), (x, base - h), (x + 280.0, base)],
                color,
            );
            if snow {
                self.pen.poly(
                    &[
                        (x - 70.0, base - h * 0.74),
                        (x, base - h),
                        (x + 70.0, base - h * 0.74),
                        (x + 30.0, base - h * 0.66),
                        (x - 10.0, base - h * 0.74),
                    ],
                    [250, 252, 255],
                    1.0,
                );
            }
        }
    }

    /// Draws twinkling stars.
    fn stars(&mut self, n: u32, seed: u64) {
        for i in 0..n {
            let x = noise(seed, u64::from(i)) * WORLD_W;
            let y = noise(seed + 9, u64::from(i)) * (FLOOR_Y - 40.0);
            let tw = 0.5 + 0.5 * (self.t * 2.0 + f64::from(i)).sin();
            self.pen.ell(
                x,
                y,
                2.5 + tw * 2.0,
                2.5 + tw * 2.0,
                [255, 255, 235],
                0.5 + 0.5 * tw,
            );
        }
    }

    /// Draws a row of buildings as a skyline.
    fn skyline(&mut self, base: f64, color: Color, seed: u64, lit: bool) {
        let mut x = -40.0;
        let mut i = 0;
        while x < WORLD_W + 40.0 {
            let w = 70.0 + noise(seed, i) * 90.0;
            let h = 140.0 + noise(seed + 3, i) * 280.0;
            self.pen.rect(x, base - h, x + w, base, color, 1.0);
            if lit {
                for r in 0..((h / 40.0) as i32) {
                    for c in 0..((w / 26.0) as i32) {
                        if noise(seed + 7, i * 100 + r as u64 * 7 + c as u64) > 0.55 {
                            let (wx, wy) = (
                                x + 8.0 + f64::from(c) * 24.0,
                                base - h + 14.0 + f64::from(r) * 38.0,
                            );
                            self.pen
                                .rect(wx, wy, wx + 12.0, wy + 18.0, [255, 232, 150], 0.9);
                        }
                    }
                }
            }
            x += w + 6.0;
            i += 1;
        }
    }
}

/// Draws a set filling the whole stage.
pub fn draw_set(pen: &mut Pen<'_>, set: &str, look: &Look, t: f64) {
    let ol = look.art.outline().max(1.5) * 0.9;
    let mut s = S { pen, look, t, ol };
    match set {
        "garage_lab" => garage_lab(&mut s),
        "kitchen" => kitchen(&mut s),
        "living_room" => living_room(&mut s),
        "classroom" => classroom(&mut s),
        "school_hall" => school_hall(&mut s),
        "diner" => diner(&mut s),
        "bakery" => bakery(&mut s),
        "treehouse" => treehouse(&mut s),
        "academy_hall" => academy_hall(&mut s),
        "training_room" => training_room(&mut s),
        "villain_lair" => villain_lair(&mut s),
        "spaceship" => spaceship(&mut s),
        "office" => office(&mut s),
        "street" => street(&mut s),
        "backyard" => backyard(&mut s),
        "town_square" => town_square(&mut s),
        "bus_stop" => bus_stop(&mut s),
        "mountain_road" => mountain_road(&mut s),
        "playground" => playground(&mut s),
        "meadow" => meadow(&mut s),
        "pond" => pond(&mut s),
        "forest" => forest(&mut s),
        "skyline" => skyline(&mut s),
        "rooftop" => rooftop(&mut s),
        "alien_planet" => alien_planet(&mut s),
        "alien_city" => alien_city(&mut s),
        "void" => void(&mut s),
        _ => {
            let w = s.wall();
            s.room(w, shade(w, 0.7));
        }
    }
}

/// Draws a garage laboratory with a portal and bubbling flasks.
fn garage_lab(s: &mut S<'_, '_>) {
    s.room([62, 66, 92], [48, 50, 70]);
    for i in 0..12 {
        for j in 0..5 {
            s.pen.ell(
                60.0 + f64::from(i) * 60.0,
                110.0 + f64::from(j) * 60.0,
                3.0,
                3.0,
                [40, 42, 62],
                1.0,
            );
        }
    }
    s.bx(90.0, 250.0, 330.0, 540.0, [30, 30, 48]);
    let glow = 0.6 + 0.4 * (s.t * 2.0).sin();
    s.pen.ring(210.0, 395.0, 100.0, 16.0, s.look.accent, glow);
    s.pen.ell(
        210.0,
        395.0,
        84.0,
        134.0,
        mix([30, 30, 48], s.look.accent, 0.2 * glow),
        0.8,
    );
    s.bx(540.0, 560.0, 1060.0, 640.0, [110, 88, 66]);
    s.bx(560.0, 640.0, 590.0, FLOOR_Y, [90, 70, 52]);
    s.bx(1010.0, 640.0, 1040.0, FLOOR_Y, [90, 70, 52]);
    for (i, x) in [600.0, 700.0, 800.0, 900.0].iter().enumerate() {
        let col = [
            [255, 120, 140],
            [120, 230, 150],
            [130, 190, 255],
            [250, 220, 100],
        ][i];
        s.bx(*x, 500.0, *x + 36.0, 560.0, mix(col, [255, 255, 255], 0.4));
        s.pen.rect(*x + 3.0, 530.0, *x + 33.0, 557.0, col, 0.9);
        s.pen.ell(
            *x + 18.0,
            480.0 - ((s.t * 1.5 + i as f64).fract()) * 30.0,
            6.0,
            6.0,
            col,
            0.5,
        );
    }
    for k in 0..3 {
        let y = 150.0 + f64::from(k) * 110.0;
        s.bx(1160.0, y, 1500.0, y + 14.0, [96, 78, 60]);
        for j in 0..5 {
            let x = 1180.0 + f64::from(j) * 64.0;
            s.bx(x, y - 52.0, x + 40.0, y, [180 - j * 15, 120 + j * 20, 160]);
        }
    }
    s.ln((700.0, 0.0), (700.0, 120.0), 4.0, [20, 20, 30]);
    s.el(700.0, 140.0, 40.0, 22.0, [250, 240, 170]);
}

/// Draws a kitchen.
fn kitchen(s: &mut S<'_, '_>) {
    s.room([246, 224, 160], [200, 170, 120]);
    for i in 0..5 {
        let x = 60.0 + f64::from(i) * 190.0;
        s.bx(x, 90.0, x + 170.0, 270.0, [196, 130, 84]);
        s.el(x + 140.0, 180.0, 6.0, 6.0, [245, 220, 120]);
    }
    s.bx(-20.0, 560.0, 980.0, 700.0, [190, 124, 80]);
    s.bx(-20.0, 540.0, 980.0, 574.0, [230, 230, 226]);
    s.window(360.0, 320.0, 260.0, 190.0, [170, 220, 250]);
    s.bx(1090.0, 190.0, 1340.0, 700.0, [238, 240, 240]);
    s.ln((1090.0, 400.0), (1340.0, 400.0), s.ol, s.look.ink);
    s.bx(1300.0, 260.0, 1316.0, 340.0, [190, 190, 196]);
    for (i, c) in [[255, 110, 120], [120, 200, 255], [255, 220, 100]]
        .iter()
        .enumerate()
    {
        s.bx(
            1110.0 + i as f64 * 30.0,
            220.0,
            1130.0 + i as f64 * 30.0,
            240.0,
            *c,
        );
    }
    let steam = (s.t * 0.8).fract();
    s.pen.ell(
        260.0,
        520.0 - steam * 60.0,
        20.0 + steam * 14.0,
        14.0,
        [255, 255, 255],
        0.5 * (1.0 - steam),
    );
}

/// Draws a living room with a sofa and television.
fn living_room(s: &mut S<'_, '_>) {
    let wall = mix(s.wall(), [236, 214, 180], 0.4);
    s.room(wall, [150, 112, 86]);
    s.window(1180.0, 180.0, 260.0, 260.0, [170, 220, 250]);
    s.pen.rect(1160.0, 150.0, 1180.0, 470.0, [200, 90, 90], 1.0);
    s.pen.rect(1440.0, 150.0, 1460.0, 470.0, [200, 90, 90], 1.0);
    s.bx(120.0, 140.0, 280.0, 260.0, [240, 220, 160]);
    s.el(200.0, 200.0, 40.0, 36.0, [150, 190, 130]);
    s.bx(120.0, 520.0, 820.0, 680.0, [186, 90, 90]);
    s.bx(100.0, 460.0, 840.0, 560.0, [196, 100, 100]);
    s.bx(100.0, 470.0, 190.0, 690.0, [170, 78, 78]);
    s.bx(750.0, 470.0, 840.0, 690.0, [170, 78, 78]);
    s.bx(980.0, 460.0, 1280.0, 640.0, [60, 60, 70]);
    let flick = noise((s.t * 6.0) as u64, 5);
    s.pen.rect(
        1000.0,
        480.0,
        1260.0,
        620.0,
        mix([90, 130, 170], [200, 220, 250], flick * 0.4),
        1.0,
    );
    s.bx(1100.0, 640.0, 1160.0, FLOOR_Y, [90, 70, 56]);
    s.el(800.0, 800.0, 520.0, 60.0, [210, 170, 120]);
}

/// Draws a classroom with a blackboard and desks.
fn classroom(s: &mut S<'_, '_>) {
    s.room([210, 224, 200], [168, 140, 104]);
    s.bx(260.0, 120.0, 1100.0, 430.0, [40, 78, 64]);
    s.pen.rect(280.0, 410.0, 1080.0, 430.0, [150, 110, 70], 1.0);
    s.pen.path(
        &[
            (340.0, 220.0),
            (420.0, 190.0),
            (500.0, 230.0),
            (580.0, 200.0),
        ],
        5.0,
        [240, 240, 235],
    );
    s.pen
        .path(&[(340.0, 300.0), (560.0, 300.0)], 5.0, [240, 240, 235]);
    s.el(1260.0, 190.0, 70.0, 70.0, [250, 250, 245]);
    let a = s.t * 0.3;
    s.ln(
        (1260.0, 190.0),
        (1260.0 + a.sin() * 45.0, 190.0 - a.cos() * 45.0),
        5.0,
        s.look.ink,
    );
    s.window(1180.0, 320.0, 240.0, 200.0, [170, 220, 250]);
    for i in 0..3 {
        let x = 160.0 + f64::from(i) * 480.0;
        s.bx(x, 600.0, x + 220.0, 640.0, [190, 150, 100]);
        s.bx(x + 20.0, 640.0, x + 40.0, 710.0, [120, 120, 130]);
        s.bx(x + 180.0, 640.0, x + 200.0, 710.0, [120, 120, 130]);
    }
}

/// Draws a school hall with lockers.
fn school_hall(s: &mut S<'_, '_>) {
    s.room([196, 212, 224], [188, 188, 180]);
    for i in 0..9usize {
        let x = i as f64 * 190.0 - 10.0;
        let c = [[70, 120, 190], [190, 80, 70], [80, 160, 110]][i % 3];
        s.bx(x, 160.0, x + 170.0, 660.0, c);
        s.ln((x + 85.0, 170.0), (x + 85.0, 650.0), s.ol * 0.7, s.look.ink);
        for k in 0..3 {
            s.pen.rect(
                x + 40.0,
                220.0 + f64::from(k) * 18.0,
                x + 130.0,
                226.0 + f64::from(k) * 18.0,
                shade(c, 0.6),
                1.0,
            );
        }
    }
    s.el(800.0, 90.0, 56.0, 56.0, [250, 250, 245]);
    let a = s.t * 0.2;
    s.ln(
        (800.0, 90.0),
        (800.0 + a.sin() * 34.0, 90.0 - a.cos() * 34.0),
        4.0,
        s.look.ink,
    );
}

/// Draws a diner with a counter and stools.
fn diner(s: &mut S<'_, '_>) {
    s.room([240, 128, 118], [236, 232, 220]);
    for i in 0..12 {
        let x = f64::from(i) * 140.0;
        s.pen.rect(
            x,
            FLOOR_Y + 40.0,
            x + 70.0,
            WORLD_H + 20.0,
            [60, 60, 70],
            0.35,
        );
    }
    s.window(120.0, 150.0, 460.0, 260.0, [190, 225, 245]);
    s.pen.ell(400.0, 380.0, 220.0, 40.0, [255, 255, 255], 0.5);
    s.bx(660.0, 160.0, 1000.0, 240.0, [30, 30, 40]);
    let blink = if (s.t * 2.0).fract() > 0.5 {
        [255, 90, 140]
    } else {
        [255, 200, 90]
    };
    s.pen.text(700.0, 180.0, "EAT", 36.0, blink);
    s.bx(-40.0, 500.0, 1100.0, 620.0, [60, 150, 170]);
    s.bx(-40.0, 480.0, 1100.0, 510.0, [240, 240, 236]);
    for i in 0..5 {
        let x = 120.0 + f64::from(i) * 220.0;
        s.ln((x, 640.0), (x, 700.0), 12.0, [190, 190, 196]);
        s.el(x, 630.0, 40.0, 14.0, [210, 70, 70]);
    }
    s.bx(1200.0, 380.0, 1580.0, 640.0, [200, 70, 70]);
    s.bx(1200.0, 520.0, 1580.0, 560.0, [236, 236, 230]);
}

/// Draws a bakery.
fn bakery(s: &mut S<'_, '_>) {
    s.room([252, 228, 200], [196, 150, 110]);
    for k in 0..3 {
        let y = 190.0 + f64::from(k) * 140.0;
        s.bx(80.0, y, 760.0, y + 14.0, [150, 100, 70]);
        for j in 0..6 {
            let x = 120.0 + f64::from(j) * 106.0;
            s.el(x + 30.0, y - 20.0, 38.0, 22.0, [226, 170, 96]);
        }
    }
    s.bx(-20.0, 520.0, 1040.0, 700.0, [214, 150, 120]);
    for i in 0..9 {
        let x = f64::from(i) * 180.0;
        let c = if i % 2 == 0 {
            [250, 110, 130]
        } else {
            [255, 255, 255]
        };
        s.pl(
            &[
                (x, 40.0),
                (x + 180.0, 40.0),
                (x + 160.0, 110.0),
                (x + 20.0, 110.0),
            ],
            c,
        );
    }
    s.window(1150.0, 220.0, 300.0, 300.0, [190, 225, 245]);
}

/// Draws a treehouse.
fn treehouse(s: &mut S<'_, '_>) {
    s.room([190, 140, 92], [150, 104, 66]);
    for i in 0..10 {
        let x = f64::from(i) * 170.0;
        s.ln((x, 0.0), (x, FLOOR_Y), 4.0, [140, 96, 58]);
    }
    s.el(1100.0, 330.0, 170.0, 170.0, [120, 190, 120]);
    s.pen.ring(1100.0, 330.0, 170.0, 22.0, [120, 80, 50], 1.0);
    for k in 0..5 {
        let a = f64::from(k) * 1.2 + s.t * 0.3;
        s.pen.ell(
            1100.0 + a.cos() * 90.0,
            330.0 + a.sin() * 70.0,
            40.0,
            30.0,
            [70, 150, 80],
            0.9,
        );
    }
    s.pen.path(
        &[(120.0, 300.0), (360.0, 400.0), (600.0, 300.0)],
        8.0,
        [230, 90, 90],
    );
    s.bx(180.0, 480.0, 420.0, 660.0, [236, 190, 120]);
}

/// Draws an academy hall with a city view.
fn academy_hall(s: &mut S<'_, '_>) {
    s.room([60, 70, 110], [90, 96, 130]);
    for i in 0..5 {
        let x = 120.0 + f64::from(i) * 340.0;
        s.bx(x, 40.0, x + 70.0, FLOOR_Y, [100, 112, 160]);
    }
    s.window(
        430.0,
        140.0,
        380.0,
        400.0,
        mix(s.look.sky_top, s.look.sky_bottom, 0.5),
    );
    s.skyline(380.0, [60, 70, 110], 4, false);
    s.pl(
        &[
            (1000.0, 120.0),
            (1200.0, 120.0),
            (1200.0, 300.0),
            (1100.0, 360.0),
            (1000.0, 300.0),
        ],
        s.look.accent,
    );
    s.pen.ell(1100.0, 220.0, 36.0, 36.0, [255, 255, 255], 0.9);
    s.pen.text(1068.0, 206.0, "HA", 24.0, s.look.ink);
}

/// Draws a training room with swinging targets.
fn training_room(s: &mut S<'_, '_>) {
    s.room([84, 90, 128], [180, 60, 70]);
    for i in 0..8 {
        let x = f64::from(i) * 210.0;
        s.pen.rect(x, 60.0, x + 200.0, 500.0, [70, 76, 110], 1.0);
        s.pen.rect(x, 60.0, x + 200.0, 66.0, s.look.ink, 1.0);
    }
    for (i, x) in [220.0, 560.0, 1200.0].iter().enumerate() {
        let sway = (s.t * 2.0 + i as f64).sin() * 6.0;
        s.ln((*x, 0.0), (*x + sway, 240.0), 5.0, [30, 30, 40]);
        s.el(*x + sway, 280.0, 50.0, 50.0, [240, 240, 236]);
        s.pen.ring(*x + sway, 280.0, 34.0, 8.0, [220, 60, 60], 1.0);
        s.pen.ring(*x + sway, 280.0, 14.0, 8.0, [220, 60, 60], 1.0);
    }
    s.pen.rect(
        -20.0,
        FLOOR_Y,
        WORLD_W + 20.0,
        WORLD_H + 20.0,
        [200, 70, 80],
        1.0,
    );
}

/// Draws a villain lair with glowing lights.
fn villain_lair(s: &mut S<'_, '_>) {
    s.room([38, 22, 56], [28, 20, 40]);
    for i in 0..6 {
        let x = 80.0 + f64::from(i) * 280.0;
        s.pen.rect(x, 0.0, x + 24.0, FLOOR_Y, [60, 36, 84], 1.0);
        let pulse = 0.5 + 0.5 * (s.t * 3.0 + f64::from(i)).sin();
        s.pen.ell(
            x + 12.0,
            220.0,
            12.0,
            12.0,
            [255, 60, 80],
            0.5 + 0.5 * pulse,
        );
    }
    s.bx(480.0, 120.0, 1120.0, 460.0, [20, 14, 32]);
    let sweep = (s.t * 0.7).fract();
    s.pen.rect(
        500.0,
        140.0 + sweep * 300.0,
        1100.0,
        150.0 + sweep * 300.0,
        [255, 80, 110],
        0.25,
    );
    s.pl(
        &[
            (800.0, 200.0),
            (900.0, 260.0),
            (880.0, 380.0),
            (800.0, 420.0),
            (720.0, 380.0),
            (700.0, 260.0),
        ],
        [190, 60, 110],
    );
    s.pen.ell(800.0, 310.0, 46.0, 56.0, [30, 20, 40], 1.0);
}

/// Draws a spaceship bridge.
fn spaceship(s: &mut S<'_, '_>) {
    s.room([54, 62, 84], [40, 46, 64]);
    s.ellipse_window();
    for i in 0..7u64 {
        let x = 70.0 + i as f64 * 230.0;
        s.pen.rect(x, 480.0, x + 190.0, FLOOR_Y, [70, 78, 104], 1.0);
        for j in 0..4u32 {
            let on = noise((s.t * 2.0) as u64 + i, u64::from(j)) > 0.5;
            let c = if on { [120, 240, 160] } else { [200, 80, 90] };
            s.pen
                .ell(x + 30.0 + f64::from(j) * 42.0, 520.0, 9.0, 9.0, c, 1.0);
        }
    }
}

impl S<'_, '_> {
    /// Draws the starry window of the spaceship.
    fn ellipse_window(&mut self) {
        self.pen.rect(380.0, 100.0, 1220.0, 440.0, [8, 10, 24], 1.0);
        self.stars_in(380.0, 100.0, 1220.0, 440.0);
        self.el(
            980.0,
            280.0,
            110.0,
            110.0,
            mix(self.look.accent, [90, 60, 150], 0.5),
        );
        self.ln(
            (380.0, 100.0),
            (1220.0, 100.0),
            self.ol * 2.0,
            self.look.ink,
        );
        self.ln(
            (380.0, 440.0),
            (1220.0, 440.0),
            self.ol * 2.0,
            self.look.ink,
        );
    }

    /// Draws stars inside a rectangle.
    fn stars_in(&mut self, x0: f64, y0: f64, x1: f64, y1: f64) {
        for i in 0..60u32 {
            let x = x0 + noise(1, u64::from(i)) * (x1 - x0);
            let y = y0 + noise(2, u64::from(i)) * (y1 - y0);
            let tw = 0.5 + 0.5 * (self.t * 2.0 + f64::from(i)).sin();
            self.pen
                .ell(x, y, 2.0 + tw, 2.0 + tw, [255, 255, 240], 0.4 + 0.6 * tw);
        }
    }
}

/// Draws an office.
fn office(s: &mut S<'_, '_>) {
    s.room([214, 222, 230], [120, 128, 146]);
    s.window(160.0, 120.0, 520.0, 340.0, [190, 225, 245]);
    for i in 0..2 {
        let x = 300.0 + f64::from(i) * 700.0;
        s.bx(x, 520.0, x + 360.0, 560.0, [160, 120, 84]);
        s.bx(x + 20.0, 560.0, x + 50.0, 690.0, [130, 96, 70]);
        s.bx(x + 120.0, 440.0, x + 260.0, 520.0, [50, 56, 70]);
    }
}

/// Draws a street with houses and a road.
fn street(s: &mut S<'_, '_>) {
    s.outdoor([140, 206, 120]);
    s.cloud(300.0, 120.0, 1.0);
    s.cloud(1100.0, 200.0, 0.8);
    s.house(80.0, 360.0, 260.0, [240, 220, 170], [190, 90, 80], 1);
    s.house(560.0, 300.0, 230.0, [180, 210, 240], [90, 110, 170], 2);
    s.house(1020.0, 420.0, 280.0, [240, 190, 190], [120, 90, 130], 3);
    s.pen.rect(
        -200.0,
        FLOOR_Y + 30.0,
        WORLD_W + 200.0,
        WORLD_H + 200.0,
        [96, 98, 110],
        1.0,
    );
    s.pen.rect(
        -200.0,
        FLOOR_Y + 22.0,
        WORLD_W + 200.0,
        FLOOR_Y + 34.0,
        [200, 200, 205],
        1.0,
    );
    for i in 0..8 {
        let x = f64::from(i) * 220.0 - 40.0;
        s.pen.rect(x, 830.0, x + 110.0, 846.0, [240, 220, 120], 1.0);
    }
}

/// Draws a backyard with a fence and tree.
fn backyard(s: &mut S<'_, '_>) {
    s.outdoor([126, 200, 100]);
    s.cloud(500.0, 130.0, 1.1);
    s.bx(-60.0, 120.0, 520.0, FLOOR_Y - 20.0, [240, 222, 180]);
    s.window(100.0, 220.0, 150.0, 170.0, [190, 225, 245]);
    s.bx(330.0, 420.0, 430.0, FLOOR_Y - 20.0, [150, 100, 70]);
    for i in 0..14 {
        let x = 560.0 + f64::from(i) * 80.0;
        s.pl(
            &[
                (x, FLOOR_Y - 24.0),
                (x + 56.0, FLOOR_Y - 24.0),
                (x + 56.0, 450.0),
                (x + 28.0, 420.0),
                (x, 450.0),
            ],
            [244, 240, 228],
        );
    }
    s.tree(1350.0, FLOOR_Y, 420.0, [80, 160, 80]);
}

/// Draws a town square.
fn town_square(s: &mut S<'_, '_>) {
    s.outdoor(mix(s.look.ground, [210, 210, 214], 0.5));
    s.mountains(
        FLOOR_Y - 40.0,
        mix(s.look.sky_top, [120, 140, 170], 0.5),
        true,
        6,
    );
    for i in 0..4usize {
        let x = i as f64 * 420.0 - 30.0;
        let c = [
            [220, 170, 120],
            [180, 200, 220],
            [230, 190, 190],
            [200, 220, 180],
        ][i];
        s.bx(
            x,
            300.0 + (i % 2) as f64 * 60.0,
            x + 340.0,
            FLOOR_Y - 20.0,
            c,
        );
        s.pen.rect(
            x + 20.0,
            280.0 + (i % 2) as f64 * 60.0,
            x + 320.0,
            304.0 + (i % 2) as f64 * 60.0,
            [250, 252, 255],
            1.0,
        );
        for k in 0..3 {
            s.bx(
                x + 36.0 + f64::from(k) * 100.0,
                380.0 + (i % 2) as f64 * 60.0,
                x + 96.0 + f64::from(k) * 100.0,
                450.0 + (i % 2) as f64 * 60.0,
                [255, 236, 170],
            );
        }
    }
    s.bx(740.0, 150.0, 860.0, 420.0, [170, 130, 100]);
    s.el(800.0, 190.0, 50.0, 50.0, [250, 250, 245]);
}

/// Draws a snowy bus stop.
fn bus_stop(s: &mut S<'_, '_>) {
    s.outdoor([244, 246, 252]);
    s.mountains(
        FLOOR_Y - 20.0,
        mix(s.look.sky_top, [110, 130, 160], 0.6),
        true,
        3,
    );
    for x in [180.0, 360.0, 1360.0, 1480.0] {
        s.pine(x, FLOOR_Y + 10.0, 300.0, [48, 120, 84], true);
    }
    s.pen.rect(
        -200.0,
        FLOOR_Y + 30.0,
        WORLD_W + 200.0,
        WORLD_H + 200.0,
        [210, 214, 224],
        1.0,
    );
    s.bx(720.0, 400.0, 1120.0, 700.0, [200, 226, 240]);
    s.pen.rect(700.0, 380.0, 1140.0, 410.0, [200, 70, 70], 1.0);
    s.ln(
        (1220.0, 300.0),
        (1220.0, FLOOR_Y + 10.0),
        10.0,
        [90, 94, 104],
    );
    s.bx(1160.0, 230.0, 1280.0, 310.0, [250, 210, 60]);
    s.pen.text(1180.0, 262.0, "BUS", 18.0, s.look.ink);
}

/// Draws a mountain road.
fn mountain_road(s: &mut S<'_, '_>) {
    s.outdoor([236, 240, 248]);
    s.mountains(FLOOR_Y - 10.0, [120, 140, 176], true, 8);
    for i in 0..7 {
        s.pine(
            f64::from(i) * 250.0 + 40.0,
            FLOOR_Y + 20.0,
            240.0 + noise(5, i as u64) * 100.0,
            [50, 124, 88],
            true,
        );
    }
    s.pl(
        &[
            (560.0, FLOOR_Y + 20.0),
            (1040.0, FLOOR_Y + 20.0),
            (1500.0, WORLD_H + 40.0),
            (100.0, WORLD_H + 40.0),
        ],
        [120, 124, 136],
    );
}

/// Draws a playground with swings and a slide.
fn playground(s: &mut S<'_, '_>) {
    s.outdoor([130, 200, 110]);
    s.pen.ell(1250.0, 130.0, 70.0, 70.0, [255, 232, 120], 1.0);
    s.cloud(400.0, 150.0, 1.0);
    for i in 0..2 {
        let x = 160.0 + f64::from(i) * 300.0;
        s.ln((x, 340.0), (x - 40.0, FLOOR_Y), 12.0, [210, 80, 70]);
        s.ln((x, 340.0), (x + 40.0, FLOOR_Y), 12.0, [210, 80, 70]);
    }
    s.ln((160.0, 340.0), (460.0, 340.0), 14.0, [210, 80, 70]);
    for i in 0..2 {
        let x = 240.0 + f64::from(i) * 140.0;
        let sw = (s.t * 2.0 + f64::from(i)).sin() * 24.0;
        s.ln((x, 340.0), (x + sw, 560.0), 4.0, [60, 60, 70]);
        s.bx(x + sw - 30.0, 556.0, x + sw + 30.0, 574.0, [250, 210, 70]);
    }
    s.bx(1000.0, 300.0, 1060.0, 560.0, [90, 130, 210]);
    s.pl(
        &[
            (1060.0, 330.0),
            (1300.0, FLOOR_Y),
            (1380.0, FLOOR_Y),
            (1060.0, 280.0),
        ],
        [240, 200, 70],
    );
    s.tree(800.0, FLOOR_Y, 360.0, [70, 150, 80]);
}

/// Draws a meadow with flowers and a butterfly.
fn meadow(s: &mut S<'_, '_>) {
    s.outdoor([140, 214, 120]);
    s.pen.ell(1300.0, 150.0, 80.0, 80.0, [255, 232, 120], 1.0);
    for k in 0..12 {
        let a = TAU * f64::from(k) / 12.0 + s.t * 0.3;
        s.ln(
            (1300.0 + a.cos() * 96.0, 150.0 + a.sin() * 96.0),
            (1300.0 + a.cos() * 128.0, 150.0 + a.sin() * 128.0),
            8.0,
            [255, 220, 100],
        );
    }
    s.cloud(300.0, 120.0, 1.2);
    s.cloud(800.0, 210.0, 0.8);
    s.pen
        .ell(300.0, FLOOR_Y, 560.0, 190.0, [124, 202, 108], 1.0);
    s.pen
        .ell(1200.0, FLOOR_Y + 10.0, 640.0, 210.0, [112, 190, 100], 1.0);
    for i in 0..26 {
        let x = noise(4, i) * WORLD_W;
        let y = FLOOR_Y + 40.0 + noise(5, i) * 130.0;
        let c = [
            [255, 120, 150],
            [255, 220, 90],
            [190, 140, 250],
            [255, 255, 255],
        ][(i % 4) as usize];
        s.ln((x, y), (x, y + 24.0), 4.0, [60, 140, 70]);
        for k in 0..5 {
            let a = TAU * f64::from(k) / 5.0;
            s.pen
                .ell(x + a.cos() * 9.0, y + a.sin() * 9.0, 7.0, 7.0, c, 1.0);
        }
        s.pen.ell(x, y, 5.0, 5.0, [255, 230, 120], 1.0);
    }
    let bx = 700.0 + (s.t * 0.5).sin() * 160.0;
    let flap = (s.t * 14.0).sin().abs();
    s.pen.ell(
        bx - 12.0,
        420.0 + (s.t * 3.0).sin() * 16.0,
        14.0 * flap + 3.0,
        10.0,
        [255, 160, 190],
        1.0,
    );
    s.pen.ell(
        bx + 12.0,
        420.0 + (s.t * 3.0).sin() * 16.0,
        14.0 * flap + 3.0,
        10.0,
        [255, 160, 190],
        1.0,
    );
}

/// Draws a pond with ripples.
fn pond(s: &mut S<'_, '_>) {
    s.outdoor([140, 206, 120]);
    s.cloud(500.0, 140.0, 1.0);
    s.pen.ell(800.0, 790.0, 900.0, 130.0, [110, 190, 230], 1.0);
    for k in 0..3 {
        let r = ((s.t * 0.4 + f64::from(k) * 0.33).fract()) * 240.0;
        s.pen.ring(
            800.0,
            800.0,
            r + 20.0,
            4.0,
            [255, 255, 255],
            0.5 * (1.0 - r / 240.0),
        );
    }
    for (x, y) in [
        (300.0, 770.0),
        (560.0, 830.0),
        (1100.0, 790.0),
        (1300.0, 830.0),
    ] {
        s.el(x, y, 56.0, 16.0, [90, 180, 100]);
    }
    for x in [80.0, 140.0, 1500.0, 1450.0] {
        s.ln(
            (x, FLOOR_Y + 80.0),
            (x + (s.t * 2.0 + x).sin() * 8.0, 460.0),
            10.0,
            [80, 150, 70],
        );
        s.el(
            x + (s.t * 2.0 + x).sin() * 8.0,
            450.0,
            14.0,
            40.0,
            [130, 90, 60],
        );
    }
    s.tree(1250.0, FLOOR_Y - 20.0, 380.0, [80, 160, 90]);
}

/// Draws a forest with light beams.
fn forest(s: &mut S<'_, '_>) {
    s.outdoor([110, 170, 90]);
    s.pen.rect(
        -200.0,
        -200.0,
        WORLD_W + 200.0,
        FLOOR_Y,
        [150, 206, 160],
        1.0,
    );
    for i in 0..9 {
        let x = f64::from(i) * 200.0 + noise(2, i as u64) * 60.0;
        s.bx(x - 30.0, 0.0, x + 30.0, FLOOR_Y + 10.0, [110, 80, 56]);
        s.el(
            x,
            90.0 + noise(3, i as u64) * 60.0,
            130.0,
            100.0,
            [64, 140, 80],
        );
    }
    for k in 0..4 {
        let x = 300.0 + f64::from(k) * 300.0;
        s.pl(
            &[
                (x, 0.0),
                (x + 70.0, 0.0),
                (x + 20.0, FLOOR_Y),
                (x - 90.0, FLOOR_Y),
            ],
            [255, 250, 200],
        );
    }
    for i in 0..5 {
        let x = 150.0 + f64::from(i) * 340.0;
        s.pen.ell(x, FLOOR_Y + 70.0, 34.0, 20.0, [230, 90, 90], 1.0);
        s.bx(
            x - 8.0,
            FLOOR_Y + 70.0,
            x + 8.0,
            FLOOR_Y + 110.0,
            [250, 245, 230],
        );
    }
}

/// Draws a night city skyline.
fn skyline(s: &mut S<'_, '_>) {
    let (a, b) = (s.look.sky_top, s.look.sky_bottom);
    s.grad(-200.0, -200.0, WORLD_W + 200.0, WORLD_H + 200.0, a, b);
    s.stars(40, 11);
    s.pen.ell(1200.0, 170.0, 80.0, 80.0, [250, 245, 220], 1.0);
    s.cloud(400.0, 220.0, 1.0);
    s.skyline(WORLD_H + 20.0, mix(b, [30, 30, 60], 0.6), 2, true);
    s.skyline(WORLD_H + 20.0, mix(b, [20, 20, 40], 0.8), 9, true);
    s.pen.rect(
        -200.0,
        FLOOR_Y + 60.0,
        WORLD_W + 200.0,
        WORLD_H + 200.0,
        [30, 30, 50],
        1.0,
    );
}

/// Draws a rooftop at dusk.
fn rooftop(s: &mut S<'_, '_>) {
    let (a, b) = (s.look.sky_top, s.look.sky_bottom);
    s.grad(-200.0, -200.0, WORLD_W + 200.0, FLOOR_Y, a, b);
    s.skyline(FLOOR_Y + 20.0, mix(b, [60, 60, 100], 0.6), 5, true);
    s.cloud(600.0, 150.0, 1.0);
    s.pen.rect(
        -200.0,
        FLOOR_Y - 10.0,
        WORLD_W + 200.0,
        WORLD_H + 200.0,
        [96, 98, 116],
        1.0,
    );
    s.pen.rect(
        -200.0,
        FLOOR_Y - 20.0,
        WORLD_W + 200.0,
        FLOOR_Y + 6.0,
        [150, 152, 168],
        1.0,
    );
    s.bx(1300.0, 420.0, 1460.0, FLOOR_Y - 20.0, [150, 110, 80]);
    s.ln((1100.0, FLOOR_Y - 20.0), (1100.0, 300.0), 6.0, [60, 60, 70]);
    s.ln((1050.0, 340.0), (1150.0, 340.0), 5.0, [60, 60, 70]);
}

/// Draws an alien planet.
fn alien_planet(s: &mut S<'_, '_>) {
    let (a, b) = (
        mix(s.look.sky_top, [90, 50, 140], 0.7),
        mix(s.look.sky_bottom, [240, 120, 160], 0.6),
    );
    s.grad(-200.0, -200.0, WORLD_W + 200.0, FLOOR_Y, a, b);
    s.stars(30, 21);
    s.pen.ell(300.0, 190.0, 100.0, 100.0, [250, 200, 120], 1.0);
    s.pen.ell(1250.0, 130.0, 52.0, 52.0, [140, 220, 250], 1.0);
    s.pen.ell(1230.0, 120.0, 52.0, 52.0, a, 0.8);
    s.pen.rect(
        -200.0,
        FLOOR_Y - 30.0,
        WORLD_W + 200.0,
        WORLD_H + 200.0,
        [120, 70, 150],
        1.0,
    );
    for i in 0..6 {
        let x = 100.0 + f64::from(i) * 280.0;
        let h = 160.0 + noise(6, i as u64) * 160.0;
        s.ln(
            (x, FLOOR_Y),
            (x + (s.t + x).sin() * 10.0, FLOOR_Y - h),
            14.0,
            [90, 190, 150],
        );
        s.el(
            x + (s.t + x).sin() * 10.0,
            FLOOR_Y - h - 20.0,
            70.0,
            40.0,
            [250, 120, 180],
        );
        s.pen.ell(
            x + (s.t + x).sin() * 10.0 - 18.0,
            FLOOR_Y - h - 24.0,
            8.0,
            8.0,
            [255, 240, 170],
            1.0,
        );
    }
    for i in 0..4 {
        s.el(
            220.0 + f64::from(i) * 400.0,
            FLOOR_Y + 110.0,
            70.0,
            22.0,
            [100, 50, 130],
        );
    }
}

/// Draws an alien city.
fn alien_city(s: &mut S<'_, '_>) {
    let (a, b) = (
        mix(s.look.sky_top, [20, 20, 70], 0.8),
        mix(s.look.sky_bottom, [90, 40, 130], 0.7),
    );
    s.grad(-200.0, -200.0, WORLD_W + 200.0, WORLD_H + 200.0, a, b);
    s.stars(30, 31);
    s.skyline(FLOOR_Y + 40.0, [50, 40, 100], 12, true);
    for i in 0..5 {
        let x = 150.0 + f64::from(i) * 330.0;
        s.pen
            .rect(x, 200.0, x + 40.0, FLOOR_Y + 40.0, [70, 60, 130], 1.0);
        s.el(x + 20.0, 190.0, 60.0, 24.0, s.look.accent);
    }
    let sx = (s.t * 80.0).rem_euclid(WORLD_W + 400.0) - 200.0;
    s.el(sx, 240.0, 70.0, 22.0, [190, 210, 230]);
    s.pen.ell(sx, 224.0, 34.0, 22.0, [120, 230, 250], 0.9);
    s.pen.rect(
        -200.0,
        FLOOR_Y + 30.0,
        WORLD_W + 200.0,
        WORLD_H + 200.0,
        [44, 36, 90],
        1.0,
    );
    for i in 0..9 {
        let x = f64::from(i) * 200.0;
        s.pen.rect(
            x,
            FLOOR_Y + 60.0,
            x + 120.0,
            FLOOR_Y + 70.0,
            s.look.accent,
            0.6,
        );
    }
}

/// Draws an empty starry void.
fn void(s: &mut S<'_, '_>) {
    s.grad(
        -200.0,
        -200.0,
        WORLD_W + 200.0,
        WORLD_H + 200.0,
        [8, 6, 24],
        [48, 20, 80],
    );
    s.stars(90, 41);
    for k in 0..5 {
        let a = f64::from(k) * 1.3 + s.t * 0.1;
        s.pen.ell(
            800.0 + a.cos() * 500.0,
            340.0 + a.sin() * 170.0,
            150.0,
            80.0,
            s.look.accent,
            0.08,
        );
    }
    s.el(800.0, FLOOR_Y + 60.0, 560.0, 50.0, [70, 56, 120]);
    for i in 0..4 {
        let bob = (s.t + f64::from(i)).sin() * 12.0;
        s.el(
            240.0 + f64::from(i) * 380.0,
            240.0 + bob + f64::from(i % 2) * 120.0,
            70.0,
            26.0,
            [90, 76, 150],
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::registry::shows::shows;
    use crate::show::cast::hex;
    use crate::show::draw::Canvas;

    /// Checks that every set in every style fills the frame.
    #[test]
    fn every_set_in_every_format_fills_the_frame() {
        for (key, fmt) in &shows().formats {
            let look = Look {
                sky_top: hex(&fmt.palette.sky[0]),
                sky_bottom: hex(&fmt.palette.sky[1]),
                ground: hex(&fmt.palette.ground),
                ink: hex(&fmt.palette.ink),
                accent: hex(&fmt.palette.accent),
                art: Art::parse(&fmt.art),
            };
            let mut sets: Vec<&str> = fmt.sets.iter().map(String::as_str).collect();
            sets.push("nowhere");
            for set in sets {
                let mut cv = Canvas::new(160, 90);
                let mut pen = Pen::new(&mut cv, WORLD_W / 2.0, WORLD_H / 2.0, 1.0);
                draw_set(&mut pen, set, &look, 1.3);
                let frame = cv.downsample(1);
                let black = frame
                    .rgb
                    .as_chunks::<3>()
                    .0
                    .iter()
                    .filter(|p| **p == [0, 0, 0])
                    .count();
                assert!(
                    black < 160 * 90 / 20,
                    "{key}/{set} leaves the frame empty ({black})"
                );
            }
        }
    }
}
