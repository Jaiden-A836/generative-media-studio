//! A small anti-aliased 2D canvas. Everything is drawn at twice the output
//! size and averaged down, so edges stay smooth without a coverage rasterizer.

#![allow(clippy::too_many_arguments, clippy::needless_range_loop)]

use font8x8::legacy::BASIC_LEGACY;

use super::cast::Color;
use crate::cinema::raster::{Frame, fold_ascii};

/// World width the stage is designed in.
pub const WORLD_W: f64 = 1600.0;
/// World height the stage is designed in.
pub const WORLD_H: f64 = 900.0;

/// Mixes two colours; `t` is the share of `b`.
pub fn mix(a: Color, b: Color, t: f64) -> Color {
    let t = t.clamp(0.0, 1.0);
    let ch = |i: usize| (f64::from(a[i]) * (1.0 - t) + f64::from(b[i]) * t).round() as u8;
    [ch(0), ch(1), ch(2)]
}

/// Scales brightness.
pub fn shade(c: Color, f: f64) -> Color {
    let ch = |i: usize| (f64::from(c[i]) * f).clamp(0.0, 255.0) as u8;
    [ch(0), ch(1), ch(2)]
}

/// Hash of integers to `[0, 1)`, used for stable decoration and jitter.
pub fn noise(a: u64, b: u64) -> f64 {
    let mut x = a
        .wrapping_mul(0x9e37_79b9_7f4a_7c15)
        .wrapping_add(b.wrapping_mul(0xbf58_476d_1ce4_e5b9))
        .wrapping_add(0x94d0_49bb_1331_11eb);
    x ^= x >> 30;
    x = x.wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x ^= x >> 27;
    x = x.wrapping_mul(0x94d0_49bb_1331_11eb);
    x ^= x >> 31;
    (x >> 11) as f64 / (1u64 << 53) as f64
}

/// An RGB raster with alpha-blended shape fills.
pub struct Canvas {
    pub w: usize,
    pub h: usize,
    px: Vec<u8>,
}

impl Canvas {
    /// Black canvas.
    pub fn new(w: usize, h: usize) -> Self {
        Self {
            w,
            h,
            px: vec![0; w * h * 3],
        }
    }

    /// Fills everything with one colour.
    pub fn clear(&mut self, c: Color) {
        for p in self.px.as_chunks_mut::<3>().0 {
            p.copy_from_slice(&c);
        }
    }

    /// Blends a colour into a pixel with an opacity.
    fn blend(&mut self, x: usize, y: usize, c: Color, a: f64) {
        let i = (y * self.w + x) * 3;
        if a >= 0.999 {
            self.px[i..i + 3].copy_from_slice(&c);
        } else {
            for k in 0..3 {
                let d = f64::from(self.px[i + k]);
                self.px[i + k] = (d + (f64::from(c[k]) - d) * a).round() as u8;
            }
        }
    }

    /// Returns the covered pixel span of an edge on a scanline.
    fn span(&mut self, y: i64, x0: f64, x1: f64, c: Color, a: f64) {
        if y < 0 || y >= self.h as i64 {
            return;
        }
        let xa = (x0 - 0.5).ceil().max(0.0) as i64;
        let xb = (x1 - 0.5).ceil().min(self.w as f64) as i64;
        for x in xa..xb {
            self.blend(x as usize, y as usize, c, a);
        }
    }

    /// Fills the rows `y0..y1` with a vertical gradient.
    pub fn gradient(&mut self, y0: f64, y1: f64, top: Color, bottom: Color) {
        let (ya, yb) = (y0.max(0.0) as usize, (y1.min(self.h as f64)) as usize);
        let span = (y1 - y0).max(1.0);
        for y in ya..yb {
            let c = mix(top, bottom, (y as f64 - y0) / span);
            for x in 0..self.w {
                let i = (y * self.w + x) * 3;
                self.px[i..i + 3].copy_from_slice(&c);
            }
        }
    }

