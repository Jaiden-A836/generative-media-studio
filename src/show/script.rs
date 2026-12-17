//! Script generation: a format's plots, jokes and cast become an episode.
//!
//! Each plot has four stages (setup, escalate, crisis, resolve) written as
//! short exchanges with `{slot}` placeholders. One value is drawn for every
//! slot per episode, so a gadget, a villain or a catchphrase stays the same
//! from the first scene to the last. A running gag is set up early, called
//! back in the middle and paid off at the end.

use std::collections::{HashMap, HashSet};
use std::str::FromStr;

use indexmap::IndexMap;
use serde::Serialize;
use serde_json::Value;

use super::ShowError;
use super::cast::{Character, make_character};
use crate::names;
use crate::registry::shows::{Exchange, Gag, Plot, ShowFormat, shows};
use crate::rng::Rand;

/// How much show to make.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Length {
    /// Two exchanges: a self-contained moment.
    Scene,
    /// One plot with a cold open and a tag.
    Short,
    /// Two plots, a running gag and banter.
    Episode,
    /// Three acts, each with its own main plot.
    Movie,
}

impl Length {
    /// Every length, shortest first.
    pub const ALL: [Length; 4] = [Self::Scene, Self::Short, Self::Episode, Self::Movie];

    /// Lowercase name.
    pub fn name(self) -> &'static str {
        match self {
            Self::Scene => "scene",
            Self::Short => "short",
            Self::Episode => "episode",
            Self::Movie => "movie",
        }
    }
}

impl FromStr for Length {
    type Err = ShowError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim().to_ascii_lowercase().as_str() {
            "scene" => Ok(Self::Scene),
            "short" => Ok(Self::Short),
            "episode" | "show" => Ok(Self::Episode),
            "movie" | "film" => Ok(Self::Movie),
            other => Err(ShowError::UnknownLength(other.to_string())),
        }
    }
}

/// How a character looks and feels while speaking.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Emotion {
    Neutral,
    Happy,
    Sad,
    Angry,
    Scared,
    Smug,
    Shocked,
    Confused,
    Excited,
    Deadpan,
    Proud,
    Embarrassed,
    Sleepy,
    Worried,
}

impl Emotion {
    /// Reads a name, accepting a few synonyms. Unknown names are neutral.
    pub fn parse(name: &str) -> Self {
        match name.trim().to_ascii_lowercase().as_str() {
            "happy" | "calm" | "brave" => Self::Happy,
            "sad" => Self::Sad,
            "angry" => Self::Angry,
            "scared" | "nervous" => Self::Scared,
            "smug" | "suspicious" | "mischievous" => Self::Smug,
            "shocked" => Self::Shocked,
            "confused" => Self::Confused,
            "excited" => Self::Excited,
            "deadpan" | "tired" | "whisper" => Self::Deadpan,
            "proud" => Self::Proud,
            "embarrassed" => Self::Embarrassed,
            "sleepy" => Self::Sleepy,
            "worried" => Self::Worried,
            _ => Self::Neutral,
        }
    }

    /// Lowercase name.
    pub fn label(self) -> &'static str {
        match self {
            Self::Neutral => "neutral",
            Self::Happy => "happy",
            Self::Sad => "sad",
            Self::Angry => "angry",
            Self::Scared => "scared",
            Self::Smug => "smug",
            Self::Shocked => "shocked",
            Self::Confused => "confused",
            Self::Excited => "excited",
            Self::Deadpan => "deadpan",
            Self::Proud => "proud",
            Self::Embarrassed => "embarrassed",
            Self::Sleepy => "sleepy",
            Self::Worried => "worried",
        }
    }

    /// How strongly the emotion shows in speech and posture, 0 to 1.
    pub fn energy(self) -> f64 {
        match self {
            Self::Excited | Self::Angry | Self::Shocked | Self::Scared => 1.0,
            Self::Happy | Self::Proud | Self::Embarrassed | Self::Worried | Self::Confused => 0.6,
            Self::Smug | Self::Neutral => 0.4,
            Self::Sad | Self::Deadpan | Self::Sleepy => 0.2,
        }
    }
}

/// The feel of a scene, used for the score and the pacing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Mood {
    Calm,
    Silly,
    Tense,
    Triumph,
}

impl Mood {
    /// Reads an emotion name, accepting common aliases.
    fn parse(name: &str) -> Self {
        match name {
            "silly" => Self::Silly,
            "tense" => Self::Tense,
            "triumph" => Self::Triumph,
            _ => Self::Calm,
        }
    }

