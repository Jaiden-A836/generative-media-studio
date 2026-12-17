//! Rendering and output: frames, GIF, MP4 with sound, WAV, screenplay, JSON
//! and a contact sheet.

use std::fmt::Write as _;
use std::fs::{self, File};
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::str::FromStr;
use std::thread;

use serde_json::json;

use super::ShowError;
use super::cast::{Color, hex};
use super::draw::{Canvas, Pen, mix, shade};
use super::fx as visual_fx;
use super::rig::{Art, Pose, body_width, draw_character};
use super::script::{Beat, Show};
use super::sets::{Look, draw_set};
use super::sound::{self, Voiced};
use super::timeline::{self, Moment, SceneState, Timeline};
use crate::audio::Stereo;
use crate::audio::export::wav_bytes;
use crate::cinema::raster::Frame;
use crate::registry::cinema::{RenderQuality, cinema};
use crate::registry::shows::{ShowFormat, shows};

/// A show with its audio and timing, ready to render.
pub struct Production {
    pub show: Show,
    pub voiced: Voiced,
    pub timeline: Timeline,
    pub audio: Stereo,
    format: &'static ShowFormat,
    look: Look,
}

/// Output kinds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Output {
    Mp4,
    Gif,
    Wav,
    Script,
    Json,
    Sheet,
}

impl Output {
    pub const ALL: [Self; 6] = [
        Self::Mp4,
        Self::Gif,
        Self::Wav,
        Self::Script,
        Self::Json,
        Self::Sheet,
    ];

    /// Returns the name of an output kind.
    pub fn name(self) -> &'static str {
        match self {
            Self::Mp4 => "mp4",
            Self::Gif => "gif",
            Self::Wav => "wav",
            Self::Script => "script",
            Self::Json => "json",
            Self::Sheet => "sheet",
        }
    }

    /// Returns the file extension of an output kind.
    pub fn extension(self) -> &'static str {
        match self {
            Self::Mp4 => "mp4",
            Self::Gif => "gif",
            Self::Wav => "wav",
            Self::Script => "md",
            Self::Json => "json",
            Self::Sheet => "png",
        }
    }

    /// Whether the output needs frames rendered.
    pub fn is_visual(self) -> bool {
        matches!(self, Self::Mp4 | Self::Gif | Self::Sheet)
    }
}

impl FromStr for Output {
    type Err = ShowError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let key = s.trim().to_ascii_lowercase();
        Self::ALL
            .into_iter()
            .find(|o| o.name() == key || o.extension() == key)
            .ok_or_else(|| ShowError::Script {
                context: "output".into(),
                message: format!("unknown output `{s}`; use mp4, gif, wav, script, json or sheet"),
            })
    }
}

/// What an export produced.
#[derive(Debug)]
pub struct Report {
    pub path: PathBuf,
    pub frames: usize,
    pub seconds: f64,
    pub note: Option<String>,
}

/// Options for [`export`].
pub struct Options<'a> {
    pub output: Output,
    pub path: &'a Path,
    pub quality: &'a str,
    pub subtitles: bool,
    pub progress: Option<&'a (dyn Fn(usize, usize) + Sync)>,
}

/// Finds a render quality by name.
pub fn quality_profile(name: &str) -> Result<&'static RenderQuality, ShowError> {
    cinema()
        .qualities
        .get(name)
        .ok_or_else(|| ShowError::UnknownQuality(name.to_string()))
}

impl Production {
    /// Voices, lays out and mixes a script.
    pub fn new(show: Show) -> Result<Self, ShowError> {
        let format = shows()
            .formats
            .get(&show.format)
            .ok_or_else(|| ShowError::UnknownFormat {
                name: show.format.clone(),
                hint: String::new(),
            })?;
        let with_theme = show.length != super::script::Length::Scene;
        let voiced = sound::prepare(&show, with_theme)?;
        let timeline = timeline::build(&show, &voiced);
        let audio = sound::mix(&show, &voiced, &timeline)?;
        let look = Look {
            sky_top: hex(&format.palette.sky[0]),
            sky_bottom: hex(&format.palette.sky[1]),
            ground: hex(&format.palette.ground),
            ink: hex(&format.palette.ink),
            accent: hex(&format.palette.accent),
            art: Art::parse(&format.art),
        };
        Ok(Self {
            show,
            voiced,
            timeline,
            audio,
            format,
            look,
        })
    }

