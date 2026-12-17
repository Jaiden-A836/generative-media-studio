//! End-to-end tests of the terminal UI against an off-screen backend.
//!
//! Playback is never started on tabs that carry sound, so nothing is played.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use super::{App, Tab};

fn out_dir(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("target/test-out/tui")
        .join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("test output directory");
    dir
}

fn key(code: KeyCode) -> KeyEvent {
    KeyEvent::new(code, KeyModifiers::NONE)
}

fn press(app: &mut App, c: char) {
    assert!(app.handle_key(key(KeyCode::Char(c))));
}

fn wait_idle(app: &mut App) {
    let deadline = Instant::now() + Duration::from_secs(120);
    while app.job.is_some() {
        assert!(Instant::now() < deadline, "job did not finish");
        std::thread::sleep(Duration::from_millis(10));
        app.tick();
    }
    app.tick();
}

fn screen(app: &App, width: u16, height: u16) -> (String, Terminal<TestBackend>) {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).expect("test terminal");
    terminal.draw(|f| app.draw(f)).expect("draw");
    let buffer = terminal.backend().buffer().clone();
    let text = (0..height)
        .map(|y| {
            (0..width)
                .map(|x| buffer[(x, y)].symbol().to_string())
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join("\n");
    (text, terminal)
}

fn fast_cinema(app: &mut App) {
    let form = &mut app.forms[Tab::Cinema.index()];
    form.set_choice("video_quality", "draft");
    form.set_text("seed", "11");
    form.set_number("beats", Some(6.0));
}

#[test]
fn first_screen_lists_tabs_and_settings() {
    let app = App::new(Tab::Studio, out_dir("first"));
    let (text, _) = screen(&app, 120, 36);
    for needle in [
        "STUDIO",
        "AUDIO",
        "CINEMA",
        "FORMAT",
        "GENRE",
        "FEELING",
        "Press g to generate",
    ] {
        assert!(text.contains(needle), "missing {needle}\n{text}");
    }
}

#[test]
fn keys_switch_tabs_and_open_help() {
    let mut app = App::new(Tab::Studio, out_dir("tabs"));
    press(&mut app, '2');
    assert_eq!(app.tab, Tab::Audio);
    assert!(app.handle_key(key(KeyCode::Tab)));
    assert_eq!(app.tab, Tab::Cinema);
    assert!(app.handle_key(key(KeyCode::BackTab)));
    assert_eq!(app.tab, Tab::Audio);
    press(&mut app, '?');
    let (text, _) = screen(&app, 100, 30);
    assert!(text.contains("KEYS"));
    press(&mut app, '?');
    assert!(!app.help);
    assert!(!app.handle_key(key(KeyCode::Char('q'))));
}

#[test]
fn q_quits_but_not_while_typing() {
    let mut app = App::new(Tab::Cinema, out_dir("quit"));
    app.forms[Tab::Cinema.index()].selected = 3;
    app.handle_key(key(KeyCode::Enter));
    assert!(
        app.handle_key(key(KeyCode::Char('q'))),
        "q is text while a field is being edited"
    );
    assert_eq!(app.form().text("seed"), "q");
    app.handle_key(key(KeyCode::Enter));
    assert!(!app.handle_key(key(KeyCode::Char('q'))));
}

#[test]
fn bad_seed_is_reported_without_starting_work() {
    let mut app = App::new(Tab::Cinema, out_dir("seed"));
    app.forms[Tab::Cinema.index()].set_text("seed", "abc");
    press(&mut app, 'g');
    assert!(app.job.is_none());
    assert!(
        app.status.text.contains("whole number"),
        "{}",
        app.status.text
    );
}

#[test]
fn picker_filters_and_applies_a_choice() {
    let mut app = App::new(Tab::Cinema, out_dir("picker"));
    app.handle_key(key(KeyCode::Enter));
    assert!(app.picker.is_some());
    for c in "episodic".chars() {
        app.handle_key(key(KeyCode::Char(c)));
    }
    let (text, _) = screen(&app, 110, 30);
    assert!(text.contains("filter: episodic"), "{text}");
    app.handle_key(key(KeyCode::Enter));
    assert!(app.picker.is_none());
    assert_eq!(app.form().choice("format"), "show");
}

#[test]
fn cinema_generates_shows_a_picture_and_steps_through_shots() {
    let mut app = App::new(Tab::Cinema, out_dir("cinema"));
    fast_cinema(&mut app);
    press(&mut app, 'g');
    assert!(app.job.is_some());
    let (busy, _) = screen(&app, 110, 32);
    assert!(busy.contains("Writing story"), "{busy}");
    wait_idle(&mut app);

    let scene = app.cinema.as_ref().expect("story");
    assert!(scene.frame().is_some());
    let shots = scene.timeline.shots.len();
    assert!(shots >= 4);
    let (text, terminal) = screen(&app, 120, 40);
    assert!(text.contains("SCENE") && text.contains("EP1 1/"), "{text}");
    let buffer = terminal.backend().buffer();
    let picture_cells = buffer
        .content()
        .iter()
        .filter(|c| c.symbol() == "\u{2580}")
        .count();
    assert!(picture_cells > 500, "picture drew {picture_cells} cells");

    press(&mut app, '.');
    app.tick();
    assert_eq!(app.current_shot(), Some(1));
    press(&mut app, ',');
    press(&mut app, ',');
    assert_eq!(app.current_shot(), Some(0));
    for _ in 0..shots + 3 {
        press(&mut app, '.');
    }
    assert_eq!(app.current_shot(), Some(shots - 1));
}

#[test]
fn silent_playback_advances_and_stops() {
    let mut app = App::new(Tab::Cinema, out_dir("play"));
    fast_cinema(&mut app);
    press(&mut app, 'g');
    wait_idle(&mut app);
    app.handle_key(key(KeyCode::Down));
    press(&mut app, ' ');
    assert!(app.transport.is_playing());
    assert!(!app.transport.has_sound());
    std::thread::sleep(Duration::from_millis(150));
    app.tick();
    assert!(app.transport.position > 0.05);
    press(&mut app, ' ');
    assert!(!app.transport.is_playing());
}

#[test]
fn cycling_a_fork_changes_the_story_and_keeps_the_seed() {
    let mut app = App::new(Tab::Cinema, out_dir("fork"));
    fast_cinema(&mut app);
    app.forms[Tab::Cinema.index()].set_number("beats", Some(12.0));
    press(&mut app, 'g');
    wait_idle(&mut app);
    let before: Vec<(String, usize)> = app
        .cinema
        .as_ref()
        .expect("story")
        .story()
        .episodes
        .iter()
        .flat_map(|e| {
            e.choices
                .iter()
                .map(|n| (n.node_id.clone(), n.chosen_index))
        })
        .collect();
    assert!(!before.is_empty(), "story has forks");
    press(&mut app, 'f');
    wait_idle(&mut app);
    let after: Vec<(String, usize)> = app
        .cinema
        .as_ref()
        .expect("story")
        .story()
        .episodes
        .iter()
        .flat_map(|e| {
            e.choices
                .iter()
                .map(|n| (n.node_id.clone(), n.chosen_index))
        })
        .collect();
    assert_eq!(app.form().text("seed"), "11");
    assert_ne!(before, after);
}

#[test]
fn audio_composes_and_draws_stems() {
    let mut app = App::new(Tab::Audio, out_dir("audio"));
    {
        let form = &mut app.forms[Tab::Audio.index()];
        form.set_choice("audio_quality", "arcade");
        form.set_number("duration", Some(6.0));
        form.set_text("seed", "5");
    }
    press(&mut app, 'g');
    wait_idle(&mut app);
    let out = app.audio.as_ref().expect("composition");
    assert!(out.master.peak() > 0.1 && out.master.peak() <= 1.0);
    let (text, _) = screen(&app, 120, 36);
    for needle in ["COMPOSITION", "MASTER", "ENERGY", "DRUMS", "tempo"] {
        assert!(text.contains(needle), "missing {needle}\n{text}");
    }

    press(&mut app, 'e');
    wait_idle(&mut app);
    assert!(app.status.text.starts_with("Wrote"), "{}", app.status.text);
    assert!(app.out_dir.join("vespera_audio_5.wav").exists());
}

#[test]
fn studio_builds_a_production_and_exports_it() {
    let mut app = App::new(Tab::Studio, out_dir("studio"));
    {
        let form = &mut app.forms[Tab::Studio.index()];
        form.set_choice("audio_quality", "arcade");
        form.set_choice("video_quality", "draft");
        form.set_text("seed", "3");
        form.set_number("beats", Some(6.0));
    }
    press(&mut app, 'g');
    wait_idle(&mut app);
    let scene = app.studio.as_ref().expect("production");
    assert!(scene.score.is_some() && scene.frame().is_some());
    let (text, _) = screen(&app, 130, 42);
    assert!(
        text.contains("PRODUCTION") && text.contains("scale"),
        "{text}"
    );

    press(&mut app, 'e');
    wait_idle(&mut app);
    assert!(app.status.text.starts_with("Wrote"), "{}", app.status.text);
    for file in [
        "vespera_studio_3.wav",
        "vespera_studio_3.md",
        "vespera_studio_3.vespera.json",
    ] {
        assert!(app.out_dir.join(file).exists(), "missing {file}");
    }
}

#[test]
fn randomize_runs_and_fills_a_seed() {
    let mut app = App::new(Tab::Audio, out_dir("random"));
    app.forms[Tab::Audio.index()].set_choice("audio_quality", "arcade");
    app.forms[Tab::Audio.index()].set_number("duration", Some(4.0));
    press(&mut app, 'r');
    assert!(app.job.is_some());
    wait_idle(&mut app);
    assert!(app.audio.is_some());
    assert!(app.form().text("seed").parse::<u64>().is_ok());
}

#[test]
fn every_screen_survives_tiny_terminals() {
    let mut app = App::new(Tab::Cinema, out_dir("tiny"));
    fast_cinema(&mut app);
    press(&mut app, 'g');
    wait_idle(&mut app);
    for tab in Tab::ALL {
        app.tab = tab;
        for (w, h) in [(1, 1), (10, 4), (40, 12), (80, 24), (200, 60)] {
            screen(&app, w, h);
        }
    }
}