    /// Lowercase name.
    pub fn label(self) -> &'static str {
        match self {
            Self::Calm => "calm",
            Self::Silly => "silly",
            Self::Tense => "tense",
            Self::Triumph => "triumph",
        }
    }

    /// Musical intensity from 0 to 1.
    pub fn intensity(self) -> f64 {
        match self {
            Self::Calm => 0.25,
            Self::Silly => 0.5,
            Self::Tense => 0.85,
            Self::Triumph => 0.95,
        }
    }
}

/// One thing that happens in a scene.
#[derive(Debug, Clone, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Beat {
    /// Dialogue. `who` is `None` for a group song.
    Line {
        who: Option<usize>,
        text: String,
        emotion: Emotion,
        sung: bool,
    },
    Sfx {
        name: String,
    },
    Fx {
        name: String,
    },
    Enter {
        who: usize,
        from_left: bool,
    },
    Exit {
        who: usize,
        to_left: bool,
    },
    Pause {
        secs: f64,
    },
    Caption {
        text: String,
    },
}

/// A continuous stretch of action in one place.
#[derive(Debug, Clone, Serialize)]
pub struct Scene {
    pub set: String,
    pub mood: Mood,
    /// Cast ids on stage at the start, in stage order.
    pub cast: Vec<usize>,
    pub beats: Vec<Beat>,
    /// `A` and `B` for story lines, `C` for openers, gags and tags.
    pub plot: char,
    /// What the scene is for, such as "cold open".
    pub purpose: String,
}

/// One finished episode.
#[derive(Debug, Clone, Serialize)]
pub struct Episode {
    pub number: u32,
    pub title: String,
    pub cast: Vec<Character>,
    pub scenes: Vec<Scene>,
    pub main_plots: Vec<String>,
    pub side_plots: Vec<String>,
    pub running_gag: String,
}

/// A show with one generated episode.
#[derive(Debug, Clone, Serialize)]
pub struct Show {
    pub format: String,
    pub format_name: String,
    pub title: String,
    pub tagline: String,
    pub seed: u64,
    pub length: Length,
    pub episode: Episode,
}

/// What to make.
#[derive(Debug, Clone)]
pub struct ShowParams {
    /// Format key; random when `None`.
    pub format: Option<String>,
    pub seed: u64,
    pub episode: u32,
    pub length: Length,
}

impl Default for ShowParams {
    /// Returns the default show settings.
    fn default() -> Self {
        Self {
            format: None,
            seed: 1,
            episode: 1,
            length: Length::Short,
        }
    }
}

/// Keys of every format.
pub fn format_keys() -> Vec<&'static str> {
    shows().formats.keys().map(String::as_str).collect()
}

/// Looks up a format key, accepting loose spelling.
pub fn resolve_format(input: &str) -> Result<&'static str, ShowError> {
    let keys = format_keys();
    match names::resolve("show style", input, &keys) {
        Ok(found) => Ok(keys
            .iter()
            .copied()
            .find(|k| *k == found)
            .unwrap_or(keys[0])),
        Err(message) => Err(ShowError::UnknownFormat {
            name: input.to_string(),
            hint: message
                .split_once("did you mean")
                .map(|(_, rest)| format!(", did you mean{rest}"))
                .unwrap_or_else(|| format!("; styles are {}", keys.join(", "))),
        }),
    }
}

type Slots = IndexMap<String, Value>;

/// Draws one value for each slot of a style, once per episode.
fn draw_slots(pool: &IndexMap<String, Vec<Value>>, rng: &mut Rand) -> Slots {
    pool.iter()
        .filter(|(_, values)| !values.is_empty())
        .map(|(key, values)| (key.clone(), rng.pick(values).clone()))
        .collect()
}

/// Holds the cast and slot values used to fill in template text.
struct Env<'a> {
    layers: Vec<&'a Slots>,
    names: &'a HashMap<String, String>,
}

