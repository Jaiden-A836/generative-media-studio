//! Minimal software rasterizer: RGB frames with lines, polygons, ellipses
//! and an 8x8 bitmap font. Everything clips to the frame, so callers may
//! pass coordinates far outside it.

use font8x8::legacy::BASIC_LEGACY;

/// An 8-bit RGB image.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frame {
    pub width: usize,
    pub height: usize,
    /// Row-major, three bytes per pixel.
    pub rgb: Vec<u8>,
}

/// RGB color.
pub type Rgb = [u8; 3];

impl Frame {
    /// Black frame.
    pub fn new(width: usize, height: usize) -> Self {
        Self {
            width,
            height,
            rgb: vec![0; width * height * 3],
        }
    }

    /// Pixel at `(x, y)`; out-of-range reads give black.
    pub fn get(&self, x: usize, y: usize) -> Rgb {
        if x >= self.width || y >= self.height {
            return [0; 3];
        }
        let i = (y * self.width + x) * 3;
        [self.rgb[i], self.rgb[i + 1], self.rgb[i + 2]]
    }

    /// Sets a pixel, ignoring coordinates outside the frame.
    pub fn put(&mut self, x: i64, y: i64, color: Rgb) {
        if x < 0 || y < 0 || x >= self.width as i64 || y >= self.height as i64 {
            return;
        }
        let i = (y as usize * self.width + x as usize) * 3;
        self.rgb[i..i + 3].copy_from_slice(&color);
    }

    /// Fills a rectangle (clipped).
    pub fn fill_rect(&mut self, x0: i64, y0: i64, x1: i64, y1: i64, color: Rgb) {
        let (xa, xb) = (x0.max(0), x1.min(self.width as i64));
        let (ya, yb) = (y0.max(0), y1.min(self.height as i64));
        for y in ya..yb {
            for x in xa..xb {
                self.put(x, y, color);
            }
        }
    }

    /// One-pixel line using Bresenham after clipping to the frame.
    pub fn line(&mut self, a: (f64, f64), b: (f64, f64), color: Rgb) {
        let Some((p, q)) = clip_line(a, b, self.width as f64 - 1.0, self.height as f64 - 1.0)
        else {
            return;
        };
        let (mut x0, mut y0) = (p.0.round() as i64, p.1.round() as i64);
        let (x1, y1) = (q.0.round() as i64, q.1.round() as i64);
        let dx = (x1 - x0).abs();
        let dy = -(y1 - y0).abs();
        let sx = if x0 < x1 { 1 } else { -1 };
        let sy = if y0 < y1 { 1 } else { -1 };
        let mut err = dx + dy;
        loop {
            self.put(x0, y0, color);
            if x0 == x1 && y0 == y1 {
                break;
            }
            let e2 = 2 * err;
            if e2 >= dy {
                err += dy;
                x0 += sx;
            }
            if e2 <= dx {
                err += dx;
                y0 += sy;
            }
        }
    }

    /// Filled polygon (even-odd rule) with an optional one-pixel outline.
    pub fn polygon(&mut self, points: &[(f64, f64)], fill: Rgb, outline: Option<Rgb>) {
        if points.len() < 3 {
            return;
        }
        let min_y = points.iter().map(|p| p.1).fold(f64::INFINITY, f64::min);
        let max_y = points.iter().map(|p| p.1).fold(f64::NEG_INFINITY, f64::max);
        if !min_y.is_finite() || !max_y.is_finite() {
            return;
        }
        let y_start = min_y.floor().max(0.0) as i64;
        let y_end = max_y.ceil().min(self.height as f64 - 1.0) as i64;
        let mut crossings: Vec<f64> = Vec::new();
        for y in y_start..=y_end {
            let scan = y as f64 + 0.5;
            crossings.clear();
            for i in 0..points.len() {
                let (a, b) = (points[i], points[(i + 1) % points.len()]);
                if (a.1 <= scan && b.1 > scan) || (b.1 <= scan && a.1 > scan) {
                    crossings.push(a.0 + (scan - a.1) / (b.1 - a.1) * (b.0 - a.0));
                }
            }
            crossings.sort_by(f64::total_cmp);
            for pair in crossings.as_chunks::<2>().0 {
                let x_start = (pair[0] - 0.5).ceil().max(0.0) as i64;
                let x_end = (pair[1] - 0.5).floor().min(self.width as f64 - 1.0) as i64;
                for x in x_start..=x_end {
                    self.put(x, y, fill);
                }
            }
        }
        if let Some(edge) = outline {
            for i in 0..points.len() {
                self.line(points[i], points[(i + 1) % points.len()], edge);
            }
        }
    }

    /// Filled axis-aligned ellipse inscribed in the box.
    pub fn ellipse(&mut self, x0: f64, y0: f64, x1: f64, y1: f64, fill: Rgb) {
        let (cx, cy) = ((x0 + x1) * 0.5, (y0 + y1) * 0.5);
        let (rx, ry) = (
            ((x1 - x0) * 0.5).abs().max(0.5),
            ((y1 - y0) * 0.5).abs().max(0.5),
        );
        let ya = (cy - ry).floor().max(0.0) as i64;
        let yb = (cy + ry).ceil().min(self.height as f64 - 1.0) as i64;
        let xa = (cx - rx).floor().max(0.0) as i64;
        let xb = (cx + rx).ceil().min(self.width as f64 - 1.0) as i64;
        for y in ya..=yb {
            for x in xa..=xb {
                let nx = (x as f64 + 0.5 - cx) / rx;
                let ny = (y as f64 + 0.5 - cy) / ry;
                if nx * nx + ny * ny <= 1.0 {
                    self.put(x, y, fill);
                }
            }
        }
    }

