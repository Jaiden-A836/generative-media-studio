//! Story planner and multi-episode runner.
//!
//! Generates scenes, branching cutscenes, shows, movies and serialized
//! seasons without any scripted content: a utility planner picks dramatic
//! actions that follow the tone's tension curve, forks resolve through a
//! policy or an explicit override, and continuity carries between episodes.

use std::collections::{BTreeSet, HashMap};
use std::f64::consts::FRAC_PI_2;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use super::camera::{CameraRig, Cinematographer, ShotRequest};
use super::dialogue::{self, LineContext};
use super::narrative::{
    Action, BranchPolicy, Character, ChoiceNode, ContinuityState, Decision, ForkContext, Intent,
    PlotThread, RelationshipGraph, Shift, Status, Traits, build_branch_choice,
};
use crate::registry::cinema::{CinemaRegistry, Environment, Weather, cinema};
use crate::rng::Rand;

/// Reasons a story cannot be generated.
#[derive(Debug, Error)]
pub enum StoryError {
    #[error("unknown {kind} '{name}'")]
    UnknownName { kind: &'static str, name: String },
    #[error("saved continuity refers to unknown {kind} '{name}'")]
    BadContinuity { kind: &'static str, name: String },
}

/// Where a character stands for one shot.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Placement {
    pub char_id: u32,
    pub pos: [f64; 3],
}

/// One shot of the story: what happens, what is said and how it is filmed.
#[derive(Debug, Clone, Serialize)]
pub struct ShotBeat {
    pub index: usize,
    pub episode: u32,
    pub act: String,
    pub action_type: Action,
    pub location: String,
    pub weather: Weather,
    pub time_phase: f64,
    pub speaker_id: u32,
    pub listener_id: u32,
    pub present: Vec<Placement>,
    pub intent: Intent,
    pub subtext: String,
    pub dialogue: String,
    pub stage_direction: String,
    pub tension: f64,
    pub stakes: f64,
    pub duration_sec: f64,
    pub camera: CameraRig,
    pub choice_node: Option<ChoiceNode>,
    pub thread_event: Option<String>,
}

/// One generated episode.
#[derive(Debug, Clone, Serialize)]
pub struct Episode {
    pub title: String,
    pub series_title: String,
    pub episode: u32,
    pub seed: u64,
    pub format: String,
    pub genre: String,
    pub tone: String,
    pub environment: Environment,
    pub palette: String,
    pub macguffin: String,
    /// Cast as it stood at the end of this episode.
    pub cast: Vec<Character>,
    pub beats: Vec<ShotBeat>,
    pub choices: Vec<ChoiceNode>,
    pub summary: String,
    pub open_threads: Vec<PlotThread>,
}

impl Episode {
    /// Looks up a cast member.
    pub fn character(&self, id: u32) -> Option<&Character> {
        self.cast.iter().find(|c| c.char_id == id)
    }

    /// Total running time in seconds.
    pub fn duration_sec(&self) -> f64 {
        self.beats.iter().map(|b| b.duration_sec).sum()
    }
}

/// A full generated work: one or more episodes and the world they leave behind.
#[derive(Debug, Clone)]
pub struct Story {
    pub series_title: String,
    pub seed: u64,
    pub format: String,
    pub genre: String,
    pub tone: String,
    pub episodes: Vec<Episode>,
    pub continuity: ContinuityState,
}

impl Story {
    /// Final cast.
    pub fn cast(&self) -> &[Character] {
        &self.continuity.cast
    }

    /// Total running time across episodes.
    pub fn duration_sec(&self) -> f64 {
        self.episodes.iter().map(Episode::duration_sec).sum()
    }

    /// Total number of shots across episodes.
    pub fn beat_count(&self) -> usize {
        self.episodes.iter().map(|e| e.beats.len()).sum()
    }
}

/// Settings for [`StoryEngine::generate`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StoryParams {
    pub format: String,
    pub genre: String,
    pub tone: String,
    pub beats: Option<usize>,
    pub seed: u64,
    pub episodes: Option<usize>,
    pub policy: BranchPolicy,
    pub overrides: HashMap<String, usize>,
}

impl Default for StoryParams {
    fn default() -> Self {
        Self {
            format: "cutscene".into(),
            genre: "sci_fi_noir".into(),
            tone: "paranoid".into(),
            beats: None,
            seed: 1,
            episodes: None,
            policy: BranchPolicy::Balanced,
            overrides: HashMap::new(),
        }
    }
}

