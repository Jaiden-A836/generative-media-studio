//! Story output: animated GIF, MP4 (through `ffmpeg`, optionally with an
//! audio track), PNG contact sheet, Markdown screenplay and JSON data.
//! Frames are rendered in parallel batches and streamed to the encoder, so
//! memory stays flat however long the story runs.

use std::fmt::Write as _;
use std::fs::{self, File};
use std::io::{self, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::str::FromStr;

use serde::Serialize;
use thiserror::Error;

use super::raster::Frame;
use super::render::{FramePlan, plan_frames, render_batch};
use super::story::{Episode, ShotBeat, Story};
use crate::audio::Stereo;
use crate::audio::export::wav_bytes;
use crate::registry::cinema::{RenderQuality, cinema};

const BATCH: usize = 48;

/// Failures while exporting a story.
#[derive(Debug, Error)]
pub enum ExportError {
    #[error("cannot write {path}: {source}")]
    Io { path: PathBuf, source: io::Error },
    #[error("unknown render quality '{0}'")]
    UnknownQuality(String),
    #[error("unsupported export format '{0}' (expected gif, mp4, png, md or json)")]
    UnknownFormat(String),
    #[error("the story has no frames to render")]
    NoFrames,
    #[error("image encoding failed: {0}")]
    Encode(String),
}

fn io_err(path: &Path) -> impl FnOnce(io::Error) -> ExportError + '_ {
    move |source| ExportError::Io {
        path: path.to_path_buf(),
        source,
    }
}

/// Output kinds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Gif,
    Mp4,
    Png,
    Markdown,
    Json,
}

impl Format {
    /// File extension.
    pub fn extension(self) -> &'static str {
        match self {
            Self::Gif => "gif",
            Self::Mp4 => "mp4",
            Self::Png => "png",
            Self::Markdown => "md",
            Self::Json => "json",
        }
    }

    /// Formats that need rendered frames.
    pub fn is_visual(self) -> bool {
        matches!(self, Self::Gif | Self::Mp4 | Self::Png)
    }
}

impl FromStr for Format {
    type Err = ExportError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim_start_matches('.').to_ascii_lowercase().as_str() {
            "gif" => Ok(Self::Gif),
            "mp4" => Ok(Self::Mp4),
            "png" => Ok(Self::Png),
            "md" | "markdown" => Ok(Self::Markdown),
            "json" => Ok(Self::Json),
            other => Err(ExportError::UnknownFormat(other.to_string())),
        }
    }
}

/// Audio to mux into an MP4.
pub struct AudioTrack<'a> {
    pub audio: &'a Stereo,
    pub sample_rate: u32,
    pub sampwidth: u32,
}

/// What to export and how.
pub struct ExportOptions<'a> {
    pub path: &'a Path,
    pub format: Format,
    pub quality: &'a str,
    pub overlays: bool,
    pub audio: Option<AudioTrack<'a>>,
    /// Called with `(frames done, frames total)` while rendering.
    pub progress: Option<&'a dyn Fn(usize, usize)>,
}

/// What an export produced.
#[derive(Debug, Clone)]
pub struct ExportReport {
    pub path: PathBuf,
    pub frames: usize,
    pub fps: u32,
    /// Set when a fallback happened or something was skipped.
    pub note: Option<String>,
}

/// Looks up a render quality profile.
pub fn quality_profile(name: &str) -> Result<&'static RenderQuality, ExportError> {
    cinema()
        .qualities
        .get(name)
        .ok_or_else(|| ExportError::UnknownQuality(name.to_string()))
}

fn pos(p: [f64; 3]) -> String {
    format!("({:.2}, {:.2}, {:.2})", p[0], p[1], p[2])
}