    /// Returns the number of frames at a frame rate.
    pub fn frame_count(&self, fps: u32) -> usize {
        (self.timeline.duration * f64::from(fps)).ceil() as usize
    }

    /// Draws the picture at `t` seconds into an RGB frame.
    pub fn render_frame(&self, t: f64, width: usize, subtitles: bool) -> Frame {
        const SS: usize = 2;
        let mut cv = Canvas::new(width * SS, width * SS * 9 / 16);
        match self.timeline.at(&self.show, &self.voiced, t) {
            Moment::Scene(state) => self.draw_scene(&mut cv, &state, subtitles),
            Moment::Opening { progress, t } => self.draw_opening(&mut cv, progress, t),
            Moment::Ending { progress, t } => self.draw_ending(&mut cv, progress, t),
        }
        cv.downsample(SS)
    }

    /// Builds the pose for a character in a frame.
    fn pose(&self, c: &timeline::CharState, t: f64) -> Pose {
        Pose {
            x: c.x,
            ground: c.ground,
            scale: c.scale,
            facing: c.facing,
            emotion: c.emotion,
            mouth: c.mouth,
            walk: c.walk,
            talk: c.talk,
            blink: c.blink,
            t,
            seed: c.who as u64 * 977 + 13,
            look: c.look,
        }
    }