/// `(action, intent, d_tension, d_mystery, d_stakes)`.
const OPERATORS: [(Action, Intent, f64, f64, f64); 10] = [
    (Action::Establish, Intent::Observe, 0.05, 0.04, 0.03),
    (Action::Investigate, Intent::Observe, 0.08, -0.05, 0.06),
    (Action::Confrontation, Intent::Confront, 0.14, 0.02, 0.10),
    (Action::Bargain, Intent::Bargain, 0.04, 0.03, 0.08),
    (Action::Deception, Intent::Deflect, 0.10, 0.12, 0.06),
    (Action::Revelation, Intent::Reveal, 0.18, -0.22, 0.16),
    (Action::Betrayal, Intent::Threaten, 0.24, -0.10, 0.22),
    (Action::Standoff, Intent::Threaten, 0.20, 0.00, 0.18),
    (Action::Reconcile, Intent::Plead, -0.16, -0.08, -0.05),
    (Action::Resolution, Intent::Observe, -0.22, -0.20, -0.12),
];

fn generate_name(reg: &CinemaRegistry, rng: &mut Rand, used: &mut BTreeSet<String>) -> String {
    let syl = &reg.name_syllables;
    for _ in 0..40 {
        let mut name = rng.pick(&syl.starts).clone();
        if rng.chance(0.65) {
            name.push_str(rng.pick(&syl.mids));
        }
        name.push_str(rng.pick(&syl.ends));
        if used.insert(name.clone()) {
            return name;
        }
    }
    format!("Unit-{}", used.len() + 1)
}

fn generate_secret(rng: &mut Rand, macguffin: &str, location: &str, faction: &str) -> String {
    let templates = [
        format!("sabotaged the {macguffin} before arriving at {location}"),
        format!("sold {location} clearance codes to {faction}"),
        format!("altered the audit trail to conceal the {macguffin}"),
        format!("planted a beacon inside the {macguffin} for {faction}"),
        format!("ordered the silent lockdown at {location}"),
    ];
    rng.pick(&templates).clone()
}

fn round(v: f64, places: i32) -> f64 {
    let m = 10f64.powi(places);
    (v * m).round() / m
}

/// Generates stories from the cinema registry.
pub struct StoryEngine {
    registry: &'static CinemaRegistry,
}

impl Default for StoryEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl StoryEngine {
    /// Engine over the embedded registry.
    pub fn new() -> Self {
        Self { registry: cinema() }
    }

