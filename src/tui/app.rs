//! Application state, input handling and background jobs.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use clap::ValueEnum;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use super::Tab;
use super::form::{Field, Form, FormEvent, Kind};
use super::jobs::Job;
use super::picker::{Picker, PickerEvent};
use super::plot::envelope;
use crate::audio::Stereo;
use crate::audio::export::export_audio;
use crate::audio::mastering::mix_stems;
use crate::audio::parse_instruments;
use crate::audio::playback::Player;
use crate::audio::render::{ComposeParams, Rendered, render_composition};
use crate::cinema::export::{self, ExportOptions, Format};
use crate::cinema::narrative::BranchPolicy;
use crate::cinema::raster::Frame;
use crate::cinema::render::render_frame;
use crate::cinema::story::{Story, StoryEngine, StoryParams};
use crate::registry::cinema::RenderQuality;
use crate::registry::{audio, cinema};
use crate::rng::{Rand, fresh_seed};
use crate::studio::{Outputs, Production, ProductionParams, compose_production};

/// Width of the preview render; the terminal scales it down.
const PREVIEW_WIDTH: usize = 256;
const PREVIEW_HEIGHT: usize = 144;
const PREVIEW_FPS: f64 = 12.0;

/// How a status message is shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    Info,
    Ok,
    Warn,
    Error,
}

/// One-line message at the bottom of the screen.
#[derive(Debug, Clone)]
pub struct Status {
    pub text: String,
    pub level: Level,
}

/// A named peak envelope.
pub struct Lane {
    pub name: String,
    pub env: Vec<f32>,
}

/// What the score looks like, ready to draw.
pub struct ScoreView {
    pub lanes: Vec<Lane>,
    pub master: Vec<f32>,
    /// Energy of each bar, `0..1`.
    pub energy: Vec<f32>,
    /// Consecutive sections and their bar counts.
    pub sections: Vec<(&'static str, usize)>,
    pub info: Vec<String>,
}

impl ScoreView {
    fn build(score: &Rendered, master: &Stereo) -> Self {
        let lanes = score
            .stems
            .iter()
            .filter(|(_, stem)| stem.peak() > 0.001)
            .map(|(instrument, stem)| Lane {
                name: instrument.name().to_uppercase(),
                env: envelope(stem, 480),
            })
            .collect();
        let top = score
            .arrangement
            .iter()
            .map(|b| b.energy)
            .fold(0.0_f64, f64::max)
            .max(1e-9);
        let energy = score
            .arrangement
            .iter()
            .map(|b| (b.energy / top) as f32)
            .collect();
        let mut sections: Vec<(&'static str, usize)> = Vec::new();
        for bar in &score.arrangement {
            let label = bar.section.label();
            match sections.last_mut() {
                Some((last, count)) if *last == label => *count += 1,
                _ => sections.push((label, 1)),
            }
        }
        let info = vec![
            format!("scale   {}", score.scale_name),
            format!("groove  {}", score.groove_name),
            format!("tempo   {:.0} BPM", score.bpm),
            format!("sound   {} / {} Hz", score.quality, score.sample_rate),
            format!("arc     {}", score.arc_summary()),
            format!("length  {:.1} s", score.duration_sec()),
        ];
        Self {
            lanes,
            master: envelope(master, 480),
            energy,
            sections,
            info,
        }
    }
}

/// One shot's place in the running order.
#[derive(Debug, Clone, Copy)]
pub struct ShotRef {
    pub episode: usize,
    pub beat: usize,
    pub start: f64,
    pub duration: f64,
}

/// All shots of a story in time order.
pub struct Timeline {
    pub shots: Vec<ShotRef>,
    pub total: f64,
}

impl Timeline {
    fn new(story: &Story) -> Self {
        let mut shots = Vec::new();
        let mut start = 0.0;
        for (episode, ep) in story.episodes.iter().enumerate() {
            for (beat, b) in ep.beats.iter().enumerate() {
                shots.push(ShotRef {
                    episode,
                    beat,
                    start,
                    duration: b.duration_sec,
                });
                start += b.duration_sec;
            }
        }
        Self {
            shots,
            total: start,
        }
    }

