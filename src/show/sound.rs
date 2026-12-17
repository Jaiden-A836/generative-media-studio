//! Show audio: character voices, songs, effects, theme and underscore.

#![allow(clippy::needless_range_loop)]

use std::collections::{HashMap, HashSet};
use std::thread;

use super::ShowError;
use super::cast::Character;
use super::fx as visual_fx;
use super::script::{Beat, Emotion, Mood, Show};
use super::sfx;
use super::timeline::Timeline;
use crate::audio::mastering::{LimiterSettings, loudness_and_limit, mix_stems};
use crate::audio::phonetics::word_syllables;
use crate::audio::render::{ComposeParams, ScoreCues, render_composition};
use crate::audio::voice::{MouthKey, Speaker, Tone, sing_syllable, speak};
use crate::audio::{Instrument, Stereo};
use crate::registry::shows::{ShowMusic, shows};
use crate::rng::Rand;

/// Sample rate of all show audio.
pub const SAMPLE_RATE: u32 = 44_100;

/// A synthesized voice line with its mouth movement.
#[derive(Debug, Clone)]
pub struct Clip {
    pub audio: Vec<f64>,
    pub mouth: Vec<MouthKey>,
    pub duration: f64,
    /// Seconds of audio before the nominal start, such as a consonant.
    pub lead: f64,
}

impl Clip {
    /// Mouth `(open, round)` at `t` seconds into the clip.
    pub fn mouth_at(&self, t: f64) -> (f64, f64) {
        let keys = &self.mouth;
        let (Some(first), Some(last)) = (keys.first(), keys.last()) else {
            return (0.0, 0.0);
        };
        if t <= first.t {
            return (first.open, first.round);
        }
        if t >= last.t {
            return (0.0, 0.0);
        }
        let idx = keys.partition_point(|k| k.t <= t);
        let (a, b) = (keys[idx - 1], keys[idx]);
        let x = ((t - a.t) / (b.t - a.t).max(1e-6)).clamp(0.0, 1.0);
        (
            a.open + (b.open - a.open) * x,
            a.round + (b.round - a.round) * x,
        )
    }
}

/// Everything synthesized before the timeline is laid out.
pub struct Voiced {
    pub sr: u32,
    /// Keyed by `(scene index, beat index)`.
    pub lines: HashMap<(usize, usize), Clip>,
    pub sfx: HashMap<String, Vec<f64>>,
    pub theme: Option<Stereo>,
    pub theme_secs: f64,
}

/// Returns the speaking rate, pitch, intonation and loudness for an emotion.
fn emotion_voice(e: Emotion) -> (f64, f64, f64, f64) {
    // rate, pitch, intonation depth, loudness
    match e {
        Emotion::Excited => (1.12, 1.08, 1.4, 0.85),
        Emotion::Angry => (1.08, 0.97, 1.3, 0.9),
        Emotion::Shocked => (1.0, 1.15, 1.6, 0.85),
        Emotion::Scared => (1.1, 1.12, 1.3, 0.7),
        Emotion::Sad => (0.82, 0.93, 0.7, 0.55),
        Emotion::Sleepy => (0.75, 0.9, 0.5, 0.5),
        Emotion::Deadpan => (0.92, 0.98, 0.35, 0.6),
        Emotion::Smug => (0.92, 1.0, 1.1, 0.7),
        Emotion::Happy | Emotion::Proud => (1.0, 1.04, 1.2, 0.75),
        Emotion::Worried => (1.05, 1.05, 1.1, 0.65),
        Emotion::Confused => (0.95, 1.03, 1.3, 0.65),
        Emotion::Embarrassed => (0.9, 1.05, 0.9, 0.6),
        Emotion::Neutral => (1.0, 1.0, 1.0, 0.7),
    }
}

/// The voice of a character while feeling `emotion`.
pub fn speaker_for(ch: &Character, emotion: Emotion) -> Speaker {
    let v = &ch.voice;
    let (rate, pitch, inton, _) = emotion_voice(emotion);
    Speaker {
        base_hz: v.base_hz * pitch,
        formant_scale: v.formant_scale,
        breath: v.breath,
        vibrato: 0.3,
        jitter: v.jitter,
        rate: v.rate * rate,
        intonation: v.intonation * inton,
        nasal: v.nasal,
        robot: v.robot,
        brightness: v.brightness,
    }
}

/// Scales audio so its peak reaches a target level.
fn normalize(audio: &mut [f64], peak: f64) {
    let max = audio.iter().fold(0.0_f64, |a, s| a.max(s.abs())).max(1e-9);
    audio.iter_mut().for_each(|s| *s *= peak / max);
}

