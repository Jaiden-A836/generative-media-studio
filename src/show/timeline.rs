//! Timing and staging: when every line is spoken, where everyone stands,
//! which way they face and where the camera points.

use super::draw::noise;
use super::fx as visual_fx;
use super::script::{Beat, Emotion, Length, Mood, Show};
use super::sound::{Voiced, fx_sound};
use crate::rng::Rand;

/// Seconds a character takes to walk on or off stage.
const WALK_SECS: f64 = 0.9;

/// A spoken or sung line on the timeline.
#[derive(Debug, Clone)]
pub struct TimedClip {
    pub beat: usize,
    pub who: Option<usize>,
    pub text: String,
    pub emotion: Emotion,
    pub sung: bool,
    pub start: f64,
    pub dur: f64,
}

/// A visual effect on the timeline.
#[derive(Debug, Clone)]
pub struct TimedFx {
    pub kind: String,
    pub start: f64,
    pub dur: f64,
}

/// Movement of a character along the stage.
#[derive(Debug, Clone, Copy)]
pub struct Walk {
    pub t0: f64,
    pub t1: f64,
    pub x0: f64,
    pub x1: f64,
}

/// Where one character is over the length of a scene.
#[derive(Debug, Clone)]
pub struct Track {
    pub who: usize,
    pub slot: f64,
    pub depth: usize,
    pub present_from: f64,
    pub present_until: f64,
    pub walks: Vec<Walk>,
}

impl Track {
    /// Returns where a character stands at a time and whether they are walking.
    fn x_at(&self, t: f64) -> (f64, bool) {
        let mut x = if self
            .walks
            .first()
            .is_some_and(|w| w.x0 < 0.0 || w.x0 > 1600.0)
            && t < self.present_from + 1e-9
        {
            self.walks[0].x0
        } else {
            self.slot
        };
        for w in &self.walks {
            if t >= w.t0 && t <= w.t1 {
                let u = ((t - w.t0) / (w.t1 - w.t0)).clamp(0.0, 1.0);
                let ease = u * u * (3.0 - 2.0 * u);
                return (w.x0 + (w.x1 - w.x0) * ease, true);
            }
            if t > w.t1 {
                x = w.x1;
            }
        }
        (x, false)
    }
}

/// What the camera frames.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShotKind {
    Wide,
    Medium(usize),
    Close(usize),
    Two(usize, usize),
}

/// A camera setup for a stretch of time.
#[derive(Debug, Clone, Copy)]
pub struct Shot {
    pub start: f64,
    pub end: f64,
    pub kind: ShotKind,
}

/// One scene placed in time.
#[derive(Debug, Clone)]
pub struct TimedScene {
    pub index: usize,
    pub start: f64,
    pub end: f64,
    pub set: String,
    pub mood: Mood,
    pub cast: Vec<usize>,
    pub clips: Vec<TimedClip>,
    pub fx: Vec<TimedFx>,
    pub sfx: Vec<(f64, String)>,
    pub tracks: Vec<Track>,
    pub shots: Vec<Shot>,
    pub caption: Option<(f64, f64, String)>,
    pub song: bool,
}

impl TimedScene {
    /// Stage x position of a character at `t`.
    pub fn x_of(&self, who: usize, t: f64) -> Option<f64> {
        self.tracks
            .iter()
            .find(|tr| tr.who == who)
            .map(|tr| tr.x_at(t).0)
    }
}

/// The whole production laid out in time.
#[derive(Debug, Clone)]
pub struct Timeline {
    pub duration: f64,
    pub opening: Option<(f64, f64)>,
    pub ending: Option<(f64, f64)>,
    pub scenes: Vec<TimedScene>,
}

/// Camera position.
#[derive(Debug, Clone, Copy)]
pub struct Camera {
    pub cx: f64,
    pub cy: f64,
    pub zoom: f64,
}

/// One character in one frame.
#[derive(Debug, Clone, Copy)]
pub struct CharState {
    pub who: usize,
    pub x: f64,
    pub ground: f64,
    pub scale: f64,
    pub facing: f64,
    pub emotion: Emotion,
    pub mouth: (f64, f64),
    pub walk: Option<f64>,
    pub talk: f64,
    pub blink: bool,
    pub look: f64,
}