impl Env<'_> {
    /// Returns the value of a slot or one of its fields.
    fn slot(&self, key: &str) -> Option<&Value> {
        self.layers.iter().find_map(|layer| layer.get(key))
    }

    /// Fills in the placeholders of a template string.
    fn expand(&self, token: &str, rng: &mut Rand) -> Result<String, String> {
        if token.contains('|') {
            let options: Vec<&str> = token.split('|').collect();
            return Ok((*rng.pick(&options)).to_string());
        }
        let (token, capital) = match token.strip_prefix('^') {
            Some(rest) => (rest, true),
            None => (token, false),
        };
        let (base, field) = match token.split_once('.') {
            Some((b, f)) => (b, Some(f)),
            None => (token, None),
        };
        let text = match field {
            None => {
                if let Some(name) = self.names.get(base) {
                    name.clone()
                } else {
                    match self.slot(base) {
                        Some(Value::String(s)) => s.clone(),
                        Some(Value::Object(o)) => o
                            .get("name")
                            .and_then(Value::as_str)
                            .map(str::to_string)
                            .ok_or_else(|| format!("slot `{base}` needs a field"))?,
                        Some(other) => other.to_string(),
                        None => return Err(format!("unknown placeholder `{{{token}}}`")),
                    }
                }
            }
            Some(field) => match self.slot(base) {
                Some(Value::Object(o)) => match o.get(field) {
                    Some(Value::String(s)) => s.clone(),
                    Some(other) => other.to_string(),
                    None => return Err(format!("slot `{base}` has no field `{field}`")),
                },
                _ => return Err(format!("unknown placeholder `{{{token}}}`")),
            },
        };
        Ok(if capital { capitalize(&text) } else { text })
    }

    /// Turns a template line into a finished script beat.
    fn render(&self, template: &str, rng: &mut Rand) -> Result<String, String> {
        let mut out = String::with_capacity(template.len() + 16);
        let mut rest = template;
        while let Some(open) = rest.find('{') {
            out.push_str(&rest[..open]);
            let after = &rest[open + 1..];
            let close = after
                .find('}')
                .ok_or_else(|| format!("unclosed `{{` in `{template}`"))?;
            out.push_str(&self.expand(&after[..close], rng)?);
            rest = &after[close + 1..];
        }
        out.push_str(rest);
        Ok(out)
    }
}

/// Capitalizes the start of every sentence.
fn sentence_case(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut start = true;
    for c in text.chars() {
        if start && c.is_alphabetic() {
            out.extend(c.to_uppercase());
            start = false;
        } else {
            out.push(c);
            if matches!(c, '.' | '!' | '?') {
                start = true;
            } else if c.is_alphanumeric() {
                start = false;
            }
        }
    }
    out
}

/// Capitalises the first letter of a string.
fn capitalize(text: &str) -> String {
    let mut chars = text.chars();
    chars
        .next()
        .map(|c| c.to_uppercase().chain(chars).collect())
        .unwrap_or_default()
}

/// A plot chosen for an episode with its slot values.
struct PlotInstance<'a> {
    plot: &'a Plot,
    slots: Slots,
}

/// Holds the state while an episode script is built.
struct Builder<'a> {
    fmt: &'a ShowFormat,
    cast: Vec<Character>,
    role_ids: HashMap<String, usize>,
    names: HashMap<String, String>,
    episode_slots: Slots,
    rng: Rand,
}