/// Turns the loudness of audio into mouth opening keys.
fn envelope_mouth(audio: &[f64], sr: u32) -> Vec<MouthKey> {
    let hop = (f64::from(sr) / 25.0) as usize;
    let peak = audio.iter().fold(0.0_f64, |a, s| a.max(s.abs())).max(1e-9);
    let mut keys: Vec<MouthKey> = audio
        .chunks(hop)
        .enumerate()
        .map(|(i, chunk)| {
            let rms = (chunk.iter().map(|s| s * s).sum::<f64>() / chunk.len() as f64).sqrt();
            MouthKey {
                t: i as f64 / 25.0,
                open: (rms / peak * 2.2).clamp(0.0, 1.0),
                round: 0.25,
            }
        })
        .collect();
    keys.push(MouthKey {
        t: audio.len() as f64 / f64::from(sr),
        open: 0.0,
        round: 0.0,
    });
    keys
}

/// Sings one line of a song on a pentatonic melody. `index` of `total` lines
/// decides how the phrase moves and where it comes to rest.
#[allow(clippy::too_many_arguments)]
pub fn sing_line(
    text: &str,
    index: usize,
    total: usize,
    key_midi: f64,
    bpm: f64,
    voices: &[Speaker],
    sr: u32,
    rng: &mut Rand,
) -> Clip {
    const SCALE: [f64; 8] = [0.0, 2.0, 4.0, 7.0, 9.0, 12.0, 14.0, 16.0];
    let beat = 60.0 / bpm;
    let syllables: Vec<_> = text
        .split_whitespace()
        .flat_map(|w| word_syllables(w.trim_matches(|c: char| !c.is_alphanumeric() && c != '\'')))
        .collect();
    let n = syllables.len().max(1);
    let mut degree: i32 = [2, 3, 4, 2][index % 4];
    let mut out: Vec<f64> = Vec::new();
    let mut t = 0.0;
    let lead_in = 0.12;
    for (i, syl) in syllables.iter().enumerate() {
        let last = i + 1 == n;
        let step = *rng.pick(&[-1, 0, 1, 1, -2, 2]);
        degree = (degree + step).clamp(0, 6);
        if last {
            degree = match (index + 1 == total, index % 2) {
                (true, _) => 0,
                (false, 0) => 4,
                (false, _) => 2,
            };
        }
        let dur = if last { beat * 1.4 } else { beat * 0.5 };
        let hz = 440.0 * 2f64.powf((key_midi + SCALE[degree as usize] - 69.0) / 12.0);
        for (vi, voice) in voices.iter().enumerate() {
            let detune = 1.0 + (vi as f64 - 0.5) * 0.007;
            let sung = sing_syllable(
                syl,
                Tone {
                    hz: hz * detune,
                    dur,
                    vel: 0.9,
                },
                None,
                voice,
                sr,
                rng,
            );
            let start = ((lead_in + t - sung.lead).max(0.0) * f64::from(sr)) as usize;
            if out.len() < start + sung.audio.len() {
                out.resize(start + sung.audio.len(), 0.0);
            }
            for (k, s) in sung.audio.iter().enumerate() {
                out[start + k] += s / voices.len() as f64;
            }
        }
        t += dur;
    }
    out.resize(
        out.len()
            .max(((t + lead_in + 0.1) * f64::from(sr)) as usize),
        0.0,
    );
    normalize(&mut out, 0.7);
    let duration = out.len() as f64 / f64::from(sr);
    Clip {
        mouth: envelope_mouth(&out, sr),
        audio: out,
        duration,
        lead: 0.0,
    }
}

/// Builds the singing voices used for songs in a style.
fn song_voices(show: &Show) -> Vec<Speaker> {
    let kids = show.format == "tiny_friends";
    let (a, b) = if kids { (300.0, 262.0) } else { (196.0, 130.0) };
    [a, b]
        .iter()
        .map(|hz| Speaker {
            base_hz: *hz,
            formant_scale: if kids { 1.3 } else { 1.05 },
            breath: 0.06,
            vibrato: 0.35,
            jitter: 0.006,
            rate: 1.0,
            intonation: 2.0,
            nasal: 0.05,
            robot: false,
            brightness: 0.55,
        })
        .collect()
}

/// A voice line to synthesize.
struct Job {
    key: (usize, usize),
    text: String,
    kind: JobKind,
    seed: u64,
}

/// Whether a line is spoken or sung.
enum JobKind {
    Speech(Speaker, f64),
    Song {
        index: usize,
        total: usize,
        key: f64,
        bpm: f64,
    },
}

