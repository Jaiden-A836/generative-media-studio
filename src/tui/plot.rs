//! Small terminal charts: peak envelopes for waveforms and bar curves for
//! tension, drawn with eighth-height block characters.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Style;
use ratatui::widgets::Widget;

use super::theme;
use crate::audio::Stereo;

const LEVELS: [&str; 9] = [
    " ", "\u{2581}", "\u{2582}", "\u{2583}", "\u{2584}", "\u{2585}", "\u{2586}", "\u{2587}",
    "\u{2588}",
];

/// Peak envelope of `audio` in `buckets` slices, scaled so the loudest is 1.
pub fn envelope(audio: &Stereo, buckets: usize) -> Vec<f32> {
    if audio.is_empty() || buckets == 0 {
        return Vec::new();
    }
    let len = audio.len();
    let mut env: Vec<f32> = (0..buckets)
        .map(|b| {
            let start = b * len / buckets;
            let end = ((b + 1) * len / buckets).clamp(start + 1, len);
            (start..end)
                .map(|i| audio.left[i].abs().max(audio.right[i].abs()))
                .fold(0.0_f32, f32::max)
        })
        .collect();
    let peak = env.iter().copied().fold(0.0_f32, f32::max);
    if peak > 1e-6 {
        for v in &mut env {
            *v /= peak;
        }
    }
    env
}

/// Resamples `values` to `width` entries, keeping peaks when shrinking.
pub fn resample(values: &[f32], width: usize) -> Vec<f32> {
    if values.is_empty() || width == 0 {
        return vec![0.0; width];
    }
    (0..width)
        .map(|x| {
            let start = x * values.len() / width;
            let end = ((x + 1) * values.len() / width).clamp(start + 1, values.len());
            values[start..end].iter().copied().fold(0.0_f32, f32::max)
        })
        .collect()
}

/// Vertical bars, one per column, with an optional playhead.
pub struct Bars<'a> {
    pub values: &'a [f32],
    pub style: Style,
    /// Playhead position in `[0, 1]`.
    pub playhead: Option<f64>,
}

impl Widget for Bars<'_> {
    fn render(self, area: Rect, buf: &mut Buffer) {
        if area.width == 0 || area.height == 0 {
            return;
        }
        let values = resample(self.values, area.width as usize);
        let rows = f32::from(area.height);
        let head = self
            .playhead
            .map(|p| ((p.clamp(0.0, 1.0) * f64::from(area.width)) as u16).min(area.width - 1));
        for (x, value) in values.iter().enumerate() {
            let eighths = (value.clamp(0.0, 1.0) * rows * 8.0).round() as u32;
            for row in 0..area.height {
                let from_bottom = u32::from(area.height - 1 - row);
                let filled = eighths.saturating_sub(from_bottom * 8).min(8) as usize;
                let at_head = head == Some(x as u16);
                let Some(cell) = buf.cell_mut((area.x + x as u16, area.y + row)) else {
                    continue;
                };
                if at_head {
                    cell.set_symbol(if filled == 0 {
                        "\u{2502}"
                    } else {
                        LEVELS[filled]
                    });
                    cell.set_style(Style::new().fg(theme::WARN));
                } else {
                    cell.set_symbol(LEVELS[filled]);
                    cell.set_style(self.style);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(len: usize, amp: f32) -> Stereo {
        Stereo {
            left: vec![amp; len],
            right: vec![0.0; len],
        }
    }

    #[test]
    fn envelope_is_normalized_and_sized() {
        let mut audio = tone(1000, 0.2);
        audio.left[900] = 0.8;
        let env = envelope(&audio, 10);
        assert_eq!(env.len(), 10);
        assert!((env[9] - 1.0).abs() < 1e-6);
        assert!((env[0] - 0.25).abs() < 1e-6);
        assert!(envelope(&Stereo::default(), 10).is_empty());
    }

    #[test]
    fn resample_keeps_peaks_and_pads() {
        assert_eq!(resample(&[0.0, 1.0, 0.0, 0.0], 2), vec![1.0, 0.0]);
        assert_eq!(resample(&[], 3), vec![0.0; 3]);
        assert_eq!(resample(&[0.5], 3).len(), 3);
    }

    #[test]
    fn bars_fill_from_the_bottom_and_mark_the_playhead() {
        let area = Rect::new(0, 0, 4, 2);
        let mut buf = Buffer::empty(area);
        Bars {
            values: &[1.0, 0.5, 0.0, 0.25],
            style: Style::new(),
            playhead: Some(0.0),
        }
        .render(area, &mut buf);
        assert_eq!(buf[(0, 0)].symbol(), "\u{2588}");
        assert_eq!(buf[(1, 1)].symbol(), "\u{2588}");
        assert_eq!(buf[(1, 0)].symbol(), " ");
        assert_eq!(buf[(3, 1)].symbol(), "\u{2584}");
        assert_eq!(buf[(2, 1)].symbol(), " ");
    }

    #[test]
    fn playhead_shows_on_empty_columns() {
        let area = Rect::new(0, 0, 4, 1);
        let mut buf = Buffer::empty(area);
        Bars {
            values: &[0.0; 4],
            style: Style::new(),
            playhead: Some(0.5),
        }
        .render(area, &mut buf);
        assert_eq!(buf[(2, 0)].symbol(), "\u{2502}");
    }
}