impl<'a> Builder<'a> {
    /// Builds one scene from a plot stage.
    fn scene(
        &mut self,
        exchange: &Exchange,
        plot: Option<&PlotInstance<'_>>,
        tag: char,
        purpose: &str,
    ) -> Result<Scene, ShowError> {
        let context = format!("{} ({purpose})", self.fmt.name);
        let fail = |message: String| ShowError::Script {
            context: context.clone(),
            message,
        };
        let mut layers: Vec<&Slots> = Vec::new();
        if let Some(p) = plot {
            layers.push(&p.slots);
        }
        layers.push(&self.episode_slots);
        let env = Env {
            layers,
            names: &self.names,
        };

        let mut beats = Vec::new();
        let mut on_stage: Vec<usize> = Vec::new();
        let mut late: HashSet<usize> = HashSet::new();
        for raw in &exchange.lines {
            if let Some(directive) = raw.strip_prefix('@') {
                let (word, arg) = directive
                    .split_once(' ')
                    .map_or((directive, ""), |(w, a)| (w, a.trim()));
                let beat = match word {
                    "sfx" => Beat::Sfx { name: arg.into() },
                    "fx" => Beat::Fx { name: arg.into() },
                    "pause" => Beat::Pause {
                        secs: arg
                            .parse()
                            .map_err(|_| fail(format!("bad pause `{arg}`")))?,
                    },
                    "caption" => Beat::Caption {
                        text: env.render(arg, &mut self.rng).map_err(&fail)?,
                    },
                    "enter" | "exit" => {
                        let mut parts = arg.split_whitespace();
                        let role = parts.next().unwrap_or("");
                        let who = *self
                            .role_ids
                            .get(role)
                            .ok_or_else(|| fail(format!("unknown role `{role}`")))?;
                        let left = parts.next() == Some("left");
                        if word == "enter" {
                            late.insert(who);
                            Beat::Enter {
                                who,
                                from_left: left,
                            }
                        } else {
                            Beat::Exit { who, to_left: left }
                        }
                    }
                    other => return Err(fail(format!("unknown directive `@{other}`"))),
                };
                beats.push(beat);
                continue;
            }
            if let Some(song) = raw.strip_prefix('~') {
                beats.push(Beat::Line {
                    who: None,
                    text: env.render(song.trim(), &mut self.rng).map_err(&fail)?,
                    emotion: Emotion::Happy,
                    sung: true,
                });
                continue;
            }
            let (head, text) = raw
                .split_once(':')
                .ok_or_else(|| fail(format!("line without speaker: `{raw}`")))?;
            let (role, emotion) = head.split_once('|').unwrap_or((head, "neutral"));
            let who = *self
                .role_ids
                .get(role.trim())
                .ok_or_else(|| fail(format!("unknown role `{}`", role.trim())))?;
            if !self.cast[who].offscreen && !on_stage.contains(&who) {
                on_stage.push(who);
            }
            beats.push(Beat::Line {
                who: Some(who),
                text: sentence_case(&env.render(text.trim(), &mut self.rng).map_err(&fail)?),
                emotion: Emotion::parse(emotion),
                sung: false,
            });
        }

        let mut cast: Vec<usize> = on_stage
            .iter()
            .copied()
            .filter(|w| !late.contains(w))
            .collect();
        if cast.len() < 2 && late.is_empty() {
            let companions: Vec<usize> = plot
                .map(|p| p.plot.roles.as_slice())
                .unwrap_or(&[])
                .iter()
                .filter_map(|r| self.role_ids.get(r).copied())
                .filter(|id| {
                    !cast.contains(id) && !self.cast[*id].offscreen && !self.cast[*id].guest
                })
                .collect();
            if let Some(extra) = companions.first() {
                cast.push(*extra);
            }
        }
        if beats
            .iter()
            .any(|b| matches!(b, Beat::Line { sung: true, .. }))
        {
            cast = self
                .cast
                .iter()
                .filter(|c| !c.offscreen && !c.guest)
                .map(|c| c.id)
                .collect();
        }
        cast.sort_unstable();
        Ok(Scene {
            set: exchange.set.clone(),
            mood: Mood::parse(&exchange.mood),
            cast,
            beats,
            plot: tag,
            purpose: purpose.to_string(),
        })
    }
}

/// A stage of a plot: setup, escalation, crisis or resolution.
#[derive(Clone, Copy)]
enum Stage {
    Setup,
    Escalate,
    Crisis,
    Resolve,
}

impl Stage {
    /// Returns the name of a plot stage.
    fn label(self) -> &'static str {
        match self {
            Self::Setup => "setup",
            Self::Escalate => "escalation",
            Self::Crisis => "crisis",
            Self::Resolve => "resolution",
        }
    }
}

/// One step in the plan for how an episode is built.
#[derive(Clone, Copy)]
enum Step {
    Cold,
    GagSetup,
    GagCallback(usize),
    GagPayoff,
    Main(usize, Stage),
    Side(usize, Stage),
    Song(usize),
    Twist(usize),
    Banter,
    Tag,
}