/// Everything needed to draw a frame inside a scene.
#[derive(Debug, Clone)]
pub struct SceneState {
    pub set: String,
    pub chars: Vec<CharState>,
    /// Effect name, progress 0 to 1 and age in seconds.
    pub fx: Vec<(String, f64, f64)>,
    pub camera: Camera,
    pub subtitle: Option<(Option<usize>, String)>,
    pub caption: Option<String>,
    pub local_t: f64,
    pub song: bool,
}

/// What is on screen at an instant.
#[derive(Debug, Clone)]
pub enum Moment {
    Opening { progress: f64, t: f64 },
    Scene(SceneState),
    Ending { progress: f64, t: f64 },
}

/// Returns the standing positions for a number of characters.
fn slots(n: usize) -> Vec<f64> {
    match n {
        0 => vec![],
        1 => vec![800.0],
        2 => vec![560.0, 1040.0],
        3 => vec![400.0, 800.0, 1200.0],
        4 => vec![310.0, 640.0, 960.0, 1290.0],
        5 => vec![260.0, 530.0, 800.0, 1070.0, 1340.0],
        _ => (0..n)
            .map(|i| 230.0 + 1140.0 * i as f64 / (n - 1) as f64)
            .collect(),
    }
}

/// Chooses camera shots for a scene from its lines.
fn plan_shots(
    scene_idx: usize,
    show: &Show,
    clips: &[TimedClip],
    start: f64,
    end: f64,
    cast: &[usize],
) -> Vec<Shot> {
    let mut rng = Rand::new(show.seed ^ (scene_idx as u64 * 7919) ^ 0xca3e);
    let mut shots: Vec<Shot> = Vec::new();
    let first_line = clips.first().map_or(end, |c| c.start);
    let push = |start: f64, end: f64, kind: ShotKind, shots: &mut Vec<Shot>| {
        if end - start < 0.05 {
            return;
        }
        if let Some(last) = shots.last_mut()
            && last.kind == kind
        {
            last.end = end;
            return;
        }
        shots.push(Shot { start, end, kind });
    };
    push(
        start,
        (first_line + 0.4).min(end),
        ShotKind::Wide,
        &mut shots,
    );
    for (i, clip) in clips.iter().enumerate() {
        let next_start = clips.get(i + 1).map_or(end, |n| n.start);
        let from = if i == 0 {
            (first_line + 0.4).min(next_start)
        } else {
            clip.start
        };
        let to = next_start;
        let Some(speaker) = clip.who.filter(|w| cast.contains(w)) else {
            push(from, to, ShotKind::Wide, &mut shots);
            continue;
        };
        let other = cast.iter().copied().find(|c| *c != speaker);
        let last = i + 1 == clips.len();
        let kind = if clip.sung {
            ShotKind::Wide
        } else if last || clip.emotion.energy() >= 0.95 && rng.chance(0.6) {
            ShotKind::Close(speaker)
        } else if cast.len() >= 3 && rng.chance(0.25) {
            ShotKind::Wide
        } else if let Some(o) = other.filter(|_| rng.chance(0.35)) {
            ShotKind::Two(speaker, o)
        } else {
            ShotKind::Medium(speaker)
        };
        push(from, to, kind, &mut shots);
    }
    if shots.is_empty() {
        shots.push(Shot {
            start,
            end,
            kind: ShotKind::Wide,
        });
    }
    if let Some(last) = shots.last_mut() {
        last.end = end;
    }
    shots
}

