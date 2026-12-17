//! Type-to-filter list picker shown over the interface.

use ratatui::buffer::Buffer;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Clear, Paragraph, Widget};

use super::theme;

/// Result of a key press in the picker.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PickerEvent {
    None,
    Cancel,
    /// Index into the original item list.
    Chosen(usize),
}

/// A filterable list of names with optional one-line descriptions.
#[derive(Debug, Clone)]
pub struct Picker {
    title: String,
    items: Vec<String>,
    details: Vec<String>,
    filter: String,
    cursor: usize,
}

impl Picker {
    /// Creates a picker with `current` pre-selected.
    pub fn new(title: &str, items: &[String], details: Vec<String>, current: usize) -> Self {
        let mut picker = Self {
            title: title.to_string(),
            items: items.to_vec(),
            details,
            filter: String::new(),
            cursor: 0,
        };
        picker.cursor = picker
            .visible()
            .iter()
            .position(|&i| i == current)
            .unwrap_or(0);
        picker
    }

    /// Indices of the items matching the filter.
    fn visible(&self) -> Vec<usize> {
        let needle = self.filter.to_lowercase().replace(' ', "_");
        self.items
            .iter()
            .enumerate()
            .filter(|(i, name)| {
                needle.is_empty()
                    || name.to_lowercase().contains(&needle)
                    || self
                        .details
                        .get(*i)
                        .is_some_and(|d| d.to_lowercase().contains(&self.filter.to_lowercase()))
            })
            .map(|(i, _)| i)
            .collect()
    }

    pub fn handle_key(&mut self, key: KeyEvent) -> PickerEvent {
        let visible = self.visible();
        match key.code {
            KeyCode::Esc => PickerEvent::Cancel,
            KeyCode::Enter => visible
                .get(self.cursor)
                .map_or(PickerEvent::Cancel, |&i| PickerEvent::Chosen(i)),
            KeyCode::Up => {
                self.cursor = self.cursor.saturating_sub(1);
                PickerEvent::None
            }
            KeyCode::Down => {
                self.cursor = (self.cursor + 1).min(visible.len().saturating_sub(1));
                PickerEvent::None
            }
            KeyCode::PageUp => {
                self.cursor = self.cursor.saturating_sub(10);
                PickerEvent::None
            }
            KeyCode::PageDown => {
                self.cursor = (self.cursor + 10).min(visible.len().saturating_sub(1));
                PickerEvent::None
            }
            KeyCode::Backspace => {
                self.filter.pop();
                self.cursor = 0;
                PickerEvent::None
            }
            KeyCode::Char(c) if !key.modifiers.contains(KeyModifiers::CONTROL) => {
                self.filter.push(c);
                self.cursor = 0;
                PickerEvent::None
            }
            _ => PickerEvent::None,
        }
    }

    /// Draws the picker centered in `area`.
    pub fn render(&self, area: Rect, buf: &mut Buffer) {
        let width = (area.width * 7 / 10).clamp(40.min(area.width), area.width);
        let height = (area.height * 8 / 10).clamp(8.min(area.height), area.height);
        let popup = Rect::new(
            area.x + (area.width - width) / 2,
            area.y + (area.height - height) / 2,
            width,
            height,
        );
        Clear.render(popup, buf);
        let block = Block::default()
            .borders(Borders::ALL)
            .border_style(theme::border(true))
            .title(Span::styled(format!(" {} ", self.title), theme::bold()));
        let inner = block.inner(popup);
        block.render(popup, buf);

        let [filter_row, list_area, hint_row] = Layout::vertical([
            Constraint::Length(1),
            Constraint::Min(1),
            Constraint::Length(1),
        ])
        .areas(inner);

        let visible = self.visible();
        Paragraph::new(Line::from(vec![
            Span::styled(" filter: ", theme::muted()),
            Span::styled(format!("{}\u{2588}", self.filter), theme::text()),
            Span::styled(
                format!("   {}/{}", visible.len(), self.items.len()),
                theme::dim(),
            ),
        ]))
        .render(filter_row, buf);

        let rows = list_area.height as usize;
        let cursor = self.cursor.min(visible.len().saturating_sub(1));
        let start = cursor
            .saturating_sub(rows.saturating_sub(1) / 2)
            .min(visible.len().saturating_sub(rows));
        let name_width = visible
            .iter()
            .map(|&i| self.items[i].len())
            .max()
            .unwrap_or(0)
            .min(26);
        let lines: Vec<Line> = visible
            .iter()
            .enumerate()
            .skip(start)
            .take(rows)
            .map(|(pos, &i)| {
                let detail = self.details.get(i).map_or("", String::as_str);
                let style = if pos == cursor {
                    theme::selected()
                } else {
                    theme::text()
                };
                Line::from(vec![
                    Span::styled(format!(" {:<name_width$} ", self.items[i]), style),
                    Span::styled(
                        detail.to_string(),
                        if pos == cursor {
                            theme::selected()
                        } else {
                            theme::dim()
                        },
                    ),
                ])
                .style(if pos == cursor {
                    theme::selected()
                } else {
                    theme::text()
                })
            })
            .collect();
        Paragraph::new(lines).render(list_area, buf);
        Paragraph::new(Span::styled(
            " \u{2191}\u{2193} move   Enter choose   Esc cancel",
            theme::dim(),
        ))
        .render(hint_row, buf);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::NONE)
    }

    fn picker() -> Picker {
        let items: Vec<String> = ["heroic", "heartbreak", "haunted", "serenity"]
            .map(String::from)
            .to_vec();
        let details = ["bold", "sad", "ghosts", "calm"].map(String::from).to_vec();
        Picker::new("Feeling", &items, details, 2)
    }

    #[test]
    fn starts_on_the_current_item() {
        let mut p = picker();
        assert_eq!(p.handle_key(key(KeyCode::Enter)), PickerEvent::Chosen(2));
    }

    #[test]
    fn filtering_narrows_and_maps_back_to_original_indices() {
        let mut p = picker();
        for c in "ser".chars() {
            p.handle_key(key(KeyCode::Char(c)));
        }
        assert_eq!(p.handle_key(key(KeyCode::Enter)), PickerEvent::Chosen(3));
        let mut p = picker();
        for c in "ghost".chars() {
            p.handle_key(key(KeyCode::Char(c)));
        }
        assert_eq!(
            p.handle_key(key(KeyCode::Enter)),
            PickerEvent::Chosen(2),
            "descriptions match too"
        );
    }

    #[test]
    fn no_match_cancels_and_escape_cancels() {
        let mut p = picker();
        p.handle_key(key(KeyCode::Char('z')));
        assert_eq!(p.handle_key(key(KeyCode::Enter)), PickerEvent::Cancel);
        assert_eq!(picker().handle_key(key(KeyCode::Esc)), PickerEvent::Cancel);
    }

    #[test]
    fn renders_inside_small_areas() {
        let area = Rect::new(0, 0, 60, 20);
        let mut buf = Buffer::empty(area);
        picker().render(area, &mut buf);
        let text: String = (0..20)
            .flat_map(|y| (0..60).map(move |x| (x, y)))
            .map(|(x, y)| buf[(x, y)].symbol().to_string())
            .collect();
        assert!(text.contains("heroic"));
        let tiny = Rect::new(0, 0, 12, 5);
        picker().render(tiny, &mut Buffer::empty(tiny));
    }
}