/// Formats the story as a Markdown screenplay.
pub fn screenplay(story: &Story) -> String {
    let mut out = String::new();
    let first = story.episodes.first();
    let _ = writeln!(out, "# {}", story.series_title.to_uppercase());
    let _ = writeln!(
        out,
        "Format: {} | Genre: {} | Tone: {} | Seed: {}",
        story.format.to_uppercase(),
        story.genre.to_uppercase(),
        story.tone.to_uppercase(),
        story.seed
    );
    if let Some(ep) = first {
        let _ = writeln!(out, "MacGuffin: {}", ep.macguffin);
    }
    out.push_str("\n## CAST\n");
    for c in story.cast() {
        let _ = writeln!(
            out,
            "- **{}** ({}, {}) \u{2014} Status: `{}` \u{2014} Secret: {}",
            c.name, c.archetype, c.faction, c.status, c.secret
        );
    }
    for ep in &story.episodes {
        let _ = write!(out, "\n---\n## {}\n", ep.title.to_uppercase());
        let _ = writeln!(out, "*{}*", ep.summary);
        for b in &ep.beats {
            write_shot(&mut out, ep, b);
        }
    }
    out
}

fn write_shot(out: &mut String, ep: &Episode, b: &ShotBeat) {
    let speaker = ep
        .character(b.speaker_id)
        .map_or("UNKNOWN", |c| c.name.as_str());
    let rig = &b.camera;
    let _ = write!(
        out,
        "\n### SHOT {:02} [{}] \u{2014} {}\n",
        b.index + 1,
        b.act,
        b.location.to_uppercase()
    );
    let _ = writeln!(
        out,
        "*3D CAM: {} | {} | {} | FOV {:.0}\u{00B0} | POS {} -> {} | TENSION {:.2}*",
        rig.shot_type.label(),
        rig.camera_angle.label(),
        rig.camera_move.label(),
        rig.fov_deg,
        pos(rig.pos_start),
        pos(rig.pos_end),
        b.tension
    );
    if let Some(event) = &b.thread_event {
        let _ = writeln!(out, "- **Continuity Thread:** {event}");
    }
    if let Some(node) = &b.choice_node {
        let _ = writeln!(
            out,
            "- **Branching Choice ({}):** {}",
            node.node_id, node.prompt
        );
        for (i, opt) in node.options.iter().enumerate() {
            let mark = if i == node.chosen_index {
                " [CHOSEN]"
            } else {
                ""
            };
            let _ = writeln!(
                out,
                "  - `{}`: {}{mark}",
                opt.stance.name().to_uppercase(),
                opt.label
            );
        }
    }
    let _ = writeln!(out, "{}", b.stage_direction);
    let _ = writeln!(
        out,
        "**{}** *(subtext: {})*",
        speaker.to_uppercase(),
        b.subtext
    );
    let _ = writeln!(out, "> {}", b.dialogue);
}

#[derive(Serialize)]
struct EpisodeData<'a> {
    title: &'a str,
    episode: u32,
    summary: &'a str,
    beats: &'a [ShotBeat],
}

#[derive(Serialize)]
struct StoryData<'a> {
    series_title: &'a str,
    seed: u64,
    format: &'a str,
    genre: &'a str,
    tone: &'a str,
    macguffin: &'a str,
    cast: &'a [super::narrative::Character],
    episodes: Vec<EpisodeData<'a>>,
}

/// Serializes the story's shots and cast to pretty JSON.
pub fn story_json(story: &Story) -> Result<String, serde_json::Error> {
    let data = StoryData {
        series_title: &story.series_title,
        seed: story.seed,
        format: &story.format,
        genre: &story.genre,
        tone: &story.tone,
        macguffin: &story.continuity.macguffin,
        cast: story.cast(),
        episodes: story
            .episodes
            .iter()
            .map(|e| EpisodeData {
                title: &e.title,
                episode: e.episode,
                summary: &e.summary,
                beats: &e.beats,
            })
            .collect(),
    };
    serde_json::to_string_pretty(&data)
}

