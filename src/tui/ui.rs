//! Drawing: layout, panels and overlays.

use ratatui::Frame;
use ratatui::buffer::Buffer;
use ratatui::layout::{Alignment, Constraint, Layout, Rect};
use ratatui::style::Style;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Clear, Paragraph, Widget, Wrap};

use super::Tab;
use super::app::{App, AudioOut, Level, Scene, ScoreView};
use super::plot::{Bars, resample};
use super::theme;
use super::viewport::Viewport;

const SPINNER: [&str; 10] = [
    "\u{280B}", "\u{2819}", "\u{2839}", "\u{2838}", "\u{283C}", "\u{2834}", "\u{2826}", "\u{2827}",
    "\u{2807}", "\u{280F}",
];
const HINTS: &str =
    "g generate  r random  space play  e export  f fork  , . shot  tab switch  ? help  q quit";

pub fn draw(frame: &mut Frame, app: &App) {
    let area = frame.area();
    let buf = frame.buffer_mut();
    let [tabs, body, status, hints] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Min(4),
        Constraint::Length(1),
        Constraint::Length(1),
    ])
    .areas(area);

    draw_tabs(app, tabs, buf);
    let side = if area.width >= 100 { 42 } else { 34 };
    let [left, right] = Layout::horizontal([
        Constraint::Length(side.min(area.width / 2)),
        Constraint::Min(10),
    ])
    .areas(body);
    draw_settings(app, left, buf);
    match app.tab {
        Tab::Audio => draw_audio(app, right, buf),
        _ => draw_scene(app, right, buf),
    }
    draw_status(app, status, buf);
    Paragraph::new(Span::styled(HINTS, theme::dim())).render(hints, buf);

    if let Some((_, picker)) = &app.picker {
        picker.render(area, buf);
    }
    if app.help {
        draw_help(area, buf);
    }
}

fn draw_tabs(app: &App, area: Rect, buf: &mut Buffer) {
    let mut spans = vec![
        Span::styled(" GENERATIVE MEDIA STUDIO ", theme::bold()),
        Span::styled("\u{2502} ", theme::dim()),
    ];
    for tab in Tab::ALL {
        let label = format!(" {} {} ", tab.index() + 1, tab.title());
        spans.push(if tab == app.tab {
            Span::styled(label, Style::new().fg(theme::ACCENT).bg(theme::SELECTED_BG))
        } else {
            Span::styled(label, theme::muted())
        });
    }
    Paragraph::new(Line::from(spans)).render(area, buf);
}

fn panel(title: &str, focused: bool) -> Block<'static> {
    Block::default()
        .borders(Borders::ALL)
        .border_style(theme::border(focused))
        .title(Span::styled(format!(" {title} "), theme::bold()))
}

fn draw_settings(app: &App, area: Rect, buf: &mut Buffer) {
    let block = panel("SETTINGS", true);
    let inner = block.inner(area);
    block.render(area, buf);
    let form = app.form();
    let rows = form.height().min(inner.height);
    let [fields, info] =
        Layout::vertical([Constraint::Length(rows), Constraint::Min(0)]).areas(inner);
    form.render(fields, buf, true);

    let lines: Vec<Line> = match app.tab {
        Tab::Audio => app
            .audio
            .as_ref()
            .map(|a| &a.view.info)
            .into_iter()
            .flatten()
            .map(|l| Line::from(Span::styled(l.clone(), theme::muted())))
            .collect(),
        _ => app.scene().map(story_info).unwrap_or_default(),
    };
    if !lines.is_empty() && info.height > 2 {
        let gap = Rect::new(info.x, info.y + 1, info.width, info.height - 1);
        Paragraph::new(lines)
            .wrap(Wrap { trim: true })
            .render(gap, buf);
    }
}

fn story_info(scene: &Scene) -> Vec<Line<'static>> {
    let story = scene.story();
    let mut lines = vec![Line::from(Span::styled(
        story.series_title.to_uppercase(),
        theme::bold(),
    ))];
    for c in story.cast() {
        lines.push(Line::from(vec![
            Span::styled(format!("{:<9}", c.name), theme::text()),
            Span::styled(format!("{} / {}", c.archetype, c.faction), theme::dim()),
        ]));
    }
    if let Some(score) = &scene.score {
        lines.push(Line::default());
        lines.extend(
            score
                .info
                .iter()
                .map(|l| Line::from(Span::styled(l.clone(), theme::muted()))),
        );
    }
    lines
}

fn clock(seconds: f64) -> String {
    let total = seconds.max(0.0) as u64;
    format!("{:02}:{:02}", total / 60, total % 60)
}

