//! A vertical list of labelled settings: choices, numbers, text and toggles.

use ratatui::buffer::Buffer;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::layout::Rect;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Paragraph, Widget};

use super::theme;

/// What kind of value a field holds.
#[derive(Debug, Clone, PartialEq)]
pub enum Kind {
    /// One of a list of names. `searchable` fields open a type-to-filter picker.
    Choice {
        options: Vec<String>,
        index: usize,
        searchable: bool,
    },
    /// A number; `None` means "auto" when `optional`.
    Number {
        value: Option<f64>,
        min: f64,
        max: f64,
        step: f64,
        optional: bool,
    },
    Text(String),
    Toggle(bool),
}

/// One row of a form.
#[derive(Debug, Clone, PartialEq)]
pub struct Field {
    pub id: &'static str,
    pub label: &'static str,
    pub kind: Kind,
}

impl Field {
    pub fn choice(
        id: &'static str,
        label: &'static str,
        options: Vec<String>,
        current: &str,
        searchable: bool,
    ) -> Self {
        let index = options.iter().position(|o| o == current).unwrap_or(0);
        Self {
            id,
            label,
            kind: Kind::Choice {
                options,
                index,
                searchable,
            },
        }
    }

    pub fn number(
        id: &'static str,
        label: &'static str,
        value: f64,
        min: f64,
        max: f64,
        step: f64,
    ) -> Self {
        Self {
            id,
            label,
            kind: Kind::Number {
                value: Some(value),
                min,
                max,
                step,
                optional: false,
            },
        }
    }

    pub fn auto_number(
        id: &'static str,
        label: &'static str,
        min: f64,
        max: f64,
        step: f64,
    ) -> Self {
        Self {
            id,
            label,
            kind: Kind::Number {
                value: None,
                min,
                max,
                step,
                optional: true,
            },
        }
    }

    pub fn text(id: &'static str, label: &'static str, value: &str) -> Self {
        Self {
            id,
            label,
            kind: Kind::Text(value.to_string()),
        }
    }

    pub fn toggle(id: &'static str, label: &'static str, value: bool) -> Self {
        Self {
            id,
            label,
            kind: Kind::Toggle(value),
        }
    }

    fn display(&self, editing: bool) -> String {
        match &self.kind {
            Kind::Choice { options, index, .. } => {
                format!(
                    "\u{2039} {} \u{203A}",
                    options.get(*index).map_or("-", String::as_str)
                )
            }
            Kind::Number { value, .. } => value.map_or_else(
                || "AUTO".to_string(),
                |v| {
                    if (v - v.round()).abs() < 1e-9 {
                        format!("{v:.0}")
                    } else {
                        format!("{v:.2}")
                    }
                },
            ),
            Kind::Text(text) => {
                if editing {
                    format!("{text}\u{2588}")
                } else if text.is_empty() {
                    "\u{2014}".to_string()
                } else {
                    text.clone()
                }
            }
            Kind::Toggle(on) => if *on { "[x]" } else { "[ ]" }.to_string(),
        }
    }
}

/// What a key press did to the form.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FormEvent {
    /// Nothing the caller needs to know.
    None,
    /// The value of the field at this index changed.
    Changed(usize),
    /// The user asked for the searchable picker on this field.
    OpenPicker(usize),
}

/// A list of fields with a cursor.
#[derive(Debug, Clone, Default)]
pub struct Form {
    pub fields: Vec<Field>,
    pub selected: usize,
    editing: bool,
}

impl Form {
    pub fn new(fields: Vec<Field>) -> Self {
        Self {
            fields,
            selected: 0,
            editing: false,
        }
    }

    /// True while a text field is capturing typed characters.
    pub fn is_editing(&self) -> bool {
        self.editing
    }

    fn find(&self, id: &str) -> Option<&Field> {
        self.fields.iter().find(|f| f.id == id)
    }

    fn find_mut(&mut self, id: &str) -> Option<&mut Field> {
        self.fields.iter_mut().find(|f| f.id == id)
    }

    /// Current option of a choice field.
    pub fn choice(&self, id: &str) -> &str {
        match self.find(id).map(|f| &f.kind) {
            Some(Kind::Choice { options, index, .. }) => {
                options.get(*index).map_or("", String::as_str)
            }
            _ => "",
        }
    }

    /// Current value of a number field.
    pub fn number(&self, id: &str) -> Option<f64> {
        match self.find(id).map(|f| &f.kind) {
            Some(Kind::Number { value, .. }) => *value,
            _ => None,
        }
    }

    /// Current text.
    pub fn text(&self, id: &str) -> &str {
        match self.find(id).map(|f| &f.kind) {
            Some(Kind::Text(t)) => t,
            _ => "",
        }
    }

    /// Current toggle state.
    pub fn toggle(&self, id: &str) -> bool {
        matches!(self.find(id).map(|f| &f.kind), Some(Kind::Toggle(true)))
    }