/// Total frames the story renders to at `fps`.
pub fn total_frames(story: &Story, fps: u32) -> usize {
    story
        .episodes
        .iter()
        .map(|e| plan_frames(e, fps).len())
        .sum()
}

/// Renders every frame in order and hands each to `sink`.
pub fn for_each_frame<E>(
    story: &Story,
    quality: &RenderQuality,
    overlays: bool,
    progress: Option<&dyn Fn(usize, usize)>,
    mut sink: impl FnMut(&Frame) -> Result<(), E>,
) -> Result<usize, E> {
    let total = total_frames(story, quality.fps);
    let mut done = 0;
    for episode in &story.episodes {
        let plans = plan_frames(episode, quality.fps);
        for batch in plans.chunks(BATCH) {
            for frame in render_batch(episode, batch, quality, overlays) {
                sink(&frame)?;
                done += 1;
            }
            if let Some(report) = progress {
                report(done, total);
            }
        }
    }
    Ok(done)
}

fn ensure_parent(path: &Path) -> Result<(), ExportError> {
    match path.parent().filter(|d| !d.as_os_str().is_empty()) {
        Some(dir) => fs::create_dir_all(dir).map_err(io_err(dir)),
        None => Ok(()),
    }
}

fn write_gif(
    story: &Story,
    target: &Path,
    quality: &RenderQuality,
    opts: &ExportOptions<'_>,
) -> Result<usize, ExportError> {
    let file = File::create(target).map_err(io_err(target))?;
    let (w, h) = (quality.width as u16, quality.height as u16);
    let mut encoder = gif::Encoder::new(BufWriter::new(file), w, h, &[])
        .map_err(|e| ExportError::Encode(e.to_string()))?;
    encoder
        .set_repeat(gif::Repeat::Infinite)
        .map_err(|e| ExportError::Encode(e.to_string()))?;
    let delay = ((100.0 / f64::from(quality.fps)).round() as u16).max(1);
    for_each_frame(story, quality, opts.overlays, opts.progress, |frame| {
        let mut gif_frame = gif::Frame::from_rgb_speed(w, h, frame.as_bytes(), 10);
        gif_frame.delay = delay;
        encoder
            .write_frame(&gif_frame)
            .map_err(|e| ExportError::Encode(e.to_string()))
    })
}