/// Synthesizes one voice line.
fn run_job(job: &Job, voices: &[Speaker], sr: u32) -> Clip {
    let mut rng = Rand::new(job.seed);
    match &job.kind {
        JobKind::Speech(speaker, loudness) => {
            let spoken = speak(&job.text, speaker, sr, &mut rng);
            let mut audio = spoken.audio;
            normalize(&mut audio, *loudness);
            Clip {
                audio,
                mouth: spoken.mouth,
                duration: spoken.duration,
                lead: 0.0,
            }
        }
        JobKind::Song {
            index,
            total,
            key,
            bpm,
        } => sing_line(&job.text, *index, *total, *key, *bpm, voices, sr, &mut rng),
    }
}

/// Returns the music settings of a show.
fn music_for(show: &Show) -> Result<&'static ShowMusic, ShowError> {
    shows()
        .formats
        .get(&show.format)
        .map(|f| &f.music)
        .ok_or_else(|| ShowError::Audio(format!("no music settings for {}", show.format)))
}

/// Renders background music for a show.
fn compose(
    show: &Show,
    feeling: &str,
    secs: f64,
    instruments: Vec<Instrument>,
    cues: ScoreCues,
    seed: u64,
) -> Result<Stereo, ShowError> {
    let music = music_for(show)?;
    let params = ComposeParams {
        feeling: feeling.to_string(),
        theme: music.theme.clone(),
        region: music.region.clone(),
        duration_sec: secs.max(2.0),
        bpm: Some(music.bpm),
        quality: "standard".into(),
        instruments: Some(instruments),
        seed,
        full_random: false,
        cues,
    };
    let rendered = render_composition(&params).map_err(|e| ShowError::Audio(e.to_string()))?;
    Ok(mix_stems(&rendered.stems, &HashSet::new(), 1.0))
}

/// Name of the sound that goes with a visual effect.
pub fn fx_sound(kind: &str) -> Option<&'static str> {
    match kind {
        "portal" => Some("portal"),
        "explosion" => Some("boom"),
        "sparkle" => Some("sparkle"),
        "stars" => Some("boing"),
        "confetti" => Some("magic"),
        _ => None,
    }
}