    /// Builds a fresh world: cast, relationships, factions and title.
    pub fn create_continuity(
        &self,
        format: &str,
        genre: &str,
        tone: &str,
        seed: u64,
    ) -> Result<ContinuityState, StoryError> {
        let reg = self.registry;
        let fmt = reg
            .formats
            .get(format)
            .ok_or_else(|| StoryError::UnknownName {
                kind: "format",
                name: format.into(),
            })?;
        let genre_cfg = reg
            .genres
            .get(genre)
            .ok_or_else(|| StoryError::UnknownName {
                kind: "genre",
                name: genre.into(),
            })?;
        let tone_cfg = reg.tones.get(tone).ok_or_else(|| StoryError::UnknownName {
            kind: "tone",
            name: tone.into(),
        })?;

        let mut rng = Rand::new(seed);
        let cast_count = rng.int(fmt.cast_size[0] as i64, fmt.cast_size[1] as i64) as usize;
        let macguffin = rng.pick(&genre_cfg.macguffins).clone();
        let factions = &genre_cfg.factions;
        let locations = &genre_cfg.locations;

        let mut used = BTreeSet::new();
        let archetypes: Vec<(&String, &Traits)> = reg.archetypes.iter().collect();
        let mut cast = Vec::with_capacity(cast_count);
        for idx in 0..cast_count {
            let (arch_name, base) = *rng.pick(&archetypes);
            let faction = factions[idx % factions.len()].clone();
            let mut jitter = |v: f64| round((v + rng.uniform(-0.15, 0.15)).clamp(0.05, 0.98), 2);
            let traits = Traits {
                ambition: jitter(base.ambition),
                empathy: jitter(base.empathy),
                paranoia: jitter(base.paranoia),
                resolve: jitter(base.resolve),
                deception: jitter(base.deception),
            };
            let name = generate_name(reg, &mut rng, &mut used);
            let location = rng.pick(locations).clone();
            let secret = generate_secret(&mut rng, &macguffin, &location, &faction);
            let x_slot = -1.8 + (idx % 3) as f64 * 1.8;
            let z_slot = 7.5 + (idx / 3) as f64 * 2.2;
            cast.push(Character {
                char_id: idx as u32,
                name,
                archetype: arch_name.clone(),
                faction,
                traits,
                secret,
                status: Status::Active,
                beliefs: Default::default(),
                grudges: Vec::new(),
                world_pos: [round(x_slot, 2), 0.0, round(z_slot, 2)],
            });
        }

        let ids: Vec<u32> = cast.iter().map(|c| c.char_id).collect();
        let graph = RelationshipGraph::random(&ids, &mut rng);
        const ADJECTIVES: [&str; 9] = [
            "Silent",
            "Last",
            "Fractured",
            "Hollow",
            "Cold",
            "Red",
            "Broken",
            "Distant",
            "Glass",
        ];
        const NOUNS: [&str; 9] = [
            "Protocol", "Horizon", "Cinder", "Meridian", "Oath", "Signal", "Archive", "Shadow",
            "Vector",
        ];
        let series_title = format!("{} {}", rng.pick(&ADJECTIVES), rng.pick(&NOUNS));
        let holder = rng.below(cast_count) as u32;
        let faction_power = factions
            .iter()
            .map(|f| (f.clone(), round(rng.uniform(0.35, 0.75), 2)))
            .collect();

        Ok(ContinuityState {
            series_title,
            genre: genre.into(),
            tone: tone.into(),
            environment: genre_cfg.environment,
            palette: genre_cfg.palette.clone(),
            macguffin,
            macguffin_holder: holder,
            episode_number: 0,
            cast,
            graph,
            faction_power,
            open_threads: Vec::new(),
            revealed_secrets: Vec::new(),
            decision_history: Vec::new(),
            episode_summaries: Vec::new(),
            carry_tension: tone_cfg.tension_curve[0],
            carry_mystery: genre_cfg.mystery_bias,
            carry_stakes: 0.35,
        })
    }