fn ffmpeg_available() -> bool {
    Command::new("ffmpeg")
        .arg("-version")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

fn write_mp4(
    story: &Story,
    target: &Path,
    quality: &RenderQuality,
    opts: &ExportOptions<'_>,
) -> Result<usize, ExportError> {
    let audio_path = target.with_extension("vespera_audio.wav");
    if let Some(track) = &opts.audio {
        fs::write(
            &audio_path,
            wav_bytes(track.audio, track.sample_rate, track.sampwidth),
        )
        .map_err(io_err(&audio_path))?;
    }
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
        .args(["-s", &format!("{}x{}", quality.width, quality.height)])
        .args(["-r", &quality.fps.to_string(), "-i", "-"]);
    if opts.audio.is_some() {
        command.arg("-i").arg(&audio_path);
    }
    command.args(["-c:v", "libx264", "-pix_fmt", "yuv420p"]);
    if opts.audio.is_some() {
        command.args(["-c:a", "aac", "-b:a", "192k", "-shortest"]);
    }
    command.arg(target).stdin(Stdio::piped());
    let mut child = command.spawn().map_err(io_err(target))?;
    let mut stdin = child
        .stdin
        .take()
        .ok_or_else(|| ExportError::Encode("ffmpeg stdin unavailable".into()))?;
    let streamed = for_each_frame(story, quality, opts.overlays, opts.progress, |frame| {
        stdin.write_all(frame.as_bytes())
    });
    drop(stdin);
    let status = child.wait().map_err(io_err(target))?;
    let _ = fs::remove_file(&audio_path);
    match streamed {
        Ok(count) if status.success() => Ok(count),
        Ok(_) => Err(ExportError::Encode(format!("ffmpeg exited with {status}"))),
        Err(e) => Err(ExportError::Encode(format!("ffmpeg pipe failed: {e}"))),
    }
}

fn write_sheet(
    story: &Story,
    target: &Path,
    quality: &RenderQuality,
    opts: &ExportOptions<'_>,
) -> Result<usize, ExportError> {
    let all: Vec<(usize, FramePlan)> = story
        .episodes
        .iter()
        .enumerate()
        .flat_map(|(ei, e)| {
            plan_frames(e, quality.fps)
                .into_iter()
                .map(move |p| (ei, p))
        })
        .collect();
    if all.is_empty() {
        return Err(ExportError::NoFrames);
    }
    let step = (all.len() / all.len().min(12)).max(1);
    let picks: Vec<&(usize, FramePlan)> = all.iter().step_by(step).take(12).collect();
    let cols = 3usize;
    let rows = picks.len().div_ceil(cols);
    let (fw, fh) = (quality.width, quality.height);
    let mut sheet = Frame::new(cols * fw, rows * fh);
    sheet.fill_rect(0, 0, (cols * fw) as i64, (rows * fh) as i64, [10, 11, 13]);
    for (n, (ei, plan)) in picks.iter().enumerate() {
        let episode = &story.episodes[*ei];
        let frame = render_batch(episode, std::slice::from_ref(plan), quality, opts.overlays)
            .pop()
            .ok_or(ExportError::NoFrames)?;
        let (ox, oy) = ((n % cols) * fw, (n / cols) * fh);
        for y in 0..fh {
            let src = y * fw * 3;
            let dst = ((oy + y) * sheet.width + ox) * 3;
            sheet.rgb[dst..dst + fw * 3].copy_from_slice(&frame.rgb[src..src + fw * 3]);
        }
        if let Some(report) = opts.progress {
            report(n + 1, picks.len());
        }
    }
    let image = image::RgbImage::from_raw(sheet.width as u32, sheet.height as u32, sheet.rgb)
        .ok_or_else(|| ExportError::Encode("sheet buffer size mismatch".into()))?;
    image
        .save(target)
        .map_err(|e| ExportError::Encode(e.to_string()))?;
    Ok(picks.len())
}

/// Exports `story` according to `opts`, replacing the path's extension.
pub fn export(story: &Story, opts: &ExportOptions<'_>) -> Result<ExportReport, ExportError> {
    let quality = quality_profile(opts.quality)?;
    let mut target = opts.path.with_extension(opts.format.extension());
    ensure_parent(&target)?;

    match opts.format {
        Format::Markdown => {
            fs::write(&target, screenplay(story)).map_err(io_err(&target))?;
            return Ok(ExportReport {
                path: target,
                frames: 0,
                fps: quality.fps,
                note: None,
            });
        }
        Format::Json => {
            let json = story_json(story).map_err(|e| ExportError::Encode(e.to_string()))?;
            fs::write(&target, json).map_err(io_err(&target))?;
            return Ok(ExportReport {
                path: target,
                frames: 0,
                fps: quality.fps,
                note: None,
            });
        }
        Format::Png => {
            let frames = write_sheet(story, &target, quality, opts)?;
            return Ok(ExportReport {
                path: target,
                frames,
                fps: quality.fps,
                note: None,
            });
        }
        Format::Gif | Format::Mp4 => {}
    }

    if opts.format == Format::Mp4 {
        if ffmpeg_available() {
            match write_mp4(story, &target, quality, opts) {
                Ok(frames) => {
                    return Ok(ExportReport {
                        path: target,
                        frames,
                        fps: quality.fps,
                        note: None,
                    });
                }
                Err(err) => {
                    let _ = fs::remove_file(&target);
                    target = opts.path.with_extension("gif");
                    let frames = write_gif(story, &target, quality, opts)?;
                    return Ok(ExportReport {
                        path: target,
                        frames,
                        fps: quality.fps,
                        note: Some(format!("MP4 encoding failed ({err}); wrote GIF instead")),
                    });
                }
            }
        }
        target = opts.path.with_extension("gif");
        let frames = write_gif(story, &target, quality, opts)?;
        return Ok(ExportReport {
            path: target,
            frames,
            fps: quality.fps,
            note: Some("ffmpeg not found; wrote GIF instead of MP4".into()),
        });
    }

    let frames = write_gif(story, &target, quality, opts)?;
    Ok(ExportReport {
        path: target,
        frames,
        fps: quality.fps,
        note: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cinema::story::{StoryEngine, StoryParams};

    fn story() -> Story {
        StoryEngine::new()
            .generate(
                &StoryParams {
                    format: "cutscene".into(),
                    beats: Some(6),
                    seed: 31,
                    ..StoryParams::default()
                },
                None,
            )
            .expect("story")
    }

    fn scratch(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("vespera_cinema_{}_{name}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn formats_parse_with_aliases() {
        assert_eq!("GIF".parse::<Format>().ok(), Some(Format::Gif));
        assert_eq!(".md".parse::<Format>().ok(), Some(Format::Markdown));
        assert!("avi".parse::<Format>().is_err());
    }

    #[test]
    fn screenplay_lists_cast_shots_and_forks() {
        let text = screenplay(&story());
        assert!(text.starts_with('#'));
        assert!(text.contains("## CAST"));
        assert!(text.contains("### SHOT 01"));
        assert!(text.contains("[CHOSEN]"));
        assert!(text.contains("3D CAM:"));
    }

    #[test]
    fn json_is_valid_and_complete() {
        let s = story();
        let value: serde_json::Value =
            serde_json::from_str(&story_json(&s).expect("json")).expect("valid");
        assert_eq!(
            value["episodes"][0]["beats"].as_array().map(Vec::len),
            Some(6)
        );
        assert_eq!(value["seed"], 31);
    }

    #[test]
    fn exports_every_format_to_disk() {
        let dir = scratch("all");
        let s = story();
        for (fmt, ext) in [
            (Format::Markdown, "md"),
            (Format::Json, "json"),
            (Format::Png, "png"),
            (Format::Gif, "gif"),
        ] {
            let report = export(
                &s,
                &ExportOptions {
                    path: &dir.join("out.anything"),
                    format: fmt,
                    quality: "draft",
                    overlays: true,
                    audio: None,
                    progress: None,
                },
            )
            .unwrap_or_else(|e| panic!("{ext}: {e}"));
            assert_eq!(report.path.extension().and_then(|e| e.to_str()), Some(ext));
            assert!(
                fs::metadata(&report.path)
                    .map(|m| m.len() > 100)
                    .unwrap_or(false),
                "{ext}"
            );
        }
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn gif_has_the_expected_frame_count() {
        let dir = scratch("gif");
        let s = story();
        let report = export(
            &s,
            &ExportOptions {
                path: &dir.join("clip.gif"),
                format: Format::Gif,
                quality: "draft",
                overlays: false,
                audio: None,
                progress: None,
            },
        )
        .expect("gif");
        assert_eq!(report.frames, total_frames(&s, 10));
        let mut decoder = gif::DecodeOptions::new()
            .read_info(File::open(&report.path).expect("open"))
            .expect("decode");
        let mut count = 0;
        while decoder.read_next_frame().expect("frame").is_some() {
            count += 1;
        }
        assert_eq!(count, report.frames);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn unknown_quality_is_an_error() {
        let err = export(
            &story(),
            &ExportOptions {
                path: Path::new("x.gif"),
                format: Format::Gif,
                quality: "imax",
                overlays: true,
                audio: None,
                progress: None,
            },
        );
        assert!(matches!(err, Err(ExportError::UnknownQuality(_))));
    }
}