fn transport_line(app: &App, width: u16) -> Line<'static> {
    let (icon, style) = if app.transport.is_playing() {
        ("\u{25B6}", theme::accent())
    } else {
        ("\u{25A0}", theme::dim())
    };
    let sound = if app.transport.has_sound() {
        "  sound on"
    } else {
        ""
    };
    let text = format!(
        " {icon} {} / {}{sound}",
        clock(app.transport.position),
        clock(app.total_duration())
    );
    let _ = width;
    Line::from(Span::styled(text, style))
}

fn placeholder(area: Rect, buf: &mut Buffer, text: &str) {
    if area.height == 0 {
        return;
    }
    let row = Rect::new(area.x, area.y + area.height / 2, area.width, 1);
    Paragraph::new(Span::styled(text.to_string(), theme::dim()))
        .alignment(Alignment::Center)
        .render(row, buf);
}

fn draw_scene(app: &App, area: Rect, buf: &mut Buffer) {
    let title = if app.tab == Tab::Studio {
        "PRODUCTION"
    } else {
        "SCENE"
    };
    let block = panel(title, false);
    let inner = block.inner(area);
    block.render(area, buf);
    let Some(scene) = app.scene() else {
        placeholder(inner, buf, "Press g to generate, or r for a random one");
        return;
    };

    let has_score = scene.score.is_some();
    let timeline_rows = 5 + u16::from(has_score);
    let [picture, caption, timeline] = Layout::vertical([
        Constraint::Min(4),
        Constraint::Length(3),
        Constraint::Length(timeline_rows.min(inner.height.saturating_sub(8))),
    ])
    .areas(inner);

    if let Some(frame) = scene.frame() {
        Viewport { frame }.render(picture, buf);
    }
    draw_caption(app, scene, caption, buf);
    draw_timeline(app, scene, timeline, buf);
}

fn draw_caption(app: &App, scene: &Scene, area: Rect, buf: &mut Buffer) {
    let Some(shot_index) = app.current_shot() else {
        return;
    };
    let at = scene.timeline.shots[shot_index];
    let story = scene.story();
    let episode = &story.episodes[at.episode];
    let beat = &episode.beats[at.beat];
    let speaker = episode
        .character(beat.speaker_id)
        .map_or("?", |c| c.name.as_str());
    let header = format!(
        "EP{} {}/{}  {}  {} / {}  {}",
        beat.episode,
        shot_index + 1,
        scene.timeline.shots.len(),
        beat.action_type.label(),
        beat.camera.shot_type.label(),
        beat.camera.camera_move.label(),
        beat.location
    );
    let mut lines = vec![Line::from(Span::styled(header, theme::muted()))];
    if let Some(node) = &beat.choice_node {
        lines.push(Line::from(vec![
            Span::styled("\u{25C6} fork ", theme::accent()),
            Span::styled(
                format!("{}: {}", node.node_id, node.chosen().label),
                theme::text(),
            ),
        ]));
    }
    lines.push(Line::from(vec![
        Span::styled(format!("{}: ", speaker.to_uppercase()), theme::bold()),
        Span::styled(beat.dialogue.clone(), theme::text()),
    ]));
    Paragraph::new(lines)
        .wrap(Wrap { trim: true })
        .render(area, buf);
}

fn draw_timeline(app: &App, scene: &Scene, area: Rect, buf: &mut Buffer) {
    if area.height < 3 || area.width < 8 {
        return;
    }
    let total = scene.timeline.total.max(1e-6);
    let head = app.transport.position / total;
    let width = area.width as usize;
    let story = scene.story();

    let tension: Vec<f32> = (0..width)
        .map(|x| {
            let t = (x as f64 + 0.5) / width as f64 * total;
            scene.timeline.locate(t).map_or(0.0, |(i, _)| {
                let s = scene.timeline.shots[i];
                story.episodes[s.episode].beats[s.beat].tension as f32
            })
        })
        .collect();

    let mut forks = vec![' '; width];
    for ep in &story.episodes {
        for node in &ep.choices {
            if let Some(shot) = scene
                .timeline
                .shots
                .iter()
                .find(|s| s.episode == ep.episode as usize - 1 && s.beat == node.beat_index)
            {
                let x = ((shot.start / total) * width as f64) as usize;
                forks[x.min(width - 1)] = '\u{25C6}';
            }
        }
    }

    let mut y = area.y;
    Paragraph::new(transport_line(app, area.width))
        .render(Rect::new(area.x, y, area.width, 1), buf);
    y += 1;
    Paragraph::new(Span::styled(
        forks.into_iter().collect::<String>(),
        theme::accent(),
    ))
    .render(Rect::new(area.x, y, area.width, 1), buf);
    y += 1;
    let curve_height = if scene.score.is_some() {
        area.height - 3
    } else {
        area.height - 2
    };
    Bars {
        values: &tension,
        style: theme::accent(),
        playhead: Some(head),
    }
    .render(Rect::new(area.x, y, area.width, curve_height), buf);
    y += curve_height;
    if let Some(score) = &scene.score {
        Bars {
            values: &score.master,
            style: theme::muted(),
            playhead: Some(head),
        }
        .render(Rect::new(area.x, y, area.width, 1), buf);
    }
}