    /// Even-odd fill of one or more closed loops.
    pub fn fill_loops(&mut self, loops: &[Vec<(f64, f64)>], c: Color, a: f64) {
        if a <= 0.0 {
            return;
        }
        let (mut ymin, mut ymax) = (f64::MAX, f64::MIN);
        for l in loops {
            for p in l {
                ymin = ymin.min(p.1);
                ymax = ymax.max(p.1);
            }
        }
        if ymin > ymax {
            return;
        }
        let ya = ymin.floor().max(0.0) as i64;
        let yb = ymax.ceil().min(self.h as f64) as i64;
        let mut xs: Vec<f64> = Vec::new();
        for y in ya..yb {
            let yc = y as f64 + 0.5;
            xs.clear();
            for l in loops {
                let n = l.len();
                for i in 0..n {
                    let (p, q) = (l[i], l[(i + 1) % n]);
                    if (p.1 <= yc && q.1 > yc) || (q.1 <= yc && p.1 > yc) {
                        xs.push(p.0 + (yc - p.1) / (q.1 - p.1) * (q.0 - p.0));
                    }
                }
            }
            xs.sort_by(f64::total_cmp);
            for pair in xs.as_chunks::<2>().0 {
                self.span(y, pair[0], pair[1], c, a);
            }
        }
    }

    /// Filled axis-aligned ellipse.
    pub fn fill_ellipse(&mut self, cx: f64, cy: f64, rx: f64, ry: f64, c: Color, a: f64) {
        if rx <= 0.0 || ry <= 0.0 {
            return;
        }
        let ya = (cy - ry).floor().max(0.0) as i64;
        let yb = (cy + ry).ceil().min(self.h as f64) as i64;
        for y in ya..yb {
            let dy = (y as f64 + 0.5 - cy) / ry;
            if dy.abs() < 1.0 {
                let half = rx * (1.0 - dy * dy).sqrt();
                self.span(y, cx - half, cx + half, c, a);
            }
        }
    }

    /// Filled axis-aligned rectangle.
    pub fn fill_rect(&mut self, x0: f64, y0: f64, x1: f64, y1: f64, c: Color, a: f64) {
        let ya = y0.round().max(0.0) as i64;
        let yb = y1.round().min(self.h as f64) as i64;
        for y in ya..yb {
            self.span(y, x0, x1, c, a);
        }
    }

    /// Draws 8x8 bitmap text with its top-left at `(x, y)`; `px` is the size
    /// of one font pixel.
    pub fn text(&mut self, x: f64, y: f64, text: &str, px: f64, c: Color, a: f64) {
        let mut cx = x;
        for ch in text.chars() {
            let glyph = BASIC_LEGACY[usize::from(fold_ascii(ch)) & 0x7f];
            for (row, bits) in glyph.iter().enumerate() {
                for col in 0..8 {
                    if bits >> col & 1 == 1 {
                        let (gx, gy) = (cx + col as f64 * px, y + row as f64 * px);
                        self.fill_rect(gx, gy, gx + px, gy + px, c, a);
                    }
                }
            }
            cx += 8.0 * px;
        }
    }

    /// Averages `factor` x `factor` blocks into a smaller frame.
    pub fn downsample(&self, factor: usize) -> Frame {
        let (w, h) = (self.w / factor, self.h / factor);
        let mut out = Frame::new(w, h);
        let div = (factor * factor) as u32;
        for y in 0..h {
            for x in 0..w {
                let mut sum = [0u32; 3];
                for dy in 0..factor {
                    for dx in 0..factor {
                        let i = ((y * factor + dy) * self.w + x * factor + dx) * 3;
                        for k in 0..3 {
                            sum[k] += u32::from(self.px[i + k]);
                        }
                    }
                }
                let o = (y * w + x) * 3;
                for k in 0..3 {
                    out.rgb[o + k] = (sum[k] / div) as u8;
                }
            }
        }
        out
    }
}