/// Lays the script out in time using the synthesized line lengths.
pub fn build(show: &Show, voiced: &Voiced) -> Timeline {
    let mut t = 0.0;
    let mut opening = None;
    let with_cards = show.length != Length::Scene;
    if with_cards {
        let d = voiced.theme_secs.max(5.0);
        opening = Some((0.0, d));
        t = d;
    }
    let mut scenes = Vec::new();
    for (si, scene) in show.episode.scenes.iter().enumerate() {
        let start = t;
        t += 0.25;
        let mut clips = Vec::new();
        let mut fx = Vec::new();
        let mut sfx_events = Vec::new();
        let mut caption = None;
        let mut enters: Vec<(usize, f64, bool)> = Vec::new();
        let mut exits: Vec<(usize, f64, bool)> = Vec::new();
        let visible: Vec<usize> = scene
            .cast
            .iter()
            .copied()
            .filter(|w| show.episode.cast.get(*w).is_some_and(|c| !c.offscreen))
            .collect();
        let new_place = si == 0 || show.episode.scenes[si - 1].set != scene.set;
        if new_place && visible.len() > 1 {
            let mut rng = Rand::new(show.seed ^ (si as u64 * 104_729) ^ 0xe47e);
            let walkers: Vec<usize> = visible
                .iter()
                .copied()
                .filter(|_| rng.chance(0.7))
                .collect();
            let from_left = rng.chance(0.5);
            for (k, who) in walkers.iter().enumerate() {
                enters.push((*who, t + k as f64 * 0.3, from_left));
            }
            if !walkers.is_empty() {
                t += WALK_SECS + (walkers.len() - 1) as f64 * 0.3;
            }
        }
        for (bi, beat) in scene.beats.iter().enumerate() {
            match beat {
                Beat::Line {
                    who,
                    text,
                    emotion,
                    sung,
                } => {
                    let dur = voiced.lines.get(&(si, bi)).map_or(1.0, |c| c.duration);
                    let begin = t + 0.08;
                    clips.push(TimedClip {
                        beat: bi,
                        who: *who,
                        text: text.clone(),
                        emotion: *emotion,
                        sung: *sung,
                        start: begin,
                        dur,
                    });
                    let gap = if *sung {
                        0.3
                    } else {
                        0.14 + 0.12 * (1.0 - emotion.energy())
                    };
                    t = begin + dur + gap;
                }
                Beat::Sfx { name } => {
                    let len = voiced
                        .sfx
                        .get(name)
                        .map_or(0.4, |a| a.len() as f64 / f64::from(voiced.sr));
                    sfx_events.push((t, name.clone()));
                    t += (len * 0.6).min(0.5);
                }
                Beat::Fx { name } => {
                    fx.push(TimedFx {
                        kind: name.clone(),
                        start: t,
                        dur: visual_fx::duration(name),
                    });
                    if fx_sound(name).is_some() {
                        t += 0.25;
                    }
                }
                Beat::Enter { who, from_left } => {
                    enters.push((*who, t, *from_left));
                    t += WALK_SECS;
                }
                Beat::Exit { who, to_left } => {
                    exits.push((*who, t, *to_left));
                    t += WALK_SECS;
                }
                Beat::Pause { secs } => t += secs,
                Beat::Caption { text } => {
                    caption = Some((t, t + 2.6, text.clone()));
                    t += 1.5;
                }
            }
        }
        t += if scene.mood == Mood::Triumph {
            0.8
        } else {
            0.5
        };
        let end = t;

        let mut everyone: Vec<usize> = visible.clone();
        for (who, _, _) in &enters {
            if !everyone.contains(who) {
                everyone.push(*who);
            }
        }
        everyone.sort_unstable();
        let positions = slots(everyone.len());
        let tracks: Vec<Track> = everyone
            .iter()
            .enumerate()
            .map(|(i, who)| {
                let slot = positions[i];
                let mut walks = Vec::new();
                let mut present_from = start;
                let mut present_until = f64::MAX;
                if let Some((_, at, left)) = enters.iter().find(|e| e.0 == *who) {
                    let from = if *left { -220.0 } else { 1820.0 };
                    walks.push(Walk {
                        t0: *at,
                        t1: at + WALK_SECS,
                        x0: from,
                        x1: slot,
                    });
                    present_from = *at;
                }
                if let Some((_, at, left)) = exits.iter().find(|e| e.0 == *who) {
                    let to = if *left { -220.0 } else { 1820.0 };
                    walks.push(Walk {
                        t0: *at,
                        t1: at + WALK_SECS,
                        x0: slot,
                        x1: to,
                    });
                    present_until = at + WALK_SECS;
                }
                Track {
                    who: *who,
                    slot,
                    depth: i % 2,
                    present_from,
                    present_until,
                    walks,
                }
            })
            .collect();
        let shots = plan_shots(si, show, &clips, start, end, &visible);
        scenes.push(TimedScene {
            index: si,
            start,
            end,
            set: scene.set.clone(),
            mood: scene.mood,
            cast: visible.clone(),
            song: clips.iter().any(|c| c.sung),
            clips,
            fx,
            sfx: sfx_events,
            tracks,
            shots,
            caption,
        });
    }
    let mut ending = None;
    if with_cards {
        let d = if show.length == Length::Short {
            3.2
        } else {
            4.5
        };
        ending = Some((t, t + d));
        t += d;
    }
    Timeline {
        duration: t,
        opening,
        ending,
        scenes,
    }
}