/// Plans the steps of an episode for a given length.
fn plan(length: Length) -> Vec<Step> {
    use Stage::{Crisis, Escalate, Resolve, Setup};
    use Step::{Banter, Cold, GagCallback, GagPayoff, GagSetup, Main, Side, Song, Tag, Twist};
    match length {
        Length::Scene => vec![Main(0, Setup), Main(0, Escalate)],
        Length::Short => vec![
            Cold,
            GagSetup,
            Main(0, Setup),
            Main(0, Escalate),
            Song(0),
            GagCallback(0),
            Main(0, Crisis),
            Main(0, Resolve),
            GagPayoff,
            Tag,
        ],
        Length::Episode => vec![
            Cold,
            GagSetup,
            Main(0, Setup),
            Side(0, Setup),
            Banter,
            Main(0, Escalate),
            Song(0),
            Side(0, Escalate),
            GagCallback(0),
            Twist(0),
            Main(0, Crisis),
            Side(0, Crisis),
            GagCallback(1),
            Side(0, Resolve),
            Main(0, Resolve),
            GagPayoff,
            Tag,
        ],
        Length::Movie => vec![
            Cold,
            GagSetup,
            Main(0, Setup),
            Main(0, Escalate),
            Song(0),
            Side(0, Setup),
            Banter,
            Main(0, Crisis),
            Main(0, Resolve),
            Main(1, Setup),
            Banter,
            Side(0, Escalate),
            Main(1, Escalate),
            Song(1),
            Twist(1),
            GagCallback(0),
            Main(1, Crisis),
            Side(0, Crisis),
            Side(0, Resolve),
            Main(1, Resolve),
            Main(2, Setup),
            Side(1, Setup),
            Main(2, Escalate),
            Song(2),
            Side(1, Escalate),
            GagCallback(1),
            Main(2, Crisis),
            Side(1, Crisis),
            Side(1, Resolve),
            Main(2, Resolve),
            GagPayoff,
            Tag,
        ],
    }
}

/// Picks several different items from a list.
fn pick_distinct<'a>(items: &'a [Plot], count: usize, rng: &mut Rand) -> Vec<&'a Plot> {
    let mut order: Vec<usize> = (0..items.len()).collect();
    rng.shuffle(&mut order);
    (0..count).map(|i| &items[order[i % order.len()]]).collect()
}