    /// Shot index and progress through it at time `t`.
    pub fn locate(&self, t: f64) -> Option<(usize, f64)> {
        let last = self.shots.len().checked_sub(1)?;
        let index = self
            .shots
            .iter()
            .rposition(|s| s.start <= t)
            .unwrap_or(0)
            .min(last);
        let shot = self.shots[index];
        Some((
            index,
            ((t - shot.start) / shot.duration.max(1e-6)).clamp(0.0, 1.0),
        ))
    }
}

/// Where a story came from.
pub enum Source {
    Studio(Arc<Production>),
    Cinema(Arc<Story>),
}

/// A generated story, with its score in the studio tab.
pub struct Scene {
    pub source: Source,
    pub timeline: Timeline,
    pub score: Option<ScoreView>,
    preview: Option<((usize, u64), Frame)>,
}

impl Scene {
    pub fn story(&self) -> &Story {
        match &self.source {
            Source::Studio(p) => &p.story,
            Source::Cinema(s) => s,
        }
    }

    pub fn frame(&self) -> Option<&Frame> {
        self.preview.as_ref().map(|(_, f)| f)
    }
}

/// A standalone composition.
pub struct AudioOut {
    pub rendered: Rendered,
    pub master: Stereo,
    pub view: ScoreView,
}

pub enum Done {
    Studio(Box<Production>),
    Audio(Box<AudioOut>),
    Cinema(Box<Story>),
    Exported {
        files: Vec<PathBuf>,
        notes: Vec<String>,
    },
}

/// Playback clock; owns the system player when audio is playing.
#[derive(Default)]
pub struct Transport {
    pub position: f64,
    started: Option<(Instant, f64)>,
    player: Option<Player>,
}

impl Transport {
    pub fn is_playing(&self) -> bool {
        self.started.is_some()
    }

    pub fn has_sound(&self) -> bool {
        self.player.is_some()
    }