    /// Creates a pen with the hand-drawn look of the show style.
    fn pen_for<'a>(&self, cv: &'a mut Canvas, cx: f64, cy: f64, zoom: f64, t: f64) -> Pen<'a> {
        let mut pen = Pen::new(cv, cx, cy, zoom);
        pen.boil = self.look.art.boil();
        pen.boil_step = self
            .look
            .art
            .motion_steps()
            .map_or((t * 12.0) as u64, |n| (t * n) as u64);
        pen
    }

    /// Draws a scene frame with characters, effects and subtitles.
    fn draw_scene(&self, cv: &mut Canvas, state: &SceneState, subtitles: bool) {
        let t = state.local_t;
        cv.clear(self.look.ink);
        {
            let cam = state.camera;
            let mut pen = self.pen_for(cv, cam.cx, cam.cy, cam.zoom, t);
            draw_set(&mut pen, &state.set, &self.look, t);
            for c in &state.chars {
                let ch = &self.show.episode.cast[c.who];
                if ch.offscreen {
                    continue;
                }
                let shadow_w = body_width(&ch.design) * c.scale * 0.55;
                pen.ell(c.x, c.ground + 6.0, shadow_w, 12.0, [0, 0, 0], 0.22);
                draw_character(
                    &mut pen,
                    &ch.design,
                    &self.pose(c, t),
                    self.look.ink,
                    self.look.art,
                );
            }
            let focus = state
                .chars
                .iter()
                .find(|c| c.talk > 0.0)
                .or_else(|| state.chars.first())
                .map_or((800.0, 770.0), |c| (c.x, c.ground));
            for (kind, p, age) in &state.fx {
                visual_fx::draw(
                    &mut pen,
                    kind,
                    *p,
                    t - (p * visual_fx::duration(kind)) + age,
                    self.look.accent,
                    focus,
                );
            }
        }
        let mut pen = self.pen_for(cv, 800.0, 450.0, 1.0, t);
        if let Some(text) = &state.caption {
            self.draw_caption(&mut pen, text);
        }
        if subtitles && let Some((who, text)) = &state.subtitle {
            let name = who.map(|w| self.show.episode.cast[w].name.as_str());
            self.draw_subtitle(&mut pen, name, text);
        }
    }

    /// Draws a caption banner.
    fn draw_caption(&self, pen: &mut Pen<'_>, text: &str) {
        let text = text.to_uppercase();
        let size = (1300.0 / text.chars().count().max(1) as f64).clamp(24.0, 56.0);
        let w = text.chars().count() as f64 * size;
        pen.rect(
            800.0 - w / 2.0 - 30.0,
            60.0,
            800.0 + w / 2.0 + 30.0,
            60.0 + size + 40.0,
            [0, 0, 0],
            0.55,
        );
        pen.text(800.0 - w / 2.0, 80.0, &text, size, [255, 255, 255]);
    }

    /// Draws subtitles with the speaker's name.
    fn draw_subtitle(&self, pen: &mut Pen<'_>, name: Option<&str>, text: &str) {
        let size = 30.0;
        let width_chars = 50;
        let lines = wrap(text, width_chars);
        let top = 900.0
            - 40.0
            - lines.len() as f64 * (size + 8.0)
            - if name.is_some() { size + 6.0 } else { 0.0 };
        let widest = lines.iter().map(|l| l.chars().count()).max().unwrap_or(0) as f64 * size;
        pen.rect(
            800.0 - widest / 2.0 - 30.0,
            top - 14.0,
            800.0 + widest / 2.0 + 30.0,
            900.0 - 18.0,
            [0, 0, 0],
            0.6,
        );
        let mut y = top;
        if let Some(n) = name {
            let color = hex(&self.format.palette.subtitle);
            pen.text(
                800.0 - widest / 2.0,
                y,
                &format!("{}:", n.to_uppercase()),
                size * 0.85,
                color,
            );
            y += size + 6.0;
        }
        for line in lines {
            let w = line.chars().count() as f64 * size;
            pen.text(800.0 - w / 2.0, y, &line, size, [255, 255, 255]);
            y += size + 8.0;
        }
    }

    /// Draws the background of a title or end card.
    fn card_background(&self, cv: &mut Canvas, t: f64) -> (Color, Color) {
        let bg = hex(&self.format.palette.title_bg);
        let fg = hex(&self.format.palette.title_fg);
        cv.clear(bg);
        let mut pen = self.pen_for(cv, 800.0, 450.0, 1.0, t);
        for k in 0..14 {
            let ang = f64::from(k) * 0.4488 + t * 0.15;
            let (dx, dy) = (ang.cos(), ang.sin());
            pen.line(
                (800.0, 450.0),
                (800.0 + dx * 1800.0, 450.0 + dy * 1800.0),
                90.0,
                shade(bg, if k % 2 == 0 { 1.1 } else { 0.92 }),
            );
        }
        (bg, fg)
    }

    /// Draws the opening title card with the cast.
    fn draw_opening(&self, cv: &mut Canvas, progress: f64, t: f64) {
        let (bg, fg) = self.card_background(cv, t);
        let accent = self.look.accent;
        let cast: Vec<_> = self
            .show
            .episode
            .cast
            .iter()
            .filter(|c| !c.offscreen && !c.guest)
            .collect();
        let mut pen = self.pen_for(cv, 800.0, 450.0, 1.0, t);
        let title = self.show.title.to_uppercase();
        let size = (1400.0 / title.chars().count().max(1) as f64).min(120.0);
        let w = title.chars().count() as f64 * size;
        let pop = (progress * 6.0).min(1.0);
        let bounce = (1.0 - pop) * -240.0 + (t * 3.0).sin() * 4.0;
        pen.rect(
            800.0 - w / 2.0 - 50.0,
            150.0 + bounce,
            800.0 + w / 2.0 + 50.0,
            150.0 + size + 60.0 + bounce,
            shade(bg, 0.6),
            0.85,
        );
        pen.text(
            800.0 - w / 2.0 + 5.0,
            180.0 + bounce + 5.0,
            &title,
            size,
            shade(bg, 0.3),
        );
        pen.text(800.0 - w / 2.0, 180.0 + bounce, &title, size, fg);
        if progress > 0.15 {
            let ep = format!(
                "EPISODE {}: {}",
                self.show.episode.number,
                self.show.episode.title.to_uppercase()
            );
            let es = (1300.0 / ep.chars().count().max(1) as f64).min(40.0);
            let ew = ep.chars().count() as f64 * es;
            pen.text(
                800.0 - ew / 2.0,
                150.0 + size + 100.0,
                &ep,
                es,
                mix(fg, accent, 0.5),
            );
        }
        let n = cast.len().max(1);
        for (i, ch) in cast.iter().enumerate() {
            let enter = 0.15 + 0.5 * i as f64 / n as f64;
            let p = ((progress - enter) / 0.2).clamp(0.0, 1.0);
            if p <= 0.0 {
                continue;
            }
            let x = 260.0 + 1080.0 * (i as f64 + 0.5) / n as f64;
            let slide = (1.0 - p) * 600.0;
            let pose = Pose {
                x: x + if i % 2 == 0 { -slide } else { slide },
                ground: 840.0,
                scale: 0.9,
                facing: if i % 2 == 0 { 1.0 } else { -1.0 },
                emotion: super::script::Emotion::Happy,
                mouth: (0.0, 0.0),
                walk: (p < 1.0).then_some(t * 11.0),
                talk: 0.0,
                blink: false,
                t,
                seed: ch.id as u64 * 977 + 13,
                look: 0.6,
            };
            draw_character(&mut pen, &ch.design, &pose, self.look.ink, self.look.art);
        }
    }

    /// Draws the end card with the cast.
    fn draw_ending(&self, cv: &mut Canvas, progress: f64, t: f64) {
        let (_, fg) = self.card_background(cv, t + 3.0);
        let mut pen = self.pen_for(cv, 800.0, 450.0, 1.0, t);
        let line = "THE END";
        let size = 110.0;
        let w = line.len() as f64 * size;
        pen.text(800.0 - w / 2.0, 190.0, line, size, fg);
        let tag = self.show.tagline.to_uppercase();
        let ts = (1300.0 / tag.chars().count().max(1) as f64).min(32.0);
        let tw = tag.chars().count() as f64 * ts;
        pen.text(
            800.0 - tw / 2.0,
            340.0,
            &tag,
            ts,
            mix(fg, self.look.accent, 0.5),
        );
        let cast: Vec<_> = self
            .show
            .episode
            .cast
            .iter()
            .filter(|c| !c.offscreen)
            .collect();
        for (i, ch) in cast.iter().enumerate() {
            let n = cast.len().max(1);
            let x = 200.0 + 1200.0 * (i as f64 + 0.5) / n as f64;
            let pose = Pose {
                x,
                ground: 780.0,
                scale: 0.8,
                facing: 1.0,
                emotion: super::script::Emotion::Happy,
                mouth: (0.0, 0.0),
                walk: None,
                talk: 0.0,
                blink: (t + i as f64).rem_euclid(3.0) < 0.12,
                t,
                seed: ch.id as u64 * 977 + 13,
                look: 0.6,
            };
            draw_character(&mut pen, &ch.design, &pose, self.look.ink, self.look.art);
            let name = ch.name.to_uppercase();
            let nw = name.chars().count() as f64 * 20.0;
            pen.text(x - nw / 2.0, 800.0, &name, 20.0, fg);
        }
        if progress > 0.9 {
            let (x0, y0, x1, y1) = pen.view();
            pen.rect(x0, y0, x1, y1, [0, 0, 0], (progress - 0.9) * 10.0);
        }
    }

    /// Markdown screenplay.
    pub fn screenplay(&self) -> String {
        let ep = &self.show.episode;
        let mut out = String::new();
        let _ = writeln!(out, "# {}", self.show.title);
        let _ = writeln!(
            out,
            "\n*{}* · {} · episode {}: **{}**\n",
            self.show.tagline, self.show.format_name, ep.number, ep.title
        );
        let _ = writeln!(
            out,
            "Seed `{}` · length `{}` · running time {}\n",
            self.show.seed,
            self.show.length.name(),
            clock(self.timeline.duration)
        );
        let _ = writeln!(out, "## Cast\n");
        for c in &ep.cast {
            let _ = writeln!(
                out,
                "- **{}** ({}){}",
                c.name,
                c.label,
                if c.guest { " — guest" } else { "" }
            );
        }
        if !ep.running_gag.is_empty() {
            let _ = writeln!(out, "\nRunning gag: {}", ep.running_gag);
        }
        for (i, scene) in ep.scenes.iter().enumerate() {
            let timed = self.timeline.scenes.get(i);
            let _ = writeln!(
                out,
                "\n## Scene {} — {} ({})\n",
                i + 1,
                scene.set.replace('_', " "),
                timed.map_or(String::new(), |t| clock(t.start))
            );
            for beat in &scene.beats {
                match beat {
                    Beat::Line {
                        who,
                        text,
                        emotion,
                        sung,
                    } => {
                        let name = who.map_or("ALL", |w| ep.cast[w].name.as_str());
                        let mark = if *sung { "♪ " } else { "" };
                        let _ = writeln!(
                            out,
                            "**{}** ({}): {mark}{text}\n",
                            name.to_uppercase(),
                            emotion.label()
                        );
                    }
                    Beat::Sfx { name } => {
                        let _ = writeln!(out, "*[sound: {name}]*\n");
                    }
                    Beat::Fx { name } => {
                        let _ = writeln!(out, "*[effect: {name}]*\n");
                    }
                    Beat::Enter { who, .. } => {
                        let _ = writeln!(out, "*{} enters.*\n", ep.cast[*who].name);
                    }
                    Beat::Exit { who, .. } => {
                        let _ = writeln!(out, "*{} leaves.*\n", ep.cast[*who].name);
                    }
                    Beat::Pause { .. } => {
                        let _ = writeln!(out, "*(beat)*\n");
                    }
                    Beat::Caption { text } => {
                        let _ = writeln!(out, "> {text}\n");
                    }
                }
            }
        }
        out
    }

    /// The script and timing as JSON.
    pub fn to_json(&self) -> Result<String, ShowError> {
        let ep = &self.show.episode;
        let scenes: Vec<_> = self
            .timeline
            .scenes
            .iter()
            .map(|s| {
                json!({
                    "set": s.set,
                    "start": round2(s.start),
                    "end": round2(s.end),
                    "mood": format!("{:?}", s.mood),
                    "lines": s.clips.iter().map(|c| json!({
                        "who": c.who.map(|w| ep.cast[w].name.clone()),
                        "text": c.text,
                        "emotion": c.emotion.label(),
                        "sung": c.sung,
                        "start": round2(c.start),
                        "duration": round2(c.dur),
                    })).collect::<Vec<_>>(),
                })
            })
            .collect();
        let doc = json!({
            "title": self.show.title,
            "tagline": self.show.tagline,
            "style": self.show.format,
            "seed": self.show.seed,
            "length": self.show.length.name(),
            "episode": { "number": ep.number, "title": ep.title },
            "duration": round2(self.timeline.duration),
            "cast": ep.cast.iter().map(|c| json!({"name": c.name, "role": c.role, "label": c.label, "guest": c.guest})).collect::<Vec<_>>(),
            "scenes": scenes,
        });
        serde_json::to_string_pretty(&doc).map_err(|e| ShowError::Encode(e.to_string()))
    }

    /// Renders frames in parallel batches and hands them over in order.
    pub fn for_each_frame<E>(
        &self,
        quality: &RenderQuality,
        subtitles: bool,
        progress: Option<&(dyn Fn(usize, usize) + Sync)>,
        mut sink: impl FnMut(&Frame) -> Result<(), E>,
    ) -> Result<usize, E> {
        let total = self.frame_count(quality.fps);
        let workers = thread::available_parallelism()
            .map_or(4, usize::from)
            .clamp(1, 8);
        let batch = workers * 2;
        let fps = f64::from(quality.fps);
        let mut next = 0;
        while next < total {
            let end = (next + batch).min(total);
            let indices: Vec<usize> = (next..end).collect();
            let frames: Vec<Frame> = thread::scope(|scope| {
                let handles: Vec<_> = indices
                    .chunks(2)
                    .map(|chunk| {
                        scope.spawn(move || {
                            chunk
                                .iter()
                                .map(|i| {
                                    self.render_frame(*i as f64 / fps, quality.width, subtitles)
                                })
                                .collect::<Vec<_>>()
                        })
                    })
                    .collect();
                handles
                    .into_iter()
                    .flat_map(|h| h.join().unwrap_or_default())
                    .collect()
            });
            for frame in &frames {
                sink(frame)?;
            }
            next = end;
            if let Some(report) = progress {
                report(next, total);
            }
        }
        Ok(total)
    }
}

