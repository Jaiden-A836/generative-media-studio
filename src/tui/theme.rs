//! Colors and text styles for the terminal UI: a near-monochrome palette
//! with a single accent.

use ratatui::style::{Color, Modifier, Style};

pub const ACCENT: Color = Color::Rgb(136, 192, 208);
pub const TEXT: Color = Color::Rgb(226, 230, 236);
pub const MUTED: Color = Color::Rgb(140, 148, 160);
pub const DIM: Color = Color::Rgb(84, 92, 104);
pub const OK: Color = Color::Rgb(163, 190, 140);
pub const WARN: Color = Color::Rgb(235, 203, 139);
pub const ERROR: Color = Color::Rgb(220, 120, 120);
pub const SELECTED_BG: Color = Color::Rgb(46, 52, 64);

pub fn text() -> Style {
    Style::new().fg(TEXT)
}

pub fn muted() -> Style {
    Style::new().fg(MUTED)
}

pub fn dim() -> Style {
    Style::new().fg(DIM)
}

pub fn accent() -> Style {
    Style::new().fg(ACCENT)
}

pub fn bold() -> Style {
    Style::new().fg(TEXT).add_modifier(Modifier::BOLD)
}

pub fn selected() -> Style {
    Style::new()
        .fg(TEXT)
        .bg(SELECTED_BG)
        .add_modifier(Modifier::BOLD)
}

pub fn border(focused: bool) -> Style {
    Style::new().fg(if focused { ACCENT } else { DIM })
}

/// Maps an RGB color to what the terminal can show: truecolor when
/// advertised, otherwise the nearest xterm-256 color.
pub fn rgb(r: u8, g: u8, b: u8) -> Color {
    if truecolor() {
        return Color::Rgb(r, g, b);
    }
    let level = |v: u8| ((u16::from(v) * 5 + 127) / 255) as u8;
    let (lr, lg, lb) = (level(r), level(g), level(b));
    if lr == lg && lg == lb {
        let grey = (u16::from(r) + u16::from(g) + u16::from(b)) / 3;
        if grey < 8 {
            return Color::Indexed(16);
        }
        if grey > 248 {
            return Color::Indexed(231);
        }
        return Color::Indexed(232 + ((grey - 8) * 24 / 240) as u8);
    }
    Color::Indexed(16 + 36 * lr + 6 * lg + lb)
}

fn truecolor() -> bool {
    use std::sync::OnceLock;
    static CELL: OnceLock<bool> = OnceLock::new();
    *CELL.get_or_init(|| {
        std::env::var("COLORTERM")
            .map(|v| matches!(v.as_str(), "truecolor" | "24bit"))
            .unwrap_or(false)
            || std::env::var("TERM_PROGRAM")
                .is_ok_and(|v| matches!(v.as_str(), "iTerm.app" | "WezTerm" | "ghostty" | "vscode"))
    })
}