/// Returns how a listener reacts to a speaker's emotion.
fn reaction(e: Emotion) -> Emotion {
    match e {
        Emotion::Angry => Emotion::Scared,
        Emotion::Excited | Emotion::Proud => Emotion::Happy,
        Emotion::Sad => Emotion::Worried,
        Emotion::Smug => Emotion::Confused,
        Emotion::Shocked | Emotion::Scared => Emotion::Shocked,
        Emotion::Deadpan => Emotion::Deadpan,
        Emotion::Happy => Emotion::Happy,
        _ => Emotion::Neutral,
    }
}

/// Keeps the camera view inside the stage.
fn clamp_camera(cx: f64, cy: f64, zoom: f64) -> Camera {
    let (hx, hy) = (800.0 / zoom, 450.0 / zoom);
    Camera {
        cx: cx.clamp(hx, 1600.0 - hx),
        cy: cy.clamp(hy, 900.0 - hy),
        zoom,
    }
}

impl Timeline {
    /// What the picture shows at time `t`.
    pub fn at(&self, show: &Show, voiced: &Voiced, t: f64) -> Moment {
        if let Some((a, b)) = self.opening
            && t < b
        {
            return Moment::Opening {
                progress: ((t - a) / (b - a)).clamp(0.0, 1.0),
                t,
            };
        }
        if let Some((a, b)) = self.ending
            && t >= a
        {
            return Moment::Ending {
                progress: ((t - a) / (b - a)).clamp(0.0, 1.0),
                t: t - a,
            };
        }
        let scene = self
            .scenes
            .iter()
            .rev()
            .find(|s| t >= s.start)
            .or_else(|| self.scenes.first());
        match scene {
            Some(s) => Moment::Scene(self.scene_state(show, voiced, s, t.clamp(s.start, s.end))),
            None => Moment::Ending {
                progress: 1.0,
                t: 0.0,
            },
        }
    }