    /// Selects an option by name; returns false if it is not in the list.
    pub fn set_choice(&mut self, id: &str, name: &str) -> bool {
        if let Some(Field {
            kind: Kind::Choice { options, index, .. },
            ..
        }) = self.find_mut(id)
            && let Some(pos) = options.iter().position(|o| o == name)
        {
            *index = pos;
            return true;
        }
        false
    }

    /// Selects an option by position.
    pub fn set_choice_index(&mut self, field: usize, position: usize) {
        if let Some(Field {
            kind: Kind::Choice { options, index, .. },
            ..
        }) = self.fields.get_mut(field)
            && position < options.len()
        {
            *index = position;
        }
    }

    pub fn set_text(&mut self, id: &str, value: &str) {
        if let Some(Field {
            kind: Kind::Text(t),
            ..
        }) = self.find_mut(id)
        {
            *t = value.to_string();
        }
    }

    pub fn set_number(&mut self, id: &str, value: Option<f64>) {
        if let Some(Field {
            kind: Kind::Number {
                value: v, min, max, ..
            },
            ..
        }) = self.find_mut(id)
        {
            *v = value.map(|x| x.clamp(*min, *max));
        }
    }

    pub fn set_toggle(&mut self, id: &str, value: bool) {
        if let Some(Field {
            kind: Kind::Toggle(t),
            ..
        }) = self.find_mut(id)
        {
            *t = value;
        }
    }

    /// Options and current position of the choice field at `index`.
    pub fn picker_data(&self, index: usize) -> Option<(&str, &[String], usize)> {
        match self.fields.get(index) {
            Some(Field {
                label,
                kind: Kind::Choice { options, index, .. },
                ..
            }) => Some((label, options, *index)),
            _ => None,
        }
    }

    fn step_choice(&mut self, delta: i32) -> FormEvent {
        let field = self.selected;
        if let Some(Field {
            kind: Kind::Choice { options, index, .. },
            ..
        }) = self.fields.get_mut(field)
            && !options.is_empty()
        {
            let len = options.len() as i32;
            *index = (*index as i32 + delta).rem_euclid(len) as usize;
            return FormEvent::Changed(field);
        }
        FormEvent::None
    }

    fn step_number(&mut self, direction: i32, coarse: bool) -> FormEvent {
        let field = self.selected;
        if let Some(Field {
            kind:
                Kind::Number {
                    value,
                    min,
                    max,
                    step,
                    optional,
                },
            ..
        }) = self.fields.get_mut(field)
        {
            let amount = *step * if coarse { 10.0 } else { 1.0 } * f64::from(direction);
            *value = match *value {
                None if direction > 0 => Some(*min),
                None => None,
                Some(v) => {
                    let next = v + amount;
                    if next < *min && *optional {
                        None
                    } else {
                        Some(next.clamp(*min, *max))
                    }
                }
            };
            return FormEvent::Changed(field);
        }
        FormEvent::None
    }

    /// Handles a key. Returns what changed.
    pub fn handle_key(&mut self, key: KeyEvent) -> FormEvent {
        let count = self.fields.len();
        if count == 0 {
            return FormEvent::None;
        }
        if self.editing {
            let field = self.selected;
            if let Some(Field {
                kind: Kind::Text(text),
                ..
            }) = self.fields.get_mut(field)
            {
                match key.code {
                    KeyCode::Enter | KeyCode::Esc => self.editing = false,
                    KeyCode::Backspace => {
                        text.pop();
                    }
                    KeyCode::Char(c) if !key.modifiers.contains(KeyModifiers::CONTROL) => {
                        text.push(c)
                    }
                    _ => {}
                }
                return FormEvent::Changed(field);
            }
            self.editing = false;
            return FormEvent::None;
        }
        let coarse = key.modifiers.contains(KeyModifiers::SHIFT);
        match key.code {
            KeyCode::Up | KeyCode::Char('k') => {
                self.selected = (self.selected + count - 1) % count;
                FormEvent::None
            }
            KeyCode::Down | KeyCode::Char('j') => {
                self.selected = (self.selected + 1) % count;
                FormEvent::None
            }
            KeyCode::Left | KeyCode::Char('h') => self.adjust(-1, coarse),
            KeyCode::Right | KeyCode::Char('l') => self.adjust(1, coarse),
            KeyCode::Enter => {
                let field = self.selected;
                match &mut self.fields[field].kind {
                    Kind::Choice {
                        searchable: true, ..
                    } => FormEvent::OpenPicker(field),
                    Kind::Choice { .. } => self.step_choice(1),
                    Kind::Text(_) => {
                        self.editing = true;
                        FormEvent::None
                    }
                    Kind::Toggle(on) => {
                        *on = !*on;
                        FormEvent::Changed(field)
                    }
                    Kind::Number { .. } => self.step_number(1, false),
                }
            }
            KeyCode::Char(' ') => {
                let field = self.selected;
                if let Kind::Toggle(on) = &mut self.fields[field].kind {
                    *on = !*on;
                    return FormEvent::Changed(field);
                }
                FormEvent::None
            }
            _ => FormEvent::None,
        }
    }