/// Rounds a number to two decimals.
fn round2(x: f64) -> f64 {
    (x * 100.0).round() / 100.0
}

/// Formats seconds as minutes and seconds.
fn clock(secs: f64) -> String {
    let s = secs.round() as u64;
    format!("{}:{:02}", s / 60, s % 60)
}

/// Breaks text into lines of a maximum width.
fn wrap(text: &str, width: usize) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    let mut cur = String::new();
    for word in text.split_whitespace() {
        if !cur.is_empty() && cur.chars().count() + 1 + word.chars().count() > width {
            lines.push(std::mem::take(&mut cur));
        }
        if !cur.is_empty() {
            cur.push(' ');
        }
        cur.push_str(word);
    }
    if !cur.is_empty() {
        lines.push(cur);
    }
    lines
}

/// Converts an IO error into a show error for a path.
fn io_err(path: &Path) -> impl FnOnce(std::io::Error) -> ShowError + '_ {
    move |source| ShowError::Io {
        path: path.to_path_buf(),
        source,
    }
}

/// Creates the folder that will hold a file.
fn ensure_parent(path: &Path) -> Result<(), ShowError> {
    match path.parent().filter(|d| !d.as_os_str().is_empty()) {
        Some(dir) => fs::create_dir_all(dir).map_err(io_err(dir)),
        None => Ok(()),
    }
}