    fn stop(&mut self) {
        self.started = None;
        self.player = None;
    }
}

pub struct App {
    pub tab: Tab,
    pub forms: [Form; 3],
    pub studio: Option<Scene>,
    pub cinema: Option<Scene>,
    pub audio: Option<AudioOut>,
    pub transport: Transport,
    pub status: Status,
    pub help: bool,
    pub picker: Option<(usize, Picker)>,
    pub job: Option<Job<Done>>,
    pub out_dir: PathBuf,
    overrides: [HashMap<String, usize>; 3],
}

fn names<'a>(keys: impl Iterator<Item = &'a String>) -> Vec<String> {
    keys.cloned().collect()
}

fn with_auto(mut options: Vec<String>) -> Vec<String> {
    options.insert(0, "auto".into());
    options
}

fn policies() -> Vec<String> {
    BranchPolicy::value_variants()
        .iter()
        .filter_map(|p| p.to_possible_value().map(|v| v.get_name().to_string()))
        .collect()
}

fn story_fields() -> Vec<Field> {
    let c = cinema();
    vec![
        Field::choice(
            "format",
            "FORMAT",
            names(c.formats.keys()),
            "cutscene",
            true,
        ),
        Field::choice(
            "genre",
            "GENRE",
            names(c.genres.keys()),
            "sci_fi_noir",
            true,
        ),
        Field::choice("tone", "TONE", names(c.tones.keys()), "paranoid", true),
        Field::text("seed", "SEED", ""),
        Field::auto_number("beats", "SHOTS", 4.0, 60.0, 1.0),
        Field::auto_number("episodes", "EPISODES", 1.0, 12.0, 1.0),
        Field::choice("policy", "FORKS", policies(), "balanced", false),
    ]
}

fn studio_form() -> Form {
    let a = audio();
    let c = cinema();
    let mut fields = story_fields();
    fields.extend([
        Field::choice(
            "feeling",
            "FEELING",
            with_auto(names(a.feelings.keys())),
            "auto",
            true,
        ),
        Field::choice(
            "theme",
            "THEME",
            with_auto(names(a.themes.keys())),
            "auto",
            true,
        ),
        Field::choice(
            "region",
            "REGION",
            with_auto(names(a.regions.keys())),
            "auto",
            true,
        ),
        Field::choice(
            "audio_quality",
            "SOUND",
            names(a.qualities.keys()),
            "studio",
            false,
        ),
        Field::choice(
            "video_quality",
            "PICTURE",
            names(c.qualities.keys()),
            "standard",
            false,
        ),
        Field::toggle("hud", "HUD", true),
    ]);
    Form::new(fields)
}

fn cinema_form() -> Form {
    let c = cinema();
    let mut fields = story_fields();
    fields.extend([
        Field::choice(
            "video_quality",
            "PICTURE",
            names(c.qualities.keys()),
            "standard",
            false,
        ),
        Field::toggle("hud", "HUD", true),
    ]);
    Form::new(fields)
}

fn audio_form() -> Form {
    let a = audio();
    Form::new(vec![
        Field::choice(
            "feeling",
            "FEELING",
            names(a.feelings.keys()),
            "heroic",
            true,
        ),
        Field::choice("theme", "THEME", names(a.themes.keys()), "cinematic", true),
        Field::choice("region", "REGION", names(a.regions.keys()), "global", true),
        Field::text("seed", "SEED", ""),
        Field::number("duration", "SECONDS", 24.0, 2.0, 300.0, 2.0),
        Field::auto_number("bpm", "BPM", 40.0, 240.0, 2.0),
        Field::text("instruments", "PARTS", ""),
        Field::choice(
            "audio_quality",
            "SOUND",
            names(a.qualities.keys()),
            "ultra",
            false,
        ),
        Field::number("volume", "VOLUME", 1.0, 0.0, 2.0, 0.05),
    ])
}

/// Description shown next to an option in a picker.
fn describe(field: &str, name: &str) -> String {
    match field {
        "feeling" => audio().feelings.get(name).map(|v| v.description.clone()),
        "theme" => audio().themes.get(name).map(|v| v.description.clone()),
        "region" => audio().regions.get(name).map(|v| v.description.clone()),
        "format" => cinema().formats.get(name).map(|v| v.description.clone()),
        "genre" => cinema().genres.get(name).map(|v| v.description.clone()),
        _ => None,
    }
    .unwrap_or_default()
}

fn status(level: Level, text: impl Into<String>) -> Status {
    Status {
        level,
        text: text.into(),
    }
}

fn optional_choice(form: &Form, id: &str) -> Option<String> {
    let value = form.choice(id);
    (value != "auto" && !value.is_empty()).then(|| value.to_string())
}

impl App {
    pub fn new(tab: Tab, out_dir: PathBuf) -> Self {
        Self {
            tab,
            forms: [studio_form(), audio_form(), cinema_form()],
            studio: None,
            cinema: None,
            audio: None,
            transport: Transport::default(),
            status: status(
                Level::Info,
                "Press g to generate, r to randomize, ? for help",
            ),
            help: false,
            picker: None,
            job: None,
            out_dir,
            overrides: Default::default(),
        }
    }

    pub fn form(&self) -> &Form {
        &self.forms[self.tab.index()]
    }

    /// The story scene of the current tab, if it has one.
    pub fn scene(&self) -> Option<&Scene> {
        match self.tab {
            Tab::Studio => self.studio.as_ref(),
            Tab::Cinema => self.cinema.as_ref(),
            Tab::Audio => None,
        }
    }

    fn scene_mut(&mut self) -> Option<&mut Scene> {
        match self.tab {
            Tab::Studio => self.studio.as_mut(),
            Tab::Cinema => self.cinema.as_mut(),
            Tab::Audio => None,
        }
    }

    /// Length of whatever the current tab can play.
    pub fn total_duration(&self) -> f64 {
        match self.tab {
            Tab::Audio => self
                .audio
                .as_ref()
                .map_or(0.0, |a| a.rendered.duration_sec()),
            _ => self.scene().map_or(0.0, |s| s.timeline.total),
        }
    }

    /// Index of the shot under the playhead.
    pub fn current_shot(&self) -> Option<usize> {
        self.scene()?
            .timeline
            .locate(self.transport.position)
            .map(|(i, _)| i)
    }

    pub fn poll_interval(&self) -> Duration {
        if self.transport.is_playing() || self.job.is_some() {
            Duration::from_millis(40)
        } else {
            Duration::from_millis(250)
        }
    }