fn draw_audio(app: &App, area: Rect, buf: &mut Buffer) {
    let block = panel("COMPOSITION", false);
    let inner = block.inner(area);
    block.render(area, buf);
    let Some(out) = &app.audio else {
        placeholder(inner, buf, "Press g to compose, or r for a random piece");
        return;
    };
    draw_stems(app, out, inner, buf);
}

fn draw_stems(app: &App, out: &AudioOut, area: Rect, buf: &mut Buffer) {
    let view: &ScoreView = &out.view;
    let total = out.rendered.duration_sec().max(1e-6);
    let head = app.transport.position / total;
    let label_width = 12u16;
    let width = area.width.saturating_sub(label_width + 1);
    if width < 8 || area.height < 6 {
        return;
    }
    let mut y = area.y;
    Paragraph::new(transport_line(app, area.width))
        .render(Rect::new(area.x, y, area.width, 1), buf);
    y += 2;

    let mut lane = |name: &str, env: &[f32], style: Style, rows: u16, y: &mut u16| {
        if *y + rows > area.y + area.height {
            return;
        }
        Paragraph::new(Span::styled(format!(" {name:<11}"), theme::muted()))
            .render(Rect::new(area.x, *y, label_width, 1), buf);
        Bars {
            values: env,
            style,
            playhead: Some(head),
        }
        .render(Rect::new(area.x + label_width + 1, *y, width, rows), buf);
        *y += rows;
    };
    for l in &view.lanes {
        lane(&l.name, &l.env, theme::accent(), 1, &mut y);
    }
    y += 1;
    lane("MASTER", &view.master, theme::text(), 2, &mut y);
    y += 1;
    lane("ENERGY", &view.energy, theme::muted(), 3, &mut y);

    if y < area.y + area.height {
        let total_bars: usize = view.sections.iter().map(|(_, n)| n).sum::<usize>().max(1);
        let mut text = String::new();
        for (label, bars) in &view.sections {
            let cells = (bars * width as usize / total_bars).max(1);
            let mut piece: String = label.chars().take(cells.saturating_sub(1)).collect();
            while piece.chars().count() < cells {
                piece.push(' ');
            }
            text.push_str(&piece);
        }
        let row = Rect::new(area.x + label_width + 1, y, width, 1);
        Paragraph::new(Span::styled(text, theme::dim())).render(row, buf);
        let _ = resample;
    }
}

fn draw_status(app: &App, area: Rect, buf: &mut Buffer) {
    let line = if let Some(job) = &app.job {
        let spinner = SPINNER[(job.elapsed() * 12.0) as usize % SPINNER.len()];
        let progress = job
            .progress
            .ratio()
            .map_or(String::new(), |r| format!(" {:>3.0}%", r * 100.0));
        Line::from(vec![
            Span::styled(format!(" {spinner} "), theme::accent()),
            Span::styled(
                format!("{}{progress}  {:.1}s", job.label, job.elapsed()),
                theme::text(),
            ),
        ])
    } else {
        let color = match app.status.level {
            Level::Info => theme::muted(),
            Level::Ok => Style::new().fg(theme::OK),
            Level::Warn => Style::new().fg(theme::WARN),
            Level::Error => Style::new().fg(theme::ERROR),
        };
        Line::from(Span::styled(format!(" {}", app.status.text), color))
    };
    Paragraph::new(line).render(area, buf);
}

fn draw_help(area: Rect, buf: &mut Buffer) {
    let rows = [
        ("\u{2191} \u{2193}", "choose a setting"),
        ("\u{2190} \u{2192}", "change it (shift: bigger steps)"),
        ("enter", "open the list picker, edit text, toggle"),
        ("g", "generate from the settings"),
        ("r", "randomize the settings and generate"),
        ("space", "play from the start / stop"),
        (", .", "previous / next shot"),
        ("f", "pick the next option at the nearest fork"),
        ("e", "export to the current folder"),
        ("tab, 1 2 3", "switch tabs"),
        ("q", "quit"),
    ];
    let width = 62.min(area.width);
    let height = (rows.len() as u16 + 4).min(area.height);
    let popup = Rect::new(
        area.x + (area.width - width) / 2,
        area.y + (area.height - height) / 2,
        width,
        height,
    );
    Clear.render(popup, buf);
    let block = panel("KEYS", true);
    let inner = block.inner(popup);
    block.render(popup, buf);
    let lines: Vec<Line> = rows
        .iter()
        .map(|(key, what)| {
            Line::from(vec![
                Span::styled(format!(" {key:<12}"), theme::accent()),
                Span::styled(*what, theme::text()),
            ])
        })
        .collect();
    Paragraph::new(lines).render(inner, buf);
}