    fn adjust(&mut self, direction: i32, coarse: bool) -> FormEvent {
        let field = self.selected;
        match &mut self.fields[field].kind {
            Kind::Choice { .. } => self.step_choice(direction),
            Kind::Number { .. } => self.step_number(direction, coarse),
            Kind::Toggle(on) => {
                *on = direction > 0;
                FormEvent::Changed(field)
            }
            Kind::Text(_) => FormEvent::None,
        }
    }

    /// Height needed to draw every row.
    pub fn height(&self) -> u16 {
        self.fields.len() as u16
    }

    /// Draws the rows into `area`.
    pub fn render(&self, area: Rect, buf: &mut Buffer, focused: bool) {
        let label_width = self.fields.iter().map(|f| f.label.len()).max().unwrap_or(0) as u16 + 2;
        let lines: Vec<Line> = self
            .fields
            .iter()
            .enumerate()
            .map(|(i, field)| {
                let is_selected = focused && i == self.selected;
                let value = field.display(is_selected && self.editing);
                let marker = if is_selected { "\u{25B8} " } else { "  " };
                let label = format!("{:<width$}", field.label, width = label_width as usize);
                let row_style = if is_selected {
                    theme::selected()
                } else {
                    theme::text()
                };
                let label_style = if is_selected {
                    theme::selected()
                } else {
                    theme::muted()
                };
                Line::from(vec![
                    Span::styled(
                        marker,
                        if is_selected {
                            theme::accent()
                        } else {
                            theme::dim()
                        },
                    ),
                    Span::styled(label, label_style),
                    Span::styled(value, row_style),
                ])
                .style(if is_selected {
                    theme::selected()
                } else {
                    theme::text()
                })
            })
            .collect();
        Paragraph::new(lines).render(area, buf);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::NONE)
    }

    fn form() -> Form {
        Form::new(vec![
            Field::choice(
                "mode",
                "MODE",
                vec!["a".into(), "b".into(), "c".into()],
                "a",
                false,
            ),
            Field::number("beats", "BEATS", 10.0, 4.0, 26.0, 1.0),
            Field::auto_number("bpm", "BPM", 40.0, 200.0, 1.0),
            Field::text("seed", "SEED", ""),
            Field::toggle("hud", "HUD", true),
            Field::choice("big", "BIG", vec!["x".into(), "y".into()], "x", true),
        ])
    }

    #[test]
    fn choices_wrap_in_both_directions() {
        let mut f = form();
        f.handle_key(key(KeyCode::Left));
        assert_eq!(f.choice("mode"), "c");
        f.handle_key(key(KeyCode::Right));
        assert_eq!(f.choice("mode"), "a");
    }

    #[test]
    fn numbers_clamp_and_auto_toggles_off() {
        let mut f = form();
        f.handle_key(key(KeyCode::Down));
        for _ in 0..40 {
            f.handle_key(key(KeyCode::Right));
        }
        assert_eq!(f.number("beats"), Some(26.0));
        f.handle_key(KeyEvent::new(KeyCode::Left, KeyModifiers::SHIFT));
        assert_eq!(f.number("beats"), Some(16.0));

        f.handle_key(key(KeyCode::Down));
        assert_eq!(f.number("bpm"), None);
        f.handle_key(key(KeyCode::Right));
        assert_eq!(f.number("bpm"), Some(40.0));
        f.handle_key(key(KeyCode::Left));
        assert_eq!(f.number("bpm"), None);
    }

    #[test]
    fn text_fields_capture_typing_until_enter() {
        let mut f = form();
        f.selected = 3;
        f.handle_key(key(KeyCode::Enter));
        assert!(f.is_editing());
        for c in "42q".chars() {
            f.handle_key(key(KeyCode::Char(c)));
        }
        f.handle_key(key(KeyCode::Backspace));
        f.handle_key(key(KeyCode::Enter));
        assert!(!f.is_editing());
        assert_eq!(f.text("seed"), "42");
    }

    #[test]
    fn toggles_and_pickers() {
        let mut f = form();
        f.selected = 4;
        f.handle_key(key(KeyCode::Char(' ')));
        assert!(!f.toggle("hud"));
        f.selected = 5;
        assert_eq!(f.handle_key(key(KeyCode::Enter)), FormEvent::OpenPicker(5));
        f.set_choice_index(5, 1);
        assert_eq!(f.choice("big"), "y");
        assert!(!f.set_choice("big", "nope"));
    }

    #[test]
    fn renders_labels_and_values() {
        let f = form();
        let area = Rect::new(0, 0, 40, 6);
        let mut buf = Buffer::empty(area);
        f.render(area, &mut buf, true);
        let text: String = (0..6)
            .map(|y| {
                (0..40)
                    .map(|x| buf[(x, y)].symbol().to_string())
                    .collect::<String>()
            })
            .collect::<Vec<_>>()
            .join("\n");
        assert!(text.contains("MODE"));
        assert!(text.contains("\u{2039} a \u{203A}"));
        assert!(text.contains("AUTO"));
        assert!(text.contains("[x]"));
    }
}