    fn set_status(&mut self, level: Level, text: impl Into<String>) {
        self.status = status(level, text);
    }

    // ---- input ---------------------------------------------------------

    /// Handles a key press. Returns false when the app should exit.
    pub fn handle_key(&mut self, key: KeyEvent) -> bool {
        if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c') {
            return false;
        }
        if let Some((field, picker)) = &mut self.picker {
            let field = *field;
            match picker.handle_key(key) {
                PickerEvent::None => {}
                PickerEvent::Cancel => self.picker = None,
                PickerEvent::Chosen(index) => {
                    let tab = self.tab.index();
                    self.forms[tab].set_choice_index(field, index);
                    self.picker = None;
                }
            }
            return true;
        }
        if self.help {
            if matches!(key.code, KeyCode::Esc | KeyCode::Char('?' | 'q')) {
                self.help = false;
            }
            return true;
        }
        if self.forms[self.tab.index()].is_editing() {
            self.route_to_form(key);
            return true;
        }
        match key.code {
            KeyCode::Char('q') => return false,
            KeyCode::Char('?') => self.help = true,
            KeyCode::Tab => self.switch(self.tab.next()),
            KeyCode::BackTab => self.switch(self.tab.previous()),
            KeyCode::Char('1') => self.switch(Tab::Studio),
            KeyCode::Char('2') => self.switch(Tab::Audio),
            KeyCode::Char('3') => self.switch(Tab::Cinema),
            KeyCode::Char('g') => self.generate(true),
            KeyCode::Char('r') => self.randomize(),
            KeyCode::Char(' ')
                if !matches!(
                    self.form().fields[self.form().selected].kind,
                    Kind::Toggle(_)
                ) =>
            {
                self.toggle_play();
            }
            KeyCode::Char('e') => self.export(),
            KeyCode::Char(',') | KeyCode::Char('<') => self.step_shot(-1),
            KeyCode::Char('.') | KeyCode::Char('>') => self.step_shot(1),
            KeyCode::Char('f') => self.cycle_fork(),
            _ => self.route_to_form(key),
        }
        true
    }

    fn route_to_form(&mut self, key: KeyEvent) {
        let tab = self.tab.index();
        match self.forms[tab].handle_key(key) {
            FormEvent::OpenPicker(field) => {
                if let Some((label, options, current)) = self.forms[tab].picker_data(field) {
                    let id = self.forms[tab].fields[field].id;
                    let details = options.iter().map(|o| describe(id, o)).collect();
                    let picker = Picker::new(label, options, details, current);
                    self.picker = Some((field, picker));
                }
            }
            FormEvent::Changed(_) | FormEvent::None => {}
        }
    }

    fn switch(&mut self, tab: Tab) {
        if tab != self.tab {
            self.transport.stop();
            self.transport.position = 0.0;
            self.tab = tab;
        }
    }

    fn randomize(&mut self) {
        let mut rng = Rand::new(fresh_seed());
        let form = &mut self.forms[self.tab.index()];
        for field in &mut form.fields {
            if matches!(field.id, "policy" | "audio_quality" | "video_quality") {
                continue;
            }
            if let Kind::Choice { options, index, .. } = &mut field.kind
                && !options.is_empty()
            {
                *index = rng.below(options.len());
            }
        }
        form.set_text("seed", "");
        self.generate(true);
    }

    // ---- transport -----------------------------------------------------

    fn toggle_play(&mut self) {
        if self.transport.is_playing() {
            self.transport.stop();
            self.set_status(Level::Info, "Stopped");
            return;
        }
        let total = self.total_duration();
        if total <= 0.0 {
            self.set_status(Level::Warn, "Nothing to play yet: press g to generate");
            return;
        }
        let started = match self.tab {
            Tab::Audio => self
                .audio
                .as_ref()
                .map(|a| Player::start(&a.master, a.rendered.sample_rate, a.rendered.sampwidth)),
            Tab::Studio => match &self.studio {
                Some(Scene {
                    source: Source::Studio(p),
                    ..
                }) => Some(Player::start(
                    &p.master,
                    p.score.sample_rate,
                    p.score.sampwidth,
                )),
                _ => None,
            },
            Tab::Cinema => None,
        };
        match started {
            Some(Ok(player)) => self.transport.player = Some(player),
            Some(Err(err)) if self.tab == Tab::Audio => {
                self.set_status(Level::Error, format!("Cannot play: {err}"));
                return;
            }
            Some(Err(err)) => self.set_status(
                Level::Warn,
                format!("No sound ({err}); playing picture only"),
            ),
            None => {}
        }
        self.transport.position = 0.0;
        self.transport.started = Some((Instant::now(), 0.0));
    }