/// Tells whether ffmpeg is installed.
fn ffmpeg_available() -> bool {
    Command::new("ffmpeg")
        .arg("-version")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

/// Writes frames as an animated GIF.
fn write_gif(
    prod: &Production,
    target: &Path,
    q: &RenderQuality,
    opts: &Options<'_>,
) -> Result<usize, ShowError> {
    let file = File::create(target).map_err(io_err(target))?;
    let (w, h) = (q.width as u16, q.height as u16);
    let mut encoder = gif::Encoder::new(BufWriter::new(file), w, h, &[])
        .map_err(|e| ShowError::Encode(e.to_string()))?;
    encoder
        .set_repeat(gif::Repeat::Infinite)
        .map_err(|e| ShowError::Encode(e.to_string()))?;
    let delay = ((100.0 / f64::from(q.fps)).round() as u16).max(1);
    prod.for_each_frame(q, opts.subtitles, opts.progress, |frame| {
        let mut f = gif::Frame::from_rgb_speed(w, h, &frame.rgb, 10);
        f.delay = delay;
        encoder
            .write_frame(&f)
            .map_err(|e| ShowError::Encode(e.to_string()))
    })
}

/// Writes frames and sound as an MP4 through ffmpeg.
fn write_mp4(
    prod: &Production,
    target: &Path,
    q: &RenderQuality,
    opts: &Options<'_>,
) -> Result<usize, ShowError> {
    let audio_path = target.with_extension("show_audio.wav");
    fs::write(&audio_path, wav_bytes(&prod.audio, prod.voiced.sr, 2))
        .map_err(io_err(&audio_path))?;
    let mut command = Command::new("ffmpeg");
    command
        .args([
            "-y",
            "-loglevel",
            "error",
            "-f",
            "rawvideo",
            "-pix_fmt",
            "rgb24",
        ])
        .args(["-s", &format!("{}x{}", q.width, q.height)])
        .args(["-r", &q.fps.to_string(), "-i", "-"])
        .arg("-i")
        .arg(&audio_path)
        .args([
            "-c:v",
            "libx264",
            "-pix_fmt",
            "yuv420p",
            "-c:a",
            "aac",
            "-b:a",
            "192k",
            "-shortest",
        ])
        .arg(target)
        .stdin(Stdio::piped());
    let mut child = command.spawn().map_err(io_err(target))?;
    let mut stdin = child
        .stdin
        .take()
        .ok_or_else(|| ShowError::Encode("ffmpeg stdin unavailable".into()))?;
    let streamed = prod.for_each_frame(q, opts.subtitles, opts.progress, |frame| {
        stdin.write_all(&frame.rgb)
    });
    drop(stdin);
    let status = child.wait().map_err(io_err(target))?;
    let _ = fs::remove_file(&audio_path);
    match streamed {
        Ok(count) if status.success() => Ok(count),
        Ok(_) => Err(ShowError::Encode(format!("ffmpeg exited with {status}"))),
        Err(e) => Err(ShowError::Encode(format!("ffmpeg pipe failed: {e}"))),
    }
}

/// Writes a contact sheet of frames from across the show.
fn write_sheet(
    prod: &Production,
    target: &Path,
    q: &RenderQuality,
    opts: &Options<'_>,
) -> Result<usize, ShowError> {
    let picks = 12usize;
    let cols = 3usize;
    let rows = picks.div_ceil(cols);
    let (fw, fh) = (q.width, q.height);
    let mut sheet = vec![10u8; cols * fw * rows * fh * 3];
    let moments = sample_times(prod, picks);
    for (n, t) in moments.iter().enumerate() {
        let frame = prod.render_frame(*t, fw, opts.subtitles);
        let (ox, oy) = ((n % cols) * fw, (n / cols) * fh);
        for y in 0..fh {
            let src = y * fw * 3;
            let dst = ((oy + y) * cols * fw + ox) * 3;
            sheet[dst..dst + fw * 3].copy_from_slice(&frame.rgb[src..src + fw * 3]);
        }
        if let Some(report) = opts.progress {
            report(n + 1, picks);
        }
    }
    let image = image::RgbImage::from_raw((cols * fw) as u32, (rows * fh) as u32, sheet)
        .ok_or_else(|| ShowError::Encode("sheet buffer size mismatch".into()))?;
    image
        .save(target)
        .map_err(|e| ShowError::Encode(e.to_string()))?;
    Ok(picks)
}

/// Moments worth showing: spread through the show, biased to lines.
fn sample_times(prod: &Production, n: usize) -> Vec<f64> {
    let mut times: Vec<f64> = vec![prod.timeline.opening.map_or(0.5, |o| (o.0 + o.1) * 0.6)];
    let lines: Vec<f64> = prod
        .timeline
        .scenes
        .iter()
        .flat_map(|s| s.clips.iter().map(|c| c.start + c.dur * 0.5))
        .collect();
    let slots = n.saturating_sub(2).max(1);
    for i in 0..slots {
        if lines.is_empty() {
            times.push(prod.timeline.duration * (i as f64 + 0.5) / slots as f64);
        } else {
            times.push(lines[(lines.len() * (2 * i + 1) / (2 * slots)).min(lines.len() - 1)]);
        }
    }
    times.push(
        prod.timeline
            .ending
            .map_or(prod.timeline.duration - 0.1, |e| e.0 + (e.1 - e.0) * 0.5),
    );
    times
}

/// Writes one output file, replacing the path's extension.
pub fn export(prod: &Production, opts: &Options<'_>) -> Result<Report, ShowError> {
    let q = quality_profile(opts.quality)?;
    let mut target = opts.path.with_extension(opts.output.extension());
    ensure_parent(&target)?;
    let seconds = prod.timeline.duration;
    let mut note = None;
    let frames = match opts.output {
        Output::Script => {
            fs::write(&target, prod.screenplay()).map_err(io_err(&target))?;
            0
        }
        Output::Json => {
            fs::write(&target, prod.to_json()?).map_err(io_err(&target))?;
            0
        }
        Output::Wav => {
            fs::write(&target, wav_bytes(&prod.audio, prod.voiced.sr, 2))
                .map_err(io_err(&target))?;
            0
        }
        Output::Sheet => write_sheet(prod, &target, q, opts)?,
        Output::Gif => write_gif(prod, &target, q, opts)?,
        Output::Mp4 => {
            if ffmpeg_available() {
                write_mp4(prod, &target, q, opts)?
            } else {
                target = target.with_extension("gif");
                note = Some("ffmpeg not found: wrote a silent GIF instead; the sound track is saved as a .wav next to it".into());
                let wav = target.with_extension("wav");
                fs::write(&wav, wav_bytes(&prod.audio, prod.voiced.sr, 2)).map_err(io_err(&wav))?;
                write_gif(prod, &target, q, opts)?
            }
        }
    };
    Ok(Report {
        path: target,
        frames,
        seconds,
        note,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::show::script::{Length, ShowParams, generate};

    /// Builds a production for tests.
    fn production(format: &str, length: Length, seed: u64) -> Production {
        let show = generate(&ShowParams {
            format: Some(format.into()),
            seed,
            episode: 1,
            length,
        })
        .expect("show");
        Production::new(show).expect("production")
    }

    /// Checks that wrapping breaks on words.
    #[test]
    fn wrap_breaks_on_words() {
        assert_eq!(
            wrap("one two three four", 9),
            vec!["one two", "three", "four"]
        );
        assert!(wrap("", 10).is_empty());
    }

    /// Checks that every style renders cards and scenes.
    #[test]
    fn every_style_renders_cards_and_scenes() {
        for key in crate::show::script::format_keys() {
            let prod = production(key, Length::Short, 3);
            let moments = [
                prod.timeline.opening.map_or(0.1, |o| o.1 * 0.8),
                prod.timeline.scenes[0].start + 1.0,
                prod.timeline.duration - 1.0,
            ];
            for t in moments {
                let f = prod.render_frame(t, 160, true);
                assert_eq!((f.width, f.height), (160, 90));
                let distinct = f
                    .rgb
                    .as_chunks::<3>()
                    .0
                    .iter()
                    .map(|p| (p[0] / 32, p[1] / 32, p[2] / 32))
                    .collect::<std::collections::HashSet<_>>();
                assert!(distinct.len() > 4, "{key} at {t:.1}s looks empty");
            }
        }
    }

    /// Checks that the audio matches the timeline and does not clip.
    #[test]
    fn audio_matches_the_timeline_and_is_not_clipped() {
        let prod = production("tiny_friends", Length::Short, 4);
        let secs = prod.audio.len() as f64 / f64::from(prod.voiced.sr);
        assert!(
            (secs - prod.timeline.duration).abs() < 1.0,
            "{secs} vs {}",
            prod.timeline.duration
        );
        let peak = prod
            .audio
            .left
            .iter()
            .chain(&prod.audio.right)
            .fold(0.0_f32, |m, s| m.max(s.abs()));
        assert!((0.3..=1.0).contains(&peak), "{peak}");
    }

    /// Checks that script, JSON, WAV and sheet exports are written.
    #[test]
    fn exports_script_json_wav_and_sheet() {
        let prod = production("paper_town", Length::Scene, 9);
        let dir = std::path::PathBuf::from(".ai/tmp/show/export_test");
        let _ = fs::remove_dir_all(&dir);
        for output in [Output::Script, Output::Json, Output::Wav, Output::Sheet] {
            let report = export(
                &prod,
                &Options {
                    output,
                    path: &dir.join("clip"),
                    quality: "draft",
                    subtitles: true,
                    progress: None,
                },
            )
            .expect("export");
            assert!(
                fs::metadata(&report.path).is_ok_and(|m| m.len() > 100),
                "{output:?}"
            );
        }
        let json: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(dir.join("clip.json")).expect("json"))
                .expect("parse");
        assert!(json["scenes"].as_array().is_some_and(|s| !s.is_empty()));
        assert!(
            fs::read_to_string(dir.join("clip.md"))
                .expect("md")
                .contains("## Scene 1")
        );
    }

    /// Checks that frames stream in order.
    #[test]
    fn frames_stream_in_order() {
        let prod = production("family_sitcom", Length::Scene, 2);
        let q = quality_profile("draft").expect("draft");
        let mut n = 0;
        let total = prod
            .for_each_frame::<()>(q, false, None, |f| {
                assert_eq!(f.width, q.width);
                n += 1;
                Ok(())
            })
            .expect("frames");
        assert_eq!(n, total);
        assert!(total as f64 >= prod.timeline.duration * f64::from(q.fps) - 1.0);
    }
}
