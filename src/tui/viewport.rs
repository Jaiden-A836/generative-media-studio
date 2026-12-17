//! Draws a rendered frame into the terminal using half-block characters:
//! each cell shows two vertically stacked pixels.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::widgets::Widget;

use super::theme;
use crate::cinema::raster::{Frame, Rgb};

/// Box-filter downsample of `frame` to `out_w` x `out_h` pixels.
pub fn downsample(frame: &Frame, out_w: usize, out_h: usize) -> Vec<Rgb> {
    let mut out = Vec::with_capacity(out_w * out_h);
    if frame.width == 0 || frame.height == 0 || out_w == 0 || out_h == 0 {
        return out;
    }
    for oy in 0..out_h {
        let y0 = oy * frame.height / out_h;
        let y1 = ((oy + 1) * frame.height / out_h)
            .max(y0 + 1)
            .min(frame.height);
        for ox in 0..out_w {
            let x0 = ox * frame.width / out_w;
            let x1 = ((ox + 1) * frame.width / out_w)
                .max(x0 + 1)
                .min(frame.width);
            let mut sum = [0u32; 3];
            for y in y0..y1 {
                let row = y * frame.width * 3;
                for x in x0..x1 {
                    let i = row + x * 3;
                    sum[0] += u32::from(frame.rgb[i]);
                    sum[1] += u32::from(frame.rgb[i + 1]);
                    sum[2] += u32::from(frame.rgb[i + 2]);
                }
            }
            let n = ((y1 - y0) * (x1 - x0)) as u32;
            out.push([(sum[0] / n) as u8, (sum[1] / n) as u8, (sum[2] / n) as u8]);
        }
    }
    out
}

/// A frame shown scaled to fit its area, centered, keeping aspect ratio.
pub struct Viewport<'a> {
    pub frame: &'a Frame,
}

impl Widget for Viewport<'_> {
    fn render(self, area: Rect, buf: &mut Buffer) {
        if area.width == 0 || area.height == 0 {
            return;
        }
        let frame = self.frame;
        let max_w = f64::from(area.width);
        let max_h = f64::from(area.height) * 2.0;
        let scale = (max_w / frame.width as f64).min(max_h / frame.height as f64);
        let out_w = ((frame.width as f64 * scale) as usize).clamp(1, area.width as usize);
        let out_h =
            (((frame.height as f64 * scale) as usize).clamp(2, area.height as usize * 2)) & !1;
        let pixels = downsample(frame, out_w, out_h);
        let cells_h = out_h / 2;
        let x_off = (area.width as usize - out_w) / 2;
        let y_off = (area.height as usize - cells_h) / 2;
        for cy in 0..cells_h {
            for cx in 0..out_w {
                let top = pixels[(cy * 2) * out_w + cx];
                let bottom = pixels[(cy * 2 + 1) * out_w + cx];
                if let Some(cell) =
                    buf.cell_mut((area.x + (x_off + cx) as u16, area.y + (y_off + cy) as u16))
                {
                    cell.set_symbol("\u{2580}")
                        .set_fg(theme::rgb(top[0], top[1], top[2]))
                        .set_bg(theme::rgb(bottom[0], bottom[1], bottom[2]));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn solid(w: usize, h: usize, color: Rgb) -> Frame {
        let mut f = Frame::new(w, h);
        f.fill_rect(0, 0, w as i64, h as i64, color);
        f
    }

    #[test]
    fn downsample_averages_blocks() {
        let mut f = Frame::new(4, 2);
        f.fill_rect(0, 0, 2, 2, [200, 0, 0]);
        f.fill_rect(2, 0, 4, 2, [0, 100, 0]);
        let out = downsample(&f, 2, 1);
        assert_eq!(out, vec![[200, 0, 0], [0, 100, 0]]);
        let whole = downsample(&f, 1, 1);
        assert_eq!(whole, vec![[100, 50, 0]]);
    }

    #[test]
    fn downsample_handles_upscaling_and_empty() {
        let f = solid(2, 2, [9, 9, 9]);
        assert_eq!(downsample(&f, 4, 4).len(), 16);
        assert!(downsample(&Frame::new(0, 0), 3, 3).is_empty());
    }

    #[test]
    fn viewport_keeps_aspect_and_centers() {
        let frame = solid(160, 90, [255, 255, 255]);
        let area = Rect::new(0, 0, 80, 40);
        let mut buf = Buffer::empty(area);
        Viewport { frame: &frame }.render(area, &mut buf);
        let lit = |y: u16| {
            (0..80)
                .filter(|&x| buf[(x, y)].symbol() == "\u{2580}")
                .count()
        };
        assert_eq!(lit(0), 0, "16:9 in a 80x80px area leaves bars at the top");
        assert_eq!(lit(20), 80);
        assert_eq!(lit(39), 0);
    }

    #[test]
    fn zero_area_is_a_no_op() {
        let frame = solid(10, 10, [1, 2, 3]);
        Viewport { frame: &frame }.render(
            Rect::new(0, 0, 0, 0),
            &mut Buffer::empty(Rect::new(0, 0, 1, 1)),
        );
    }
}