    fn step_shot(&mut self, direction: isize) {
        let Some(scene) = self.scene() else { return };
        let count = scene.timeline.shots.len();
        let Some(current) = self.current_shot() else {
            return;
        };
        let target = current
            .saturating_add_signed(direction)
            .min(count.saturating_sub(1));
        let start = scene.timeline.shots[target].start;
        self.transport.stop();
        self.transport.position = start;
    }

    // ---- generation ----------------------------------------------------

    fn parse_seed(&mut self) -> Result<u64, String> {
        let tab = self.tab.index();
        let text = self.forms[tab].text("seed").trim().to_string();
        let seed = if text.is_empty() {
            fresh_seed()
        } else {
            text.parse()
                .map_err(|_| format!("seed must be a whole number, got '{text}'"))?
        };
        self.forms[tab].set_text("seed", &seed.to_string());
        Ok(seed)
    }

    fn story_params(&mut self) -> Result<StoryParams, String> {
        let seed = self.parse_seed()?;
        let tab = self.tab.index();
        let form = &self.forms[tab];
        let policy =
            BranchPolicy::from_str(form.choice("policy"), true).map_err(|e| e.to_string())?;
        Ok(StoryParams {
            format: form.choice("format").into(),
            genre: form.choice("genre").into(),
            tone: form.choice("tone").into(),
            beats: form.number("beats").map(|v| v as usize),
            seed,
            episodes: form.number("episodes").map(|v| v as usize),
            policy,
            overrides: self.overrides[tab].clone(),
        })
    }

    /// Starts a background render for the current tab. `fresh` forgets fork
    /// choices made with `f`.
    fn generate(&mut self, fresh: bool) {
        if self.job.is_some() {
            self.set_status(Level::Warn, "Still working; wait for the current render");
            return;
        }
        let tab = self.tab.index();
        if fresh {
            self.overrides[tab].clear();
        }
        let result = match self.tab {
            Tab::Studio => self.start_studio(),
            Tab::Audio => self.start_audio(),
            Tab::Cinema => self.start_cinema(),
        };
        match result {
            Ok(job) => {
                self.set_status(Level::Info, format!("{}...", job.label));
                self.job = Some(job);
            }
            Err(message) => self.set_status(Level::Error, message),
        }
    }

    fn start_studio(&mut self) -> Result<Job<Done>, String> {
        let story = self.story_params()?;
        let form = self.form();
        let params = ProductionParams {
            story,
            feeling: optional_choice(form, "feeling"),
            theme: optional_choice(form, "theme"),
            region: optional_choice(form, "region"),
            instruments: None,
            bpm: None,
            audio_quality: form.choice("audio_quality").into(),
            video_quality: form.choice("video_quality").into(),
            volume: 1.0,
            overlays: form.toggle("hud"),
        };
        Ok(Job::spawn("Composing story and score", move |_| {
            Ok(Done::Studio(Box::new(compose_production(&params, None)?)))
        }))
    }

    fn start_cinema(&mut self) -> Result<Job<Done>, String> {
        let params = self.story_params()?;
        Ok(Job::spawn("Writing story", move |_| {
            Ok(Done::Cinema(Box::new(
                StoryEngine::new().generate(&params, None)?,
            )))
        }))
    }