/// Synthesizes every voice line, effect and the theme tune.
pub fn prepare(show: &Show, with_theme: bool) -> Result<Voiced, ShowError> {
    let sr = SAMPLE_RATE;
    let music = music_for(show)?;
    let voices = song_voices(show);
    let mut jobs: Vec<Job> = Vec::new();
    let mut sfx_names: HashSet<String> = HashSet::new();
    for (si, scene) in show.episode.scenes.iter().enumerate() {
        let songs: Vec<usize> = scene
            .beats
            .iter()
            .enumerate()
            .filter(|(_, b)| matches!(b, Beat::Line { sung: true, .. }))
            .map(|(i, _)| i)
            .collect();
        for (bi, beat) in scene.beats.iter().enumerate() {
            match beat {
                Beat::Line {
                    who,
                    text,
                    emotion,
                    sung,
                } => {
                    let seed = show.seed ^ ((si as u64) << 24) ^ ((bi as u64) << 8) ^ 0x51;
                    if *sung {
                        let index = songs.iter().position(|b| *b == bi).unwrap_or(0);
                        jobs.push(Job {
                            key: (si, bi),
                            text: text.clone(),
                            kind: JobKind::Song {
                                index,
                                total: songs.len(),
                                key: if show.format == "tiny_friends" {
                                    72.0
                                } else {
                                    62.0
                                },
                                bpm: music.bpm.min(112.0),
                            },
                            seed,
                        });
                    } else if let Some(w) = who {
                        let ch = &show.episode.cast[*w];
                        jobs.push(Job {
                            key: (si, bi),
                            text: text.clone(),
                            kind: JobKind::Speech(
                                speaker_for(ch, *emotion),
                                emotion_voice(*emotion).3,
                            ),
                            seed,
                        });
                    }
                }
                Beat::Sfx { name } => {
                    sfx_names.insert(name.clone());
                }
                Beat::Fx { name } => {
                    if let Some(s) = fx_sound(name) {
                        sfx_names.insert(s.to_string());
                    }
                }
                _ => {}
            }
        }
    }

    let workers = thread::available_parallelism()
        .map_or(4, usize::from)
        .min(8);
    let chunk = jobs.len().div_ceil(workers).max(1);
    let mut lines = HashMap::new();
    thread::scope(|scope| {
        let handles: Vec<_> = jobs
            .chunks(chunk)
            .map(|batch| {
                let voices = &voices;
                scope.spawn(move || {
                    batch
                        .iter()
                        .map(|j| (j.key, run_job(j, voices, sr)))
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        for handle in handles {
            if let Ok(done) = handle.join() {
                lines.extend(done);
            }
        }
    });
    if lines.len() != jobs.len() {
        return Err(ShowError::Audio("voice synthesis failed".into()));
    }

    let mut effects = HashMap::new();
    for name in sfx_names {
        let mut rng = Rand::new(show.seed ^ name.len() as u64 ^ 0xfe);
        effects.insert(name.clone(), sfx::render(&name, sr, &mut rng));
    }

    let (theme, theme_secs) = if with_theme {
        let secs = if matches!(show.length, super::script::Length::Short) {
            8.0
        } else {
            11.0
        };
        (Some(theme_tune(show, music, secs, &voices)?), secs)
    } else {
        (None, 0.0)
    };
    Ok(Voiced {
        sr,
        lines,
        sfx: effects,
        theme,
        theme_secs,
    })
}

/// Builds the theme tune, with sung lyrics for styles that have them.
fn theme_tune(
    show: &Show,
    music: &ShowMusic,
    secs: f64,
    voices: &[Speaker],
) -> Result<Stereo, ShowError> {
    let mut bed = compose(
        show,
        &music.title_feeling,
        secs + 1.0,
        vec![
            Instrument::Drums,
            Instrument::Bass,
            Instrument::Synths,
            Instrument::Lead,
        ],
        ScoreCues::default(),
        show.seed ^ 0x7e3e,
    )?;
    bed.left.truncate((secs * f64::from(SAMPLE_RATE)) as usize);
    bed.right.truncate((secs * f64::from(SAMPLE_RATE)) as usize);
    let fade = (0.8 * f64::from(SAMPLE_RATE)) as usize;
    let len = bed.len();
    for i in 0..fade.min(len) {
        let g = (fade - i) as f32 / fade as f32;
        bed.left[len - 1 - i] *= 1.0 - g * 0.0 - (1.0 - (i as f32 / fade as f32));
        bed.right[len - 1 - i] *= 1.0 - g * 0.0 - (1.0 - (i as f32 / fade as f32));
    }
    if music.sung_theme {
        let fmt = shows()
            .formats
            .get(&show.format)
            .ok_or_else(|| ShowError::Audio("unknown format".into()))?;
        let mut rng = Rand::new(show.seed ^ 0x501);
        let beat = 60.0 / music.bpm.min(112.0);
        let mut at = 1.2;
        let total = fmt.theme_song.len();
        for (i, line) in fmt.theme_song.iter().enumerate() {
            let clip = sing_line(
                line,
                i,
                total,
                62.0,
                music.bpm.min(112.0),
                voices,
                SAMPLE_RATE,
                &mut rng,
            );
            if at + clip.duration > secs {
                break;
            }
            add_mono(&mut bed, &clip.audio, at, 0.0, 0.55);
            at += clip.duration + beat * 0.25;
        }
    }
    Ok(bed)
}

/// Adds mono audio into a stereo buffer at a time, pan and gain.
fn add_mono(dst: &mut Stereo, audio: &[f64], at: f64, pan: f64, gain: f64) {
    let start = (at.max(0.0) * f64::from(SAMPLE_RATE)) as usize;
    let (gl, gr) = (
        gain * (1.0 - pan.max(0.0) * 0.6),
        gain * (1.0 + pan.min(0.0) * 0.6),
    );
    for (i, s) in audio.iter().enumerate() {
        let k = start + i;
        if k >= dst.len() {
            break;
        }
        dst.left[k] += (*s * gl) as f32;
        dst.right[k] += (*s * gr) as f32;
    }
}

/// Mixes dialogue, effects, music and the theme over the whole timeline.
pub fn mix(show: &Show, voiced: &Voiced, timeline: &Timeline) -> Result<Stereo, ShowError> {
    let sr = f64::from(voiced.sr);
    let total = ((timeline.duration + 0.5) * sr) as usize;
    let music = music_for(show)?;
    let mut master = Stereo::silent(total);

    let mut cues = ScoreCues::default();
    for scene in &timeline.scenes {
        let level = scene.mood.intensity();
        cues.intensity.push((scene.start, level));
        cues.intensity.push((scene.end, level));
        if matches!(scene.mood, Mood::Tense | Mood::Triumph) {
            cues.accents.push(scene.start);
        }
    }
    let under = compose(
        show,
        &music.feeling,
        timeline.duration,
        vec![
            Instrument::Bass,
            Instrument::Synths,
            Instrument::Beats,
            Instrument::Lead,
        ],
        cues,
        show.seed ^ 0x3b3b,
    )?;

    let mut duck = vec![1.0_f32; total];
    for scene in &timeline.scenes {
        for clip in &scene.clips {
            let a = ((clip.start - 0.1).max(0.0) * sr) as usize;
            let b = (((clip.start + clip.dur) + 0.2) * sr) as usize;
            for d in duck.iter_mut().take(b.min(total)).skip(a) {
                *d = 0.38;
            }
        }
    }
    let smooth = (0.12 * sr) as usize;
    let mut acc = 1.0_f32;
    let k = 1.0 / smooth.max(1) as f32;
    for d in &mut duck {
        acc += (*d - acc) * k;
        *d = acc;
    }
    let (start, end) = timeline
        .opening
        .map_or((0, 0), |(a, b)| ((a * sr) as usize, (b * sr) as usize));
    let gain = (music.gain * 0.55) as f32;
    for i in 0..total.min(under.len()) {
        if i >= start && i < end {
            continue;
        }
        master.left[i] += under.left[i] * duck[i] * gain;
        master.right[i] += under.right[i] * duck[i] * gain;
    }

    if let (Some(theme), Some((a, _))) = (&voiced.theme, timeline.opening) {
        let at = (a * sr) as usize;
        for i in 0..theme.len() {
            if at + i >= total {
                break;
            }
            master.left[at + i] += theme.left[i] * 0.8;
            master.right[at + i] += theme.right[i] * 0.8;
        }
    }

    for scene in &timeline.scenes {
        for clip in &scene.clips {
            let Some(audio) = voiced.lines.get(&(scene.index, clip.beat)) else {
                continue;
            };
            let pan = clip.who.map_or(0.0, |w| {
                scene
                    .x_of(w, clip.start)
                    .map_or(0.0, |x| (x - 800.0) / 800.0 * 0.5)
            });
            let gain = if clip.sung { 0.8 } else { 1.0 };
            add_mono(
                &mut master,
                &audio.audio,
                clip.start - audio.lead,
                pan,
                gain,
            );
        }
        for (at, name) in &scene.sfx {
            if let Some(audio) = voiced.sfx.get(name) {
                add_mono(&mut master, audio, *at, 0.0, 0.55);
            }
        }
        for fx in &scene.fx {
            if let Some(audio) = visual_fx_sound(voiced, &fx.kind) {
                add_mono(&mut master, audio, fx.start, 0.0, 0.5);
            }
        }
    }

    loudness_and_limit(
        &mut master,
        LimiterSettings {
            sample_rate: voiced.sr,
            target_rms: 0.16,
            ..LimiterSettings::default()
        },
    );
    Ok(master)
}

/// Returns the sound that goes with a visual effect, if it was made.
fn visual_fx_sound<'a>(voiced: &'a Voiced, kind: &str) -> Option<&'a Vec<f64>> {
    fx_sound(kind).and_then(|name| voiced.sfx.get(name))
}

/// Length of the visual effect `kind`, re-exported for the timeline.
pub fn fx_duration(kind: &str) -> f64 {
    visual_fx::duration(kind)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Checks that sung lines have pitch and mouth movement.
    #[test]
    fn sung_lines_have_pitch_and_mouth_movement() {
        let voices = song_voices(
            &crate::show::script::generate(&crate::show::script::ShowParams::default())
                .expect("show"),
        );
        let mut rng = Rand::new(2);
        let clip = sing_line(
            "count them one by one",
            0,
            4,
            62.0,
            96.0,
            &voices,
            22_050,
            &mut rng,
        );
        assert!(
            clip.duration > 1.5 && clip.duration < 6.0,
            "{}",
            clip.duration
        );
        assert!(clip.mouth.iter().any(|k| k.open > 0.5));
        assert!(clip.audio.iter().any(|s| s.abs() > 0.5));
    }

    /// Checks that emotion changes how a line is spoken.
    #[test]
    fn emotions_change_how_a_line_is_spoken() {
        let show = crate::show::script::generate(&crate::show::script::ShowParams::default())
            .expect("show");
        let ch = &show.episode.cast[0];
        let line = |e| {
            let mut rng = Rand::new(1);
            speak(
                "this is a test of the voice",
                &speaker_for(ch, e),
                22_050,
                &mut rng,
            )
            .duration
        };
        assert!(line(Emotion::Sleepy) > line(Emotion::Excited) * 1.3);
    }
}