    /// Works out everyone's position, expression and the camera at a time in a scene.
    fn scene_state(&self, show: &Show, voiced: &Voiced, s: &TimedScene, t: f64) -> SceneState {
        let active = s
            .clips
            .iter()
            .find(|c| t >= c.start && t < c.start + c.dur + 0.3);
        let last_done = s.clips.iter().rev().find(|c| c.start + c.dur <= t);
        let prev_speaker = |c: &TimedClip| -> Option<usize> {
            s.clips
                .iter()
                .take_while(|o| o.start < c.start)
                .filter_map(|o| o.who)
                .last()
        };
        let mut chars = Vec::new();
        let positions: Vec<(usize, f64, bool)> = s
            .tracks
            .iter()
            .filter(|tr| t >= tr.present_from - 1e-9 && t <= tr.present_until)
            .map(|tr| {
                let (x, walking) = tr.x_at(t);
                (tr.who, x, walking)
            })
            .collect();
        let speaker_x = active
            .and_then(|c| c.who)
            .and_then(|w| positions.iter().find(|p| p.0 == w))
            .map(|p| p.1);
        for tr in s
            .tracks
            .iter()
            .filter(|tr| t >= tr.present_from - 1e-9 && t <= tr.present_until)
        {
            let (x, walking) = tr.x_at(t);
            let is_speaker = active.is_some_and(|c| c.who == Some(tr.who) || c.sung);
            let others = positions.iter().filter(|p| p.0 != tr.who);
            let target = if let (Some(sx), false) =
                (speaker_x, active.is_some_and(|c| c.who == Some(tr.who)))
            {
                sx
            } else if let Some(prev) = active
                .and_then(prev_speaker)
                .and_then(|w| positions.iter().find(|p| p.0 == w))
            {
                prev.1
            } else {
                others
                    .map(|p| p.1)
                    .min_by(|a, b| (a - x).abs().total_cmp(&(b - x).abs()))
                    .unwrap_or(800.0)
            };
            let moving_dir = tr
                .walks
                .iter()
                .find(|w| t >= w.t0 && t <= w.t1)
                .map(|w| (w.x1 - w.x0).signum());
            let facing = moving_dir.unwrap_or(if (target - x).abs() < 4.0 {
                1.0
            } else {
                (target - x).signum()
            });
            let mut emotion = Emotion::Neutral;
            let mut mouth = (0.0, 0.0);
            let mut talk = 0.0;
            if let Some(c) = active {
                if c.sung {
                    emotion = Emotion::Happy;
                    talk = 0.6;
                    if let Some(clip) = voiced.lines.get(&(s.index, c.beat)) {
                        mouth = clip.mouth_at(t - c.start);
                    }
                } else if c.who == Some(tr.who) {
                    emotion = c.emotion;
                    talk = 0.4 + 0.6 * c.emotion.energy();
                    if let Some(clip) = voiced.lines.get(&(s.index, c.beat)) {
                        mouth = clip.mouth_at(t - c.start);
                    }
                } else {
                    emotion = reaction(c.emotion);
                }
            } else if let Some(c) =
                last_done.filter(|c| c.who == Some(tr.who) && t - (c.start + c.dur) < 1.0)
            {
                emotion = c.emotion;
            }
            let id = tr.who as f64;
            let period = 3.1 + id * 0.37;
            let blink = (t + id * 0.9).rem_euclid(period) < 0.13;
            let stagger = tr.depth as f64;
            chars.push(CharState {
                who: tr.who,
                x,
                ground: 770.0 + stagger * 22.0,
                scale: 1.0 + stagger * 0.05,
                facing,
                emotion,
                mouth,
                walk: (walking || false).then_some((t - s.start) * 11.0),
                talk: if is_speaker { talk } else { 0.0 },
                blink,
                look: 0.6,
            });
        }
        chars.sort_by(|a, b| a.ground.total_cmp(&b.ground));

        let fx: Vec<(String, f64, f64)> =
            s.fx.iter()
                .filter(|f| t >= f.start && t <= f.start + f.dur)
                .map(|f| (f.kind.clone(), (t - f.start) / f.dur, t - f.start))
                .collect();
        let shot = s
            .shots
            .iter()
            .rev()
            .find(|sh| t >= sh.start)
            .or_else(|| s.shots.first());
        let x_of = |w: usize| positions.iter().find(|p| p.0 == w).map_or(800.0, |p| p.1);
        let camera = match shot {
            Some(sh) => {
                let progress = ((t - sh.start) / (sh.end - sh.start).max(0.01)).clamp(0.0, 1.0);
                let push = 1.0 + 0.05 * progress;
                match sh.kind {
                    ShotKind::Wide => clamp_camera(800.0, 450.0, 1.0 * (1.0 + 0.02 * progress)),
                    ShotKind::Medium(w) => clamp_camera(x_of(w), 570.0, 1.55 * push),
                    ShotKind::Close(w) => clamp_camera(x_of(w), 470.0, 2.3 * push),
                    ShotKind::Two(a, b) => {
                        let (xa, xb) = (x_of(a), x_of(b));
                        let zoom = (1600.0 / ((xa - xb).abs() + 560.0)).clamp(1.1, 1.8);
                        clamp_camera((xa + xb) / 2.0, 560.0, zoom * push)
                    }
                }
            }
            None => clamp_camera(800.0, 450.0, 1.0),
        };
        let shake: f64 = fx.iter().map(|(k, p, _)| visual_fx::shake(k, *p)).sum();
        let camera = if shake > 0.0 {
            Camera {
                cx: camera.cx + (noise(31, (t * 30.0) as u64) - 0.5) * shake,
                cy: camera.cy + (noise(32, (t * 30.0) as u64) - 0.5) * shake,
                zoom: camera.zoom,
            }
        } else {
            camera
        };
        let subtitle = active.map(|c| (c.who, c.text.clone()));
        let caption = s
            .caption
            .as_ref()
            .filter(|(a, b, _)| t >= *a && t <= *b)
            .map(|(_, _, text)| text.clone());
        let _ = show;
        SceneState {
            set: s.set.clone(),
            chars,
            fx,
            camera,
            subtitle,
            caption,
            local_t: t,
            song: s.song,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::show::script::{ShowParams, generate};
    use crate::show::sound::prepare;

    /// Builds a show, its audio and its timeline for tests.
    fn make(format: &str, length: Length) -> (Show, Voiced, Timeline) {
        let show = generate(&ShowParams {
            format: Some(format.into()),
            seed: 5,
            episode: 1,
            length,
        })
        .expect("show");
        let voiced = prepare(&show, false).expect("audio");
        let timeline = build(&show, &voiced);
        (show, voiced, timeline)
    }

    /// Checks that scenes follow each other without overlap.
    #[test]
    fn scenes_follow_each_other_without_overlap() {
        let (_, _, tl) = make("portal_sitcom", Length::Short);
        let mut at = tl.opening.map_or(0.0, |o| o.1);
        for scene in &tl.scenes {
            assert!(scene.start >= at - 1e-9);
            assert!(scene.end > scene.start + 0.5);
            at = scene.end;
            let mut line_end = scene.start;
            for c in &scene.clips {
                assert!(c.start >= line_end - 1e-9, "lines overlap");
                line_end = c.start + c.dur;
            }
            assert!(line_end <= scene.end + 1e-9);
            assert_eq!(scene.shots.first().map(|s| s.start), Some(scene.start));
            assert_eq!(scene.shots.last().map(|s| s.end), Some(scene.end));
        }
        assert!((tl.duration - tl.ending.map_or(at, |e| e.1)).abs() < 1e-9);
    }

    /// Checks that the speaker's mouth moves and the others react.
    #[test]
    fn the_speaker_has_a_moving_mouth_and_others_react() {
        let (show, voiced, tl) = make("family_sitcom", Length::Short);
        let scene = tl
            .scenes
            .iter()
            .find(|s| s.clips.len() >= 2)
            .expect("dialogue scene");
        let clip = &scene.clips[0];
        let mut opened = false;
        let mut t = clip.start;
        while t < clip.start + clip.dur {
            if let Moment::Scene(state) = tl.at(&show, &voiced, t) {
                let speaker = state
                    .chars
                    .iter()
                    .find(|c| Some(c.who) == clip.who)
                    .expect("speaker on stage");
                opened |= speaker.mouth.0 > 0.3;
                assert!(speaker.talk > 0.0);
                assert!(state.subtitle.is_some());
            }
            t += 0.04;
        }
        assert!(opened, "mouth never opened");
    }

    /// Checks that cards wrap longer shows but not a single scene.
    #[test]
    fn cards_wrap_longer_shows_but_not_a_single_scene() {
        let (_, _, scene) = make("hero_academy", Length::Scene);
        assert!(scene.opening.is_none() && scene.ending.is_none());
        let (_, _, short) = make("hero_academy", Length::Short);
        assert!(short.opening.is_some() && short.ending.is_some());
    }

    /// Checks that entering characters walk in from off stage.
    #[test]
    fn entering_characters_walk_in_from_offstage() {
        let (show, voiced, tl) = make("portal_sitcom", Length::Episode);
        let scene = tl
            .scenes
            .iter()
            .find(|s| {
                s.tracks
                    .iter()
                    .any(|t| t.walks.iter().any(|w| w.x0 < 0.0 || w.x0 > 1600.0))
            })
            .expect("an entrance exists");
        let track = scene
            .tracks
            .iter()
            .find(|t| !t.walks.is_empty())
            .expect("track");
        let w = track.walks[0];
        let Moment::Scene(mid) = tl.at(&show, &voiced, (w.t0 + w.t1) / 2.0) else {
            panic!("scene")
        };
        let c = mid
            .chars
            .iter()
            .find(|c| c.who == track.who)
            .expect("walker present");
        assert!(c.walk.is_some());
        assert!(c.x > -220.0 && c.x < 1820.0);
    }
}