    fn start_audio(&mut self) -> Result<Job<Done>, String> {
        let seed = self.parse_seed()?;
        let form = self.form();
        let instruments = match form.text("instruments").trim() {
            "" => None,
            list => Some(parse_instruments(list)?),
        };
        let params = ComposeParams {
            feeling: form.choice("feeling").into(),
            theme: form.choice("theme").into(),
            region: form.choice("region").into(),
            duration_sec: form.number("duration").unwrap_or(24.0),
            bpm: form.number("bpm"),
            quality: form.choice("audio_quality").into(),
            instruments,
            seed,
            full_random: false,
            cues: Default::default(),
        };
        let volume = form.number("volume").unwrap_or(1.0);
        Ok(Job::spawn("Composing", move |_| {
            let rendered = render_composition(&params)?;
            let master = mix_stems(&rendered.stems, &Default::default(), volume);
            let view = ScoreView::build(&rendered, &master);
            Ok(Done::Audio(Box::new(AudioOut {
                rendered,
                master,
                view,
            })))
        }))
    }

    /// Cycles the fork at or after the playhead and regenerates.
    fn cycle_fork(&mut self) {
        if self.tab == Tab::Audio {
            return;
        }
        if self.job.is_some() {
            self.set_status(Level::Warn, "Still working; wait for the current render");
            return;
        }
        let Some(scene) = self.scene() else {
            self.set_status(Level::Warn, "Generate a story first");
            return;
        };
        let current = self.current_shot().unwrap_or(0);
        let story = scene.story();
        let mut nodes = Vec::new();
        for (ep_index, ep) in story.episodes.iter().enumerate() {
            for node in &ep.choices {
                let shot = scene
                    .timeline
                    .shots
                    .iter()
                    .position(|s| s.episode == ep_index && s.beat == node.beat_index)
                    .unwrap_or(0);
                nodes.push((shot, node));
            }
        }
        let Some((_, node)) = nodes
            .iter()
            .find(|(shot, _)| *shot >= current)
            .or(nodes.last())
        else {
            self.set_status(Level::Warn, "This story has no forks");
            return;
        };
        let next = (node.chosen_index + 1) % node.options.len();
        let message = format!(
            "Fork {}: {}",
            node.node_id,
            node.options[next].stance.name()
        );
        let tab = self.tab.index();
        self.overrides[tab].insert(node.node_id.clone(), next);
        self.generate(false);
        if self.job.is_some() {
            self.set_status(Level::Info, format!("{message}; regenerating..."));
        }
    }

    // ---- export --------------------------------------------------------

    fn export(&mut self) {
        if self.job.is_some() {
            self.set_status(Level::Warn, "Still working; wait for the current render");
            return;
        }
        let seed = self.form().text("seed").to_string();
        let stem = format!("vespera_{}_{seed}", self.tab.slug());
        let base = self.out_dir.join(stem);
        let job = match self.tab {
            Tab::Audio => {
                let Some(out) = &self.audio else {
                    self.set_status(Level::Warn, "Nothing to export yet: press g to generate");
                    return;
                };
                let (master, sr, width) = (
                    out.master.clone(),
                    out.rendered.sample_rate,
                    out.rendered.sampwidth,
                );
                Job::spawn("Exporting audio", move |_| {
                    let exported = export_audio(&base, &master, sr, "wav", width)?;
                    Ok(Done::Exported {
                        files: vec![exported.path],
                        notes: Vec::new(),
                    })
                })
            }
            Tab::Studio => {
                let Some(Scene {
                    source: Source::Studio(production),
                    ..
                }) = &self.studio
                else {
                    self.set_status(Level::Warn, "Nothing to export yet: press g to generate");
                    return;
                };
                let production = Arc::clone(production);
                Job::spawn("Exporting production", move |progress| {
                    let report = |done, total| progress.set(done, total);
                    let summary = production.export(&base, Outputs::default(), Some(&report))?;
                    Ok(Done::Exported {
                        files: summary.files,
                        notes: summary.notes,
                    })
                })
            }
            Tab::Cinema => {
                let Some(Scene {
                    source: Source::Cinema(story),
                    ..
                }) = &self.cinema
                else {
                    self.set_status(Level::Warn, "Nothing to export yet: press g to generate");
                    return;
                };
                let story = Arc::clone(story);
                let quality = self.form().choice("video_quality").to_string();
                let overlays = self.form().toggle("hud");
                Job::spawn("Exporting video", move |progress| {
                    let path = base.with_extension("gif");
                    let report = |done, total| progress.set(done, total);
                    let result = export::export(
                        &story,
                        &ExportOptions {
                            path: &path,
                            format: "gif".parse::<Format>()?,
                            quality: &quality,
                            overlays,
                            audio: None,
                            progress: Some(&report),
                        },
                    )?;
                    Ok(Done::Exported {
                        files: vec![result.path],
                        notes: result.note.into_iter().collect(),
                    })
                })
            }
        };
        self.set_status(Level::Info, format!("{}...", job.label));
        self.job = Some(job);
    }

