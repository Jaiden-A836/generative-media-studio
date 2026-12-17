//! Terminal workstation: one screen with Studio, Audio and Cinema tabs.
//!
//! Settings sit on the left; the result (picture, waveforms, tension curve)
//! on the right. Rendering runs on background threads so the interface stays
//! responsive.

mod app;
mod form;
mod jobs;
mod picker;
mod plot;
#[cfg(test)]
mod tests;
mod theme;
mod ui;
mod viewport;

use std::time::Duration;

use anyhow::{Context, Result};
use ratatui::DefaultTerminal;
use ratatui::crossterm::event::{self, Event, KeyEventKind};

pub use app::App;

use crate::cli::Tab as CliTab;

/// Tabs of the terminal UI.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Studio,
    Audio,
    Cinema,
}

impl Tab {
    pub const ALL: [Tab; 3] = [Tab::Studio, Tab::Audio, Tab::Cinema];

    pub fn index(self) -> usize {
        self as usize
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::Studio => "STUDIO",
            Self::Audio => "AUDIO",
            Self::Cinema => "CINEMA",
        }
    }

    /// Lower-case name used in exported file names.
    pub fn slug(self) -> &'static str {
        match self {
            Self::Studio => "studio",
            Self::Audio => "audio",
            Self::Cinema => "cinema",
        }
    }

    pub fn next(self) -> Self {
        Self::ALL[(self.index() + 1) % 3]
    }

    pub fn previous(self) -> Self {
        Self::ALL[(self.index() + 2) % 3]
    }
}

impl From<CliTab> for Tab {
    fn from(tab: CliTab) -> Self {
        match tab {
            CliTab::Studio => Self::Studio,
            CliTab::Audio => Self::Audio,
            CliTab::Cinema => Self::Cinema,
        }
    }
}

/// Opens the terminal UI on `tab` and runs until the user quits.
pub fn run(tab: Tab) -> Result<()> {
    let out_dir = std::env::current_dir().context("cannot read the current directory")?;
    let mut terminal = ratatui::try_init().context("cannot start the terminal UI")?;
    let result = event_loop(&mut terminal, App::new(tab, out_dir));
    ratatui::restore();
    result
}

fn event_loop(terminal: &mut DefaultTerminal, mut app: App) -> Result<()> {
    loop {
        app.tick();
        terminal.draw(|frame| ui::draw(frame, &app))?;
        if event::poll(app.poll_interval().max(Duration::from_millis(10)))?
            && let Event::Key(key) = event::read()?
            && key.kind == KeyEventKind::Press
            && !app.handle_key(key)
        {
            return Ok(());
        }
    }
}

impl App {
    /// Draws one frame; used by tests with an off-screen backend.
    pub fn draw(&self, frame: &mut ratatui::Frame) {
        ui::draw(frame, self);
    }
}