    /// Generates one episode, advancing `continuity`.
    pub fn generate_episode(
        &self,
        continuity: &mut ContinuityState,
        format: &str,
        num_beats: Option<usize>,
        seed: u64,
        policy: BranchPolicy,
        overrides: &HashMap<String, usize>,
    ) -> Result<Episode, StoryError> {
        let reg = self.registry;
        let fmt = reg
            .formats
            .get(format)
            .ok_or_else(|| StoryError::UnknownName {
                kind: "format",
                name: format.into(),
            })?;
        let genre_cfg =
            reg.genres
                .get(&continuity.genre)
                .ok_or_else(|| StoryError::BadContinuity {
                    kind: "genre",
                    name: continuity.genre.clone(),
                })?;
        let tone_cfg =
            reg.tones
                .get(&continuity.tone)
                .ok_or_else(|| StoryError::BadContinuity {
                    kind: "tone",
                    name: continuity.tone.clone(),
                })?;
        if continuity.cast.len() < 2 {
            return Err(StoryError::BadContinuity {
                kind: "cast size",
                name: continuity.cast.len().to_string(),
            });
        }

        continuity.episode_number += 1;
        let ep_num = continuity.episode_number;
        let mut rng = Rand::new(seed.wrapping_add(u64::from(ep_num) * 7919));

        let total_beats = num_beats.unwrap_or(fmt.default_beats).max(4);
        let mut locations = genre_cfg.locations.clone();
        rng.shuffle(&mut locations);
        let mut location = locations[0].clone();
        let weather = *rng.pick(&genre_cfg.weather_pool);
        let mut time_phase = rng.uniform(0.15, 0.85);

        let mut tension = continuity.carry_tension;
        let mut mystery = continuity.carry_mystery;
        let mut stakes = continuity.carry_stakes;

        let mut cinema = Cinematographer::new(tone_cfg);
        let acts = &fmt.acts;
        let [t_start, t_peak, t_end] = tone_cfg.tension_curve;

        let mut branch_beats: BTreeSet<usize> = BTreeSet::new();
        if fmt.branch_points > 0 && total_beats >= 6 {
            for k in 1..=fmt.branch_points {
                let idx = ((k as f64 / (fmt.branch_points + 1) as f64) * (total_beats - 1) as f64)
                    as usize;
                branch_beats.insert(idx.clamp(2, total_beats - 2));
            }
        }

        let mut beats: Vec<ShotBeat> = Vec::with_capacity(total_beats);
        let mut choices: Vec<ChoiceNode> = Vec::new();
        let mut last_action: Option<Action> = None;
        let last_denominator = (total_beats - 1).max(1) as f64;

        for idx in 0..total_beats {
            let progress = idx as f64 / last_denominator;
            let act_idx = ((progress * acts.len() as f64) as usize).min(acts.len() - 1);
            let prev_act_idx = if idx > 0 {
                Some(
                    (((idx - 1) as f64 / last_denominator * acts.len() as f64) as usize)
                        .min(acts.len() - 1),
                )
            } else {
                None
            };
            let is_act_start = idx == 0 || Some(act_idx) != prev_act_idx;

            if is_act_start && idx > 0 && rng.chance(0.75) {
                location = locations[act_idx % locations.len()].clone();
                time_phase = (time_phase + rng.uniform(0.12, 0.28)) % 1.0;
            }

            let target_t = if progress < 0.78 {
                t_start + (t_peak - t_start) * ((progress / 0.78) * FRAC_PI_2).sin()
            } else {
                t_peak + (t_end - t_peak) * ((progress - 0.78) / 0.22)
            };

            let mut active: Vec<usize> = continuity
                .cast
                .iter()
                .enumerate()
                .filter(|(_, c)| c.status != Status::Vanished)
                .map(|(i, _)| i)
                .collect();
            if active.len() < 2 {
                active = (0..continuity.cast.len()).collect();
            }
            let speaker_i = *rng.pick(&active);
            let speaker_id = continuity.cast[speaker_i].char_id;
            let mut listener_i = None;
            let mut best_score = f64::MIN;
            for &candidate in active.iter().filter(|&&i| i != speaker_i) {
                let tension_edge = continuity
                    .graph
                    .get(speaker_id, continuity.cast[candidate].char_id)
                    .tension;
                let score = tension_edge + rng.uniform(-0.25, 0.25);
                if score > best_score {
                    best_score = score;
                    listener_i = Some(candidate);
                }
            }
            let listener_i = listener_i.unwrap_or((speaker_i + 1) % continuity.cast.len());
            let listener_id = continuity.cast[listener_i].char_id;

            continuity.cast[speaker_i].world_pos = [-1.65, 0.0, 8.0];
            continuity.cast[listener_i].world_pos = [1.65, 0.0, 8.4];
            let mut present = vec![
                Placement {
                    char_id: speaker_id,
                    pos: continuity.cast[speaker_i].world_pos,
                },
                Placement {
                    char_id: listener_id,
                    pos: continuity.cast[listener_i].world_pos,
                },
            ];
            if active.len() > 2 && rng.chance(0.35) {
                let extras: Vec<usize> = active
                    .iter()
                    .copied()
                    .filter(|&i| i != speaker_i && i != listener_i)
                    .collect();
                let extra_i = *rng.pick(&extras);
                continuity.cast[extra_i].world_pos = [0.15, 0.0, 10.6];
                present.push(Placement {
                    char_id: continuity.cast[extra_i].char_id,
                    pos: continuity.cast[extra_i].world_pos,
                });
            }

            let mut choice_node: Option<ChoiceNode> = None;
            let mut thread_event: Option<String> = None;
            let mut thread_label: Option<String> = None;
            let (action, intent, d_ten, d_mys, d_stk);

            if branch_beats.contains(&idx) {
                let node_id = format!("EP{ep_num}_B{idx}");
                let node = build_branch_choice(
                    &ForkContext {
                        node_id: &node_id,
                        beat_index: idx,
                        speaker: &continuity.cast[speaker_i],
                        listener: &continuity.cast[listener_i],
                        location: &location,
                        macguffin: &continuity.macguffin,
                        policy,
                        override_index: overrides.get(&node_id).copied(),
                    },
                    &mut rng,
                );
                let chosen = node.chosen().clone();
                action = chosen.action_type;
                intent = chosen.intent;
                d_ten = chosen.tension_delta;
                d_mys = -0.06;
                d_stk = chosen.stakes_delta;
                continuity.graph.shift(
                    speaker_id,
                    listener_id,
                    Shift {
                        trust: chosen.trust_delta,
                        tension: chosen.tension_delta,
                        leverage: chosen.leverage_delta,
                        debt: 0.0,
                    },
                );
                continuity.decision_history.push(Decision {
                    episode: ep_num,
                    node_id,
                    stance: chosen.stance,
                    label: chosen.label,
                    consequence: chosen.consequence_summary,
                });
                choices.push(node.clone());
                choice_node = Some(node);
            } else {
                let mut best: Option<(f64, usize)> = None;
                for (op_idx, op) in OPERATORS.iter().enumerate() {
                    let (op_action, _, op_ten, ..) = *op;
                    if idx == 0 && op_action != Action::Establish {
                        continue;
                    }
                    if idx == total_beats - 1
                        && matches!(format, "movie" | "scene")
                        && !matches!(
                            op_action,
                            Action::Resolution | Action::Standoff | Action::Revelation
                        )
                    {
                        continue;
                    }
                    let projected = (tension + op_ten).clamp(0.05, 1.0);
                    let mut score = 1.0 - (projected - target_t).abs();
                    if Some(op_action) == last_action {
                        score -= 0.35;
                    }
                    if op_action == Action::Revelation && mystery < 0.25 {
                        score -= 0.35;
                    }
                    score += rng.uniform(-0.08, 0.08);
                    if best.is_none_or(|(s, _)| score > s) {
                        best = Some((score, op_idx));
                    }
                }
                let (op_action, op_intent, op_ten, op_mys, op_stk) =
                    OPERATORS[best.map_or(0, |b| b.1)];
                action = op_action;
                intent = op_intent;
                d_ten = op_ten;
                d_mys = op_mys;
                d_stk = op_stk;
            }

            last_action = Some(action);
            tension = (tension + d_ten).clamp(0.05, 1.0);
            mystery = (mystery + d_mys).clamp(0.05, 1.0);
            stakes = (stakes + d_stk).clamp(0.10, 1.0);

            let unresolved: Vec<usize> = continuity
                .open_threads
                .iter()
                .enumerate()
                .filter(|(_, t)| !t.resolved)
                .map(|(i, _)| i)
                .collect();
            if idx == 1 && unresolved.len() < 3 {
                let label = format!("missing signal from {location}");
                continuity.open_threads.push(PlotThread {
                    thread_id: format!("T{ep_num}_{idx}"),
                    label: label.clone(),
                    planted_episode: ep_num,
                    planted_beat: idx,
                    urgency: 0.6,
                    resolved: false,
                    payoff_episode: None,
                });
                thread_event = Some(format!("PLANTED: {label}"));
                thread_label = Some(label);
            } else if let Some(&first) = unresolved.first()
                && idx + 3 >= total_beats
                && matches!(
                    action,
                    Action::Revelation | Action::Resolution | Action::Standoff | Action::Betrayal
                )
            {
                let thread = &mut continuity.open_threads[first];
                thread.resolved = true;
                thread.payoff_episode = Some(ep_num);
                thread_event = Some(format!(
                    "PAYOFF (from Ep {}): {}",
                    thread.planted_episode, thread.label
                ));
                thread_label = Some(thread.label.clone());
            }

            match action {
                Action::Betrayal | Action::Standoff => {
                    continuity.graph.shift(
                        speaker_id,
                        listener_id,
                        Shift {
                            trust: -0.24,
                            tension: 0.22,
                            leverage: 0.16,
                            debt: 0.0,
                        },
                    );
                    continuity.macguffin_holder = speaker_id;
                    let listener = &mut continuity.cast[listener_i];
                    if !listener.grudges.contains(&speaker_id) {
                        listener.grudges.push(speaker_id);
                    }
                    if action == Action::Betrayal {
                        listener.status = Status::Compromised;
                    }
                }
                Action::Reconcile => continuity.graph.shift(
                    speaker_id,
                    listener_id,
                    Shift {
                        trust: 0.20,
                        tension: -0.18,
                        ..Shift::default()
                    },
                ),
                Action::Revelation => {
                    if !continuity.revealed_secrets.contains(&speaker_id) {
                        continuity.revealed_secrets.push(speaker_id);
                    }
                    continuity.graph.shift(
                        speaker_id,
                        listener_id,
                        Shift {
                            trust: -0.12,
                            tension: 0.14,
                            ..Shift::default()
                        },
                    );
                }
                Action::Establish
                | Action::Investigate
                | Action::Confrontation
                | Action::Bargain
                | Action::Deception
                | Action::Resolution => {}
            }

            let rel = continuity.graph.get(speaker_id, listener_id);
            let reverse = continuity.graph.get(listener_id, speaker_id);
            let power_diff = rel.leverage - reverse.leverage;
            let speaker = &continuity.cast[speaker_i];
            let listener = &continuity.cast[listener_i];
            let has_grudge =
                speaker.grudges.contains(&listener_id) || listener.grudges.contains(&speaker_id);

            let (line, subtext) = dialogue::synthesize(
                &LineContext {
                    speaker,
                    listener,
                    intent,
                    location: &location,
                    macguffin: &continuity.macguffin,
                    relation: rel,
                    has_grudge,
                    thread_label: thread_label.as_deref(),
                },
                &mut rng,
            );

            let (rig, duration) = cinema.plan_rig(
                &ShotRequest {
                    beat_idx: idx,
                    is_act_start,
                    tension,
                    power_diff,
                    action,
                    speaker_pos: speaker.world_pos,
                    listener_pos: listener.world_pos,
                },
                &mut rng,
            );

            let stage_direction = format!(
                "{} ({}, {}) enters {location} [{}]; {} ({}) reacts.",
                speaker.name,
                speaker.archetype,
                speaker.faction,
                action.label().to_lowercase(),
                listener.name,
                listener.status,
            );

            beats.push(ShotBeat {
                index: idx,
                episode: ep_num,
                act: acts[act_idx].clone(),
                action_type: action,
                location: location.clone(),
                weather,
                time_phase,
                speaker_id,
                listener_id,
                present,
                intent,
                subtext,
                dialogue: line,
                stage_direction,
                tension: round(tension, 3),
                stakes: round(stakes, 3),
                duration_sec: duration,
                camera: rig,
                choice_node,
                thread_event,
            });
        }

        continuity.carry_tension = round((tension * 0.72).clamp(0.25, 0.85), 3);
        continuity.carry_mystery = round((mystery + 0.08).clamp(0.20, 0.95), 3);
        continuity.carry_stakes = round((stakes + 0.06).min(1.0), 3);
        let holder_name = continuity
            .character(continuity.macguffin_holder)
            .map_or("nobody", |c| c.name.as_str())
            .to_string();
        let summary = format!(
            "Episode {ep_num}: Ended at {location} with {holder_name} holding the {} (tension {tension:.2}, {} branch fork(s)).",
            continuity.macguffin,
            choices.len(),
        );
        continuity.episode_summaries.push(summary.clone());

        let title = if format == "season" || ep_num > 1 {
            format!("{} \u{2014} Ep. {ep_num}", continuity.series_title)
        } else {
            continuity.series_title.clone()
        };

        Ok(Episode {
            title,
            series_title: continuity.series_title.clone(),
            episode: ep_num,
            seed,
            format: format.into(),
            genre: continuity.genre.clone(),
            tone: continuity.tone.clone(),
            environment: continuity.environment,
            palette: continuity.palette.clone(),
            macguffin: continuity.macguffin.clone(),
            cast: continuity.cast.clone(),
            beats,
            choices,
            summary,
            open_threads: continuity.open_threads.clone(),
        })
    }