    // ---- per-tick work -------------------------------------------------

    /// Advances jobs, the playhead and the picture preview.
    pub fn tick(&mut self) {
        if let Some(result) = self.job.as_ref().and_then(Job::poll) {
            self.job = None;
            match result {
                Ok(done) => self.apply(done),
                Err(message) => self.set_status(Level::Error, message),
            }
        }
        if let Some((began, from)) = self.transport.started {
            let total = self.total_duration();
            let position = from + began.elapsed().as_secs_f64();
            if position >= total {
                self.transport.stop();
                self.transport.position = total;
                self.set_status(Level::Info, "Finished");
            } else {
                self.transport.position = position;
            }
        }
        self.refresh_preview();
    }

    fn apply(&mut self, done: Done) {
        self.transport.stop();
        self.transport.position = 0.0;
        match done {
            Done::Studio(production) => {
                let production = Arc::new(*production);
                let timeline = Timeline::new(&production.story);
                let score = ScoreView::build(&production.score, &production.master);
                let message = format!(
                    "{}: {} shots, {:.1} s, {:.0} BPM",
                    production.story.series_title,
                    timeline.shots.len(),
                    timeline.total,
                    production.score.bpm
                );
                self.studio = Some(Scene {
                    source: Source::Studio(production),
                    timeline,
                    score: Some(score),
                    preview: None,
                });
                self.set_status(Level::Ok, message);
            }
            Done::Cinema(story) => {
                let story = Arc::new(*story);
                let timeline = Timeline::new(&story);
                let message = format!(
                    "{}: {} shots, {:.1} s",
                    story.series_title,
                    timeline.shots.len(),
                    timeline.total
                );
                self.cinema = Some(Scene {
                    source: Source::Cinema(story),
                    timeline,
                    score: None,
                    preview: None,
                });
                self.set_status(Level::Ok, message);
            }
            Done::Audio(out) => {
                let message = format!(
                    "{:.1} s at {:.0} BPM in {}",
                    out.rendered.duration_sec(),
                    out.rendered.bpm,
                    out.rendered.scale_name
                );
                self.audio = Some(*out);
                self.set_status(Level::Ok, message);
            }
            Done::Exported { files, notes } => {
                let names: Vec<String> = files.iter().map(|f| f.display().to_string()).collect();
                let mut message = format!("Wrote {}", names.join(", "));
                if let Some(note) = notes.first() {
                    message.push_str(&format!(" ({note})"));
                }
                self.set_status(Level::Ok, message);
            }
        }
    }

    fn refresh_preview(&mut self) {
        let position = self.transport.position;
        let quality_name = self.form().choice("video_quality").to_string();
        let reg = cinema();
        let base = reg
            .qualities
            .get(&quality_name)
            .or_else(|| reg.qualities.get("draft"))
            .or_else(|| reg.qualities.values().next());
        let Some(base) = base.copied() else { return };
        let quality = RenderQuality {
            width: PREVIEW_WIDTH,
            height: PREVIEW_HEIGHT,
            fps: PREVIEW_FPS as u32,
            ..base
        };
        let Some(scene) = self.scene_mut() else {
            return;
        };
        let Some((shot, local)) = scene.timeline.locate(position) else {
            return;
        };
        let key = (shot, (position * PREVIEW_FPS) as u64);
        if scene.preview.as_ref().is_some_and(|(k, _)| *k == key) {
            return;
        }
        let at = scene.timeline.shots[shot];
        let story = scene.story();
        let episode = &story.episodes[at.episode];
        let frame = render_frame(
            episode,
            &episode.beats[at.beat],
            local,
            key.1,
            &quality,
            false,
        );
        scene.preview = Some((key, frame));
    }
}