/// Draws in world units through a camera onto a canvas.
pub struct Pen<'a> {
    pub cv: &'a mut Canvas,
    /// Canvas pixels per world unit.
    pub s: f64,
    ox: f64,
    oy: f64,
    /// Line-boil amplitude in world units, and the step it was drawn at.
    pub boil: f64,
    pub boil_step: u64,
}

impl<'a> Pen<'a> {
    /// Camera looking at `(cx, cy)` with `zoom`; zoom 1 shows the whole stage.
    pub fn new(cv: &'a mut Canvas, cx: f64, cy: f64, zoom: f64) -> Self {
        let s = cv.w as f64 / WORLD_W * zoom;
        let ox = cv.w as f64 / 2.0 - cx * s;
        let oy = cv.h as f64 / 2.0 - cy * s;
        Self {
            cv,
            s,
            ox,
            oy,
            boil: 0.0,
            boil_step: 0,
        }
    }

    /// World point to canvas pixels.
    pub fn at(&self, x: f64, y: f64) -> (f64, f64) {
        (self.ox + x * self.s, self.oy + y * self.s)
    }

    /// World rectangle visible through the camera.
    pub fn view(&self) -> (f64, f64, f64, f64) {
        (
            -self.ox / self.s,
            -self.oy / self.s,
            (self.cv.w as f64 - self.ox) / self.s,
            (self.cv.h as f64 - self.oy) / self.s,
        )
    }

    /// Returns a small line wobble for the hand-drawn look.
    fn wobble(&self, p: (f64, f64), i: usize) -> (f64, f64) {
        if self.boil <= 0.0 {
            return p;
        }
        let k = (p.0 * 3.0 + p.1 * 7.0) as i64 as u64 ^ (i as u64) << 20;
        (
            p.0 + (noise(k, self.boil_step) - 0.5) * 2.0 * self.boil,
            p.1 + (noise(k ^ 0x55, self.boil_step) - 0.5) * 2.0 * self.boil,
        )
    }

    /// Filled polygon.
    pub fn poly(&mut self, pts: &[(f64, f64)], c: Color, a: f64) {
        let l: Vec<(f64, f64)> = pts
            .iter()
            .enumerate()
            .map(|(i, p)| {
                let w = self.wobble(*p, i);
                self.at(w.0, w.1)
            })
            .collect();
        self.cv.fill_loops(&[l], c, a);
    }

    /// Polygon with an outline `w` world units wide.
    pub fn poly_ink(&mut self, pts: &[(f64, f64)], fill: Color, ink: Color, w: f64) {
        self.poly(pts, fill, 1.0);
        if w > 0.0 {
            let n = pts.len();
            for i in 0..n {
                self.line(pts[i], pts[(i + 1) % n], w, ink);
            }
        }
    }

    /// Filled ellipse.
    pub fn ell(&mut self, cx: f64, cy: f64, rx: f64, ry: f64, c: Color, a: f64) {
        let w = self.wobble((cx, cy), 0);
        let (px, py) = self.at(w.0, w.1);
        self.cv.fill_ellipse(px, py, rx * self.s, ry * self.s, c, a);
    }

    /// Ellipse with an outline.
    pub fn ell_ink(&mut self, cx: f64, cy: f64, rx: f64, ry: f64, fill: Color, ink: Color, w: f64) {
        if w > 0.0 {
            self.ell(cx, cy, rx + w, ry + w, ink, 1.0);
        }
        self.ell(cx, cy, rx, ry, fill, 1.0);
    }

    /// Rotated ellipse as a polygon.
    pub fn ell_rot(&mut self, cx: f64, cy: f64, rx: f64, ry: f64, rot: f64, c: Color, a: f64) {
        let pts = ellipse_points(cx, cy, rx, ry, rot, 28);
        self.poly(&pts, c, a);
    }

    /// Rotated ellipse with an outline.
    pub fn ell_rot_ink(
        &mut self,
        cx: f64,
        cy: f64,
        rx: f64,
        ry: f64,
        rot: f64,
        fill: Color,
        ink: Color,
        w: f64,
    ) {
        if w > 0.0 {
            self.ell_rot(cx, cy, rx + w, ry + w, rot, ink, 1.0);
        }
        self.ell_rot(cx, cy, rx, ry, rot, fill, 1.0);
    }