    /// Draws ASCII text with the 8x8 bitmap font, `scale` pixels per dot.
    pub fn text(&mut self, x: i64, y: i64, text: &str, color: Rgb, scale: usize) {
        let scale = scale.max(1) as i64;
        let mut cursor = x;
        for ch in text.chars() {
            let glyph = BASIC_LEGACY[fold_ascii(ch) as usize];
            for (row, bits) in glyph.iter().enumerate() {
                for col in 0..8 {
                    if bits & (1 << col) != 0 {
                        self.fill_rect(
                            cursor + col * scale,
                            y + row as i64 * scale,
                            cursor + (col + 1) * scale,
                            y + (row as i64 + 1) * scale,
                            color,
                        );
                    }
                }
            }
            cursor += 8 * scale;
        }
    }

    /// Row-major RGB bytes.
    pub fn as_bytes(&self) -> &[u8] {
        &self.rgb
    }
}

/// Maps a character to something the 8x8 font can draw.
pub fn fold_ascii(ch: char) -> u8 {
    match ch {
        '\u{2014}' | '\u{2013}' => b'-',
        '\u{2018}' | '\u{2019}' => b'\'',
        '\u{201C}' | '\u{201D}' => b'"',
        '\u{00B0}' => b'o',
        c if c.is_ascii() && !c.is_ascii_control() => c as u8,
        _ => b'?',
    }
}

/// Liang-Barsky clip of a segment to `[0, max_x] x [0, max_y]`.
fn clip_line(
    a: (f64, f64),
    b: (f64, f64),
    max_x: f64,
    max_y: f64,
) -> Option<((f64, f64), (f64, f64))> {
    if ![a.0, a.1, b.0, b.1].iter().all(|v| v.is_finite()) {
        return None;
    }
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let (mut t0, mut t1) = (0.0_f64, 1.0_f64);
    for (p, q) in [(-dx, a.0), (dx, max_x - a.0), (-dy, a.1), (dy, max_y - a.1)] {
        if p == 0.0 {
            if q < 0.0 {
                return None;
            }
        } else {
            let r = q / p;
            if p < 0.0 {
                t0 = t0.max(r);
            } else {
                t1 = t1.min(r);
            }
            if t0 > t1 {
                return None;
            }
        }
    }
    Some((
        (a.0 + t0 * dx, a.1 + t0 * dy),
        (a.0 + t1 * dx, a.1 + t1 * dy),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    const WHITE: Rgb = [255; 3];

    fn lit(frame: &Frame) -> usize {
        frame.rgb.chunks(3).filter(|p| p[0] > 0).count()
    }

    #[test]
    fn polygon_fills_expected_area() {
        let mut f = Frame::new(20, 20);
        f.polygon(
            &[(2.0, 2.0), (12.0, 2.0), (12.0, 12.0), (2.0, 12.0)],
            WHITE,
            None,
        );
        assert_eq!(lit(&f), 100);
        assert_eq!(f.get(5, 5), WHITE);
        assert_eq!(f.get(13, 5), [0; 3]);
    }

    #[test]
    fn huge_coordinates_do_not_hang_or_panic() {
        let mut f = Frame::new(64, 36);
        f.line((-1e12, -1e12), (1e12, 1e12), WHITE);
        f.polygon(&[(-1e9, -1e9), (1e9, -1e9), (1e9, 1e9)], WHITE, Some(WHITE));
        f.ellipse(-1e9, -1e9, 1e9, 1e9, WHITE);
        f.line((f64::NAN, 0.0), (5.0, 5.0), WHITE);
        assert!(lit(&f) > 0);
    }

    #[test]
    fn line_touches_both_ends() {
        let mut f = Frame::new(10, 10);
        f.line((1.0, 1.0), (8.0, 6.0), WHITE);
        assert_eq!(f.get(1, 1), WHITE);
        assert_eq!(f.get(8, 6), WHITE);
    }

    #[test]
    fn ellipse_is_round() {
        let mut f = Frame::new(40, 40);
        f.ellipse(10.0, 10.0, 30.0, 30.0, WHITE);
        assert_eq!(f.get(20, 20), WHITE);
        assert_eq!(f.get(10, 10), [0; 3]);
        let area = lit(&f) as f64;
        assert!(
            (area - std::f64::consts::PI * 100.0).abs() < 25.0,
            "area {area}"
        );
    }

    #[test]
    fn text_draws_and_clips() {
        let mut f = Frame::new(40, 10);
        f.text(0, 0, "Hi \u{2014}", WHITE, 1);
        assert!(lit(&f) > 10);
        f.text(35, 5, "OVERFLOW", WHITE, 2);
        assert_eq!(fold_ascii('\u{2014}'), b'-');
        assert_eq!(fold_ascii('\n'), b'?');
    }
}