    /// Generates a single episode or a whole season, optionally continuing a
    /// saved world.
    pub fn generate(
        &self,
        params: &StoryParams,
        continuity: Option<ContinuityState>,
    ) -> Result<Story, StoryError> {
        let mut state = match continuity {
            Some(saved) => saved,
            None => {
                self.create_continuity(&params.format, &params.genre, &params.tone, params.seed)?
            }
        };
        let default_eps = self
            .registry
            .formats
            .get(&params.format)
            .map_or(1, |f| f.episodes);
        let count = params.episodes.unwrap_or(default_eps).max(1);
        let mut episodes = Vec::with_capacity(count);
        for _ in 0..count {
            episodes.push(self.generate_episode(
                &mut state,
                &params.format,
                params.beats,
                params.seed,
                params.policy,
                &params.overrides,
            )?);
        }
        // Earlier episodes keep the cast as it stood when they ended; the
        // story's own cast is the final state.
        Ok(Story {
            series_title: state.series_title.clone(),
            seed: params.seed,
            format: params.format.clone(),
            genre: state.genre.clone(),
            tone: state.tone.clone(),
            episodes,
            continuity: state,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn params(format: &str, seed: u64) -> StoryParams {
        StoryParams {
            format: format.into(),
            seed,
            ..StoryParams::default()
        }
    }

    #[test]
    fn every_format_genre_tone_combination_generates() {
        let engine = StoryEngine::new();
        let reg = cinema();
        for format in reg.formats.keys() {
            for genre in reg.genres.keys() {
                for tone in reg.tones.keys() {
                    let story = engine
                        .generate(
                            &StoryParams {
                                format: format.clone(),
                                genre: genre.clone(),
                                tone: tone.clone(),
                                seed: 17,
                                ..StoryParams::default()
                            },
                            None,
                        )
                        .unwrap_or_else(|e| panic!("{format}/{genre}/{tone}: {e}"));
                    assert!(!story.episodes.is_empty());
                    for beat in story.episodes.iter().flat_map(|e| &e.beats) {
                        assert!((1.2..=3.2).contains(&beat.duration_sec));
                        assert!((0.05..=1.0).contains(&beat.tension));
                        assert!(beat.present.len() >= 2);
                    }
                }
            }
        }
    }

    #[test]
    fn seasons_have_continuity_across_episodes() {
        let story = StoryEngine::new()
            .generate(&params("season", 3), None)
            .expect("season");
        assert_eq!(story.episodes.len(), 3);
        assert_eq!(story.continuity.episode_number, 3);
        assert_eq!(story.continuity.episode_summaries.len(), 3);
        assert!(story.episodes[1].title.contains("Ep. 2"));
        assert_eq!(story.episodes[0].beats[0].action_type, Action::Establish);
    }

    #[test]
    fn generation_is_deterministic() {
        let engine = StoryEngine::new();
        let a = engine.generate(&params("movie", 99), None).expect("a");
        let b = engine.generate(&params("movie", 99), None).expect("b");
        let dialogue = |s: &Story| -> Vec<String> {
            s.episodes
                .iter()
                .flat_map(|e| e.beats.iter().map(|b| b.dialogue.clone()))
                .collect()
        };
        assert_eq!(dialogue(&a), dialogue(&b));
        assert_eq!(a.series_title, b.series_title);
        let c = engine.generate(&params("movie", 100), None).expect("c");
        assert_ne!(dialogue(&a), dialogue(&c));
    }

    #[test]
    fn overrides_change_the_chosen_branch() {
        let engine = StoryEngine::new();
        let base = engine
            .generate(&params("cutscene", 21), None)
            .expect("base");
        let node = &base.episodes[0].choices[0];
        let other = (node.chosen_index + 1) % 3;
        let mut p = params("cutscene", 21);
        p.overrides.insert(node.node_id.clone(), other);
        let changed = engine.generate(&p, None).expect("changed");
        assert_eq!(changed.episodes[0].choices[0].chosen_index, other);
        assert_eq!(changed.episodes[0].choices[0].node_id, node.node_id);
    }

    #[test]
    fn saved_worlds_continue_the_series() {
        let engine = StoryEngine::new();
        let first = engine.generate(&params("show", 8), None).expect("first");
        let json = first.continuity.to_json().expect("serialize");
        let restored = ContinuityState::from_json(&json).expect("parse");
        assert_eq!(restored, first.continuity);
        let next = engine
            .generate(&params("show", 8), Some(restored))
            .expect("next");
        assert_eq!(next.episodes[0].episode, 2);
        assert!(next.episodes[0].title.contains("Ep. 2"));
    }

    #[test]
    fn unknown_names_are_reported() {
        let engine = StoryEngine::new();
        let mut p = params("nope", 1);
        assert!(matches!(
            engine.generate(&p, None),
            Err(StoryError::UnknownName { kind: "format", .. })
        ));
        p.format = "scene".into();
        p.genre = "nope".into();
        assert!(matches!(
            engine.generate(&p, None),
            Err(StoryError::UnknownName { kind: "genre", .. })
        ));
    }

    #[test]
    fn placements_record_each_shot_not_the_final_state() {
        let story = StoryEngine::new()
            .generate(&params("show", 4), None)
            .expect("show");
        let beat = &story.episodes[0].beats[0];
        assert_eq!(beat.present[0].pos, [-1.65, 0.0, 8.0]);
        assert_eq!(beat.present[1].pos, [1.65, 0.0, 8.4]);
    }
}