    /// Axis-aligned rectangle.
    pub fn rect(&mut self, x0: f64, y0: f64, x1: f64, y1: f64, c: Color, a: f64) {
        let (ax, ay) = self.at(x0, y0);
        let (bx, by) = self.at(x1, y1);
        self.cv.fill_rect(ax, ay, bx, by, c, a);
    }

    /// Rectangle with rounded corners of radius `r`.
    pub fn rrect(&mut self, x0: f64, y0: f64, x1: f64, y1: f64, r: f64, c: Color, a: f64) {
        let r = r.min((x1 - x0) / 2.0).min((y1 - y0) / 2.0).max(0.0);
        let mut pts = Vec::new();
        for (cx, cy, start) in [
            (x1 - r, y0 + r, -90.0_f64),
            (x1 - r, y1 - r, 0.0),
            (x0 + r, y1 - r, 90.0),
            (x0 + r, y0 + r, 180.0),
        ] {
            for k in 0..=6 {
                let ang = (start + 15.0 * f64::from(k)).to_radians();
                pts.push((cx + r * ang.cos(), cy + r * ang.sin()));
            }
        }
        self.poly(&pts, c, a);
    }

    /// Rounded rectangle with an outline.
    pub fn rrect_ink(
        &mut self,
        x0: f64,
        y0: f64,
        x1: f64,
        y1: f64,
        r: f64,
        fill: Color,
        ink: Color,
        w: f64,
    ) {
        if w > 0.0 {
            self.rrect(x0 - w, y0 - w, x1 + w, y1 + w, r + w, ink, 1.0);
        }
        self.rrect(x0, y0, x1, y1, r, fill, 1.0);
    }

    /// Thick line with round ends.
    pub fn line(&mut self, a: (f64, f64), b: (f64, f64), w: f64, c: Color) {
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let len = dx.hypot(dy);
        let half = w / 2.0;
        if len < 1e-6 {
            self.ell(a.0, a.1, half, half, c, 1.0);
            return;
        }
        let (nx, ny) = (-dy / len * half, dx / len * half);
        self.poly(
            &[
                (a.0 + nx, a.1 + ny),
                (b.0 + nx, b.1 + ny),
                (b.0 - nx, b.1 - ny),
                (a.0 - nx, a.1 - ny),
            ],
            c,
            1.0,
        );
        self.ell(a.0, a.1, half, half, c, 1.0);
        self.ell(b.0, b.1, half, half, c, 1.0);
    }

    /// Thick open polyline.
    pub fn path(&mut self, pts: &[(f64, f64)], w: f64, c: Color) {
        for pair in pts.windows(2) {
            self.line(pair[0], pair[1], w, c);
        }
    }

    /// Quadratic curve through control point `m`.
    pub fn curve(&mut self, a: (f64, f64), m: (f64, f64), b: (f64, f64), w: f64, c: Color) {
        let pts: Vec<(f64, f64)> = (0..=10)
            .map(|i| {
                let t = f64::from(i) / 10.0;
                let u = 1.0 - t;
                (
                    u * u * a.0 + 2.0 * u * t * m.0 + t * t * b.0,
                    u * u * a.1 + 2.0 * u * t * m.1 + t * t * b.1,
                )
            })
            .collect();
        self.path(&pts, w, c);
    }

    /// Ring between two radii.
    pub fn ring(&mut self, cx: f64, cy: f64, r: f64, w: f64, c: Color, a: f64) {
        let outer: Vec<(f64, f64)> = ellipse_points(cx, cy, r + w / 2.0, r + w / 2.0, 0.0, 40)
            .iter()
            .map(|p| self.at(p.0, p.1))
            .collect();
        let inner: Vec<(f64, f64)> = ellipse_points(
            cx,
            cy,
            (r - w / 2.0).max(0.1),
            (r - w / 2.0).max(0.1),
            0.0,
            40,
        )
        .iter()
        .map(|p| self.at(p.0, p.1))
        .collect();
        self.cv.fill_loops(&[outer, inner], c, a);
    }