/// Generates a show: cast and title from the seed, the episode from the seed
/// and episode number.
pub fn generate(params: &ShowParams) -> Result<Show, ShowError> {
    let reg = shows();
    let mut pick = Rand::new(params.seed ^ 0x5eed_f00d);
    let key = match &params.format {
        Some(name) => resolve_format(name)?.to_string(),
        None => reg
            .formats
            .keys()
            .nth(pick.below(reg.formats.len()))
            .cloned()
            .unwrap_or_default(),
    };
    let fmt = &reg.formats[&key];

    let mut bible = Rand::new(params.seed);
    let mut used = HashSet::new();
    let mut cast: Vec<Character> = Vec::new();
    for def in fmt.roles.iter().filter(|r| !r.guest) {
        let id = cast.len();
        cast.push(make_character(id, def, None, &mut used, &mut bible));
    }
    let title = {
        let pattern = bible.pick(&fmt.title_patterns).clone();
        let mut out = pattern;
        for (word, options) in &fmt.title_words {
            out = out.replace(&format!("{{{word}}}"), bible.pick(options));
        }
        out
    };

    let episode_seed = params
        .seed
        .wrapping_add(u64::from(params.episode).wrapping_mul(0x9e37_79b9_7f4a_7c15));
    let mut rng = Rand::new(episode_seed);
    let episode_slots = draw_slots(&fmt.slots, &mut rng);
    for def in fmt.roles.iter().filter(|r| r.guest) {
        let id = cast.len();
        let forced = episode_slots
            .get(&def.role)
            .and_then(|v| v.get("name"))
            .and_then(Value::as_str)
            .map(str::to_string);
        cast.push(make_character(id, def, forced, &mut used, &mut rng));
    }
    let role_ids: HashMap<String, usize> = cast.iter().map(|c| (c.role.clone(), c.id)).collect();
    let names: HashMap<String, String> = cast
        .iter()
        .map(|c| (c.role.clone(), c.name.clone()))
        .collect();

    let steps = plan(params.length);
    let mains_needed = steps
        .iter()
        .filter_map(|s| match s {
            Step::Main(i, _) | Step::Song(i) | Step::Twist(i) => Some(*i + 1),
            _ => None,
        })
        .max()
        .unwrap_or(1);
    let sides_needed = steps
        .iter()
        .filter_map(|s| match s {
            Step::Side(i, _) => Some(*i + 1),
            _ => None,
        })
        .max()
        .unwrap_or(0);
    let mains: Vec<PlotInstance<'_>> = pick_distinct(&fmt.plots_a, mains_needed, &mut rng)
        .into_iter()
        .map(|plot| PlotInstance {
            plot,
            slots: draw_slots(&plot.slots, &mut rng),
        })
        .collect();
    let sides: Vec<PlotInstance<'_>> = if sides_needed == 0 {
        Vec::new()
    } else {
        pick_distinct(&fmt.plots_b, sides_needed, &mut rng)
            .into_iter()
            .map(|plot| PlotInstance {
                plot,
                slots: draw_slots(&plot.slots, &mut rng),
            })
            .collect()
    };
    let gags: Vec<&Gag> = {
        let mut order: Vec<usize> = (0..fmt.gags.len()).collect();
        rng.shuffle(&mut order);
        order.into_iter().map(|i| &fmt.gags[i]).collect()
    };
    let gag = gags.first().copied();

    let mut builder = Builder {
        fmt,
        cast,
        role_ids,
        names,
        episode_slots,
        rng,
    };

    let mut scenes: Vec<Scene> = Vec::new();
    let mut last_plot = 'C';
    for step in &steps {
        let (exchange, plot, tag, purpose): (
            Option<Exchange>,
            Option<&PlotInstance<'_>>,
            char,
            String,
        ) = match *step {
            Step::Cold => (
                Some(builder.rng.pick(&fmt.cold_opens).clone()),
                None,
                'C',
                "cold open".into(),
            ),
            Step::Banter => (
                Some(builder.rng.pick(&fmt.banter).clone()),
                None,
                'C',
                "banter".into(),
            ),
            Step::Tag => (
                Some(builder.rng.pick(&fmt.tags).clone()),
                None,
                'C',
                "tag".into(),
            ),
            Step::GagSetup => (
                gag.map(|g| g.setup.clone()),
                None,
                'C',
                "running gag".into(),
            ),
            Step::GagCallback(i) => (
                gag.and_then(|g| g.callbacks.get(i % g.callbacks.len().max(1)).cloned()),
                None,
                'C',
                "running gag".into(),
            ),
            Step::GagPayoff => (
                gag.map(|g| g.payoff.clone()),
                None,
                'C',
                "gag payoff".into(),
            ),
            Step::Main(i, stage) => {
                let inst = &mains[i.min(mains.len() - 1)];
                let list = match stage {
                    Stage::Setup => &inst.plot.setup,
                    Stage::Escalate => &inst.plot.escalate,
                    Stage::Crisis => &inst.plot.crisis,
                    Stage::Resolve => &inst.plot.resolve,
                };
                (
                    (!list.is_empty()).then(|| builder.rng.pick(list).clone()),
                    Some(inst),
                    'A',
                    format!("main plot {}", stage.label()),
                )
            }
            Step::Side(i, stage) => {
                let inst = &sides[i.min(sides.len() - 1)];
                let list = match stage {
                    Stage::Setup => &inst.plot.setup,
                    Stage::Escalate => &inst.plot.escalate,
                    Stage::Crisis => &inst.plot.crisis,
                    Stage::Resolve => &inst.plot.resolve,
                };
                (
                    (!list.is_empty()).then(|| builder.rng.pick(list).clone()),
                    Some(inst),
                    'B',
                    format!("side plot {}", stage.label()),
                )
            }
            Step::Song(i) => {
                let inst = &mains[i.min(mains.len() - 1)];
                (inst.plot.song.clone(), Some(inst), 'A', "song".into())
            }
            Step::Twist(i) => {
                let inst = &mains[i.min(mains.len() - 1)];
                (
                    (!inst.plot.twists.is_empty())
                        .then(|| builder.rng.pick(&inst.plot.twists).clone()),
                    Some(inst),
                    'A',
                    "twist".into(),
                )
            }
        };
        let Some(exchange) = exchange else { continue };
        let mut scene = builder.scene(&exchange, plot, tag, &purpose)?;
        if tag == 'B' && last_plot == 'A' {
            scene.beats.insert(
                0,
                Beat::Caption {
                    text: "Meanwhile...".into(),
                },
            );
        }
        last_plot = tag;
        scenes.push(scene);
    }

    let episode_title = {
        let main = &mains[0];
        let mut candidates: Vec<&String> = vec![&main.plot.title];
        candidates.extend(fmt.episode_titles.iter());
        let env = Env {
            layers: vec![&main.slots, &builder.episode_slots],
            names: &builder.names,
        };
        let mut found = None;
        let mut order: Vec<usize> = (0..candidates.len()).collect();
        builder.rng.shuffle(&mut order);
        for i in order {
            if let Ok(text) = env.render(candidates[i], &mut builder.rng) {
                found = Some(text);
                break;
            }
        }
        found.unwrap_or_else(|| main.plot.id.replace('_', " "))
    };

    Ok(Show {
        format: key,
        format_name: fmt.name.clone(),
        title,
        tagline: fmt.tagline.clone(),
        seed: params.seed,
        length: params.length,
        episode: Episode {
            number: params.episode,
            title: episode_title,
            cast: builder.cast,
            scenes,
            main_plots: mains.iter().map(|m| m.plot.id.clone()).collect(),
            side_plots: sides.iter().map(|m| m.plot.id.clone()).collect(),
            running_gag: gag.map(|g| g.name.clone()).unwrap_or_default(),
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Builds show parameters for tests.
    fn params(format: &str, seed: u64, length: Length) -> ShowParams {
        ShowParams {
            format: Some(format.to_string()),
            seed,
            episode: 1,
            length,
        }
    }

    /// Checks that every style and length produces a clean script.
    #[test]
    fn every_format_and_length_generates_clean_scripts() {
        for key in format_keys() {
            for length in Length::ALL {
                for seed in 0..40 {
                    let show = generate(&params(key, seed, length))
                        .unwrap_or_else(|e| panic!("{key} {} seed {seed}: {e}", length.name()));
                    assert!(!show.episode.scenes.is_empty());
                    for scene in &show.episode.scenes {
                        for beat in &scene.beats {
                            if let Beat::Line { text, .. } | Beat::Caption { text } = beat {
                                assert!(
                                    !text.contains('{') && !text.contains('}'),
                                    "{key}: leftover braces in `{text}`"
                                );
                                assert!(!text.trim().is_empty(), "{key}: empty line");
                            }
                        }
                    }
                    assert!(
                        !show.episode.title.contains('{'),
                        "{key}: {}",
                        show.episode.title
                    );
                    assert!(!show.title.contains('{'), "{key}: {}", show.title);
                }
            }
        }
    }

    /// Checks that a seed gives the same script and that episodes differ.
    #[test]
    fn same_seed_same_script_and_episodes_differ() {
        let a = generate(&params("portal_sitcom", 9, Length::Episode)).expect("generates");
        let b = generate(&params("portal_sitcom", 9, Length::Episode)).expect("generates");
        assert_eq!(
            serde_json::to_string(&a).expect("json"),
            serde_json::to_string(&b).expect("json")
        );
        let mut next = params("portal_sitcom", 9, Length::Episode);
        next.episode = 2;
        let c = generate(&next).expect("generates");
        assert_eq!(a.title, c.title);
        assert_eq!(
            a.episode.cast[0].name, c.episode.cast[0].name,
            "the main cast stays across episodes"
        );
        assert_ne!(a.episode.title, c.episode.title);
    }

    /// Checks that longer lengths give longer shows.
    #[test]
    fn longer_lengths_make_longer_shows() {
        let count = |length| {
            generate(&params("family_sitcom", 3, length))
                .expect("generates")
                .episode
                .scenes
                .len()
        };
        assert!(count(Length::Scene) < count(Length::Short));
        assert!(count(Length::Short) < count(Length::Episode));
        assert!(count(Length::Episode) < count(Length::Movie));
    }

    /// Checks that an unknown style name suggests a close match.
    #[test]
    fn unknown_style_suggests_a_match() {
        let err = generate(&params("portal_sitcomm", 1, Length::Short)).expect_err("unknown");
        assert!(err.to_string().contains("portal_sitcom"), "{err}");
    }

    /// Checks that placeholders resolve through slots and roles.
    #[test]
    fn placeholders_resolve_through_slots_and_roles() {
        let mut slots = Slots::new();
        slots.insert("thing".into(), Value::String("rocket".into()));
        slots.insert(
            "dim".into(),
            serde_json::json!({"name": "Cheese", "rule": "no whey"}),
        );
        let mut names = HashMap::new();
        names.insert("kid".to_string(), "Pip".to_string());
        let env = Env {
            layers: vec![&slots],
            names: &names,
        };
        let mut rng = Rand::new(1);
        let text = env
            .render(
                "{kid} built a {thing} in {dim.name}: {dim.rule}. {^thing}!",
                &mut rng,
            )
            .expect("renders");
        assert_eq!(text, "Pip built a rocket in Cheese: no whey. Rocket!");
        assert!(env.render("{missing}", &mut rng).is_err());
    }
}