    /// Text with its top-left at a world point; `size` is the glyph height.
    pub fn text(&mut self, x: f64, y: f64, text: &str, size: f64, c: Color) {
        let (px, py) = self.at(x, y);
        self.cv.text(px, py, text, size / 8.0 * self.s, c, 1.0);
    }
}

/// Points around an ellipse, optionally rotated.
pub fn ellipse_points(cx: f64, cy: f64, rx: f64, ry: f64, rot: f64, n: usize) -> Vec<(f64, f64)> {
    let (sr, cr) = rot.sin_cos();
    (0..n)
        .map(|i| {
            let a = std::f64::consts::TAU * i as f64 / n as f64;
            let (x, y) = (rx * a.cos(), ry * a.sin());
            (cx + x * cr - y * sr, cy + x * sr + y * cr)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Counts pixels that are lit above a level.
    fn lit(frame: &Frame, c: Color) -> usize {
        frame
            .rgb
            .as_chunks::<3>()
            .0
            .iter()
            .filter(|p| **p == c)
            .count()
    }

    /// Checks that an ellipse covers about the expected area.
    #[test]
    fn ellipse_area_is_about_right() {
        let mut cv = Canvas::new(200, 200);
        cv.fill_ellipse(100.0, 100.0, 50.0, 50.0, [255, 0, 0], 1.0);
        let frame = cv.downsample(1);
        let area = lit(&frame, [255, 0, 0]) as f64;
        assert!(
            (area / (std::f64::consts::PI * 2500.0) - 1.0).abs() < 0.03,
            "{area}"
        );
    }

    /// Checks that a filled polygon matches a rectangle.
    #[test]
    fn polygon_fill_matches_a_rectangle() {
        let mut cv = Canvas::new(100, 100);
        cv.fill_loops(
            &[vec![(10.0, 10.0), (60.0, 10.0), (60.0, 40.0), (10.0, 40.0)]],
            [0, 255, 0],
            1.0,
        );
        assert_eq!(lit(&cv.downsample(1), [0, 255, 0]), 50 * 30);
    }

    /// Checks that rings leave the middle empty.
    #[test]
    fn rings_leave_the_middle_empty() {
        let mut cv = Canvas::new(200, 200);
        let mut pen = Pen::new(&mut cv, WORLD_W / 2.0, WORLD_H / 2.0, 1.0);
        pen.ring(800.0, 450.0, 100.0, 20.0, [255, 255, 255], 1.0);
        let frame = cv.downsample(1);
        assert_eq!(frame.get(100, 100), [0, 0, 0]);
        assert!(lit(&frame, [255, 255, 255]) > 100);
    }

    /// Checks that camera zoom scales and centres the view.
    #[test]
    fn camera_zoom_scales_and_centers() {
        let mut cv = Canvas::new(160, 90);
        let pen = Pen::new(&mut cv, 400.0, 300.0, 2.0);
        let (x, y) = pen.at(400.0, 300.0);
        assert!((x - 80.0).abs() < 1e-9 && (y - 45.0).abs() < 1e-9);
        assert!((pen.s - 0.2).abs() < 1e-9);
    }

    /// Checks that text draws pixels and blends with alpha.
    #[test]
    fn text_draws_pixels_and_alpha_blends() {
        let mut cv = Canvas::new(100, 40);
        cv.clear([0, 0, 0]);
        cv.text(2.0, 2.0, "Hi", 2.0, [255, 255, 255], 1.0);
        let frame = cv.downsample(1);
        assert!(lit(&frame, [255, 255, 255]) > 20);
        cv.fill_rect(0.0, 0.0, 100.0, 40.0, [255, 0, 0], 0.5);
        assert_eq!(cv.downsample(1).get(99, 39), [128, 0, 0]);
    }
}
