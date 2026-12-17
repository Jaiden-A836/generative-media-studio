//! Multi-episode continuity, character memory and branching choices.
//!
//! These are the structures that keep a story coherent across episodes:
//! characters with a five-trait vector, a directed relationship graph,
//! Chekhov's-gun plot threads, and algorithmic choice forks with measurable
//! consequences. A [`ContinuityState`] serializes to JSON so a series can be
//! continued later.

use std::collections::BTreeMap;
use std::fmt;

use clap::ValueEnum;
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};

use crate::registry::cinema::Archetype;
use crate::rng::Rand;

/// Five-dimensional personality vector.
pub type Traits = Archetype;

/// Where a character stands in the story.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    #[default]
    Active,
    Compromised,
    Fugitive,
    Injured,
    Vanished,
}

impl fmt::Display for Status {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Active => "active",
            Self::Compromised => "compromised",
            Self::Fugitive => "fugitive",
            Self::Injured => "injured",
            Self::Vanished => "vanished",
        })
    }
}

/// A member of the cast.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Character {
    pub char_id: u32,
    pub name: String,
    pub archetype: String,
    pub faction: String,
    pub traits: Traits,
    pub secret: String,
    #[serde(default)]
    pub status: Status,
    #[serde(default)]
    pub beliefs: IndexMap<String, String>,
    #[serde(default)]
    pub grudges: Vec<u32>,
    #[serde(default = "default_world_pos")]
    pub world_pos: [f64; 3],
}

fn default_world_pos() -> [f64; 3] {
    [0.0, 0.0, 8.0]
}

/// An open narrative loop planted in one beat and paid off later.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlotThread {
    pub thread_id: String,
    pub label: String,
    pub planted_episode: u32,
    pub planted_beat: usize,
    pub urgency: f64,
    #[serde(default)]
    pub resolved: bool,
    #[serde(default)]
    pub payoff_episode: Option<u32>,
}

/// How a branch option approaches the conflict.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Stance {
    Ruthless,
    Diplomatic,
    Deceptive,
}

impl Stance {
    /// Lowercase name.
    pub fn name(self) -> &'static str {
        match self {
            Self::Ruthless => "ruthless",
            Self::Diplomatic => "diplomatic",
            Self::Deceptive => "deceptive",
        }
    }
}

/// What a beat does dramatically; each maps to an [`Intent`] and to deltas
/// in tension, mystery and stakes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Action {
    Establish,
    Investigate,
    Confrontation,
    Bargain,
    Deception,
    Revelation,
    Betrayal,
    Standoff,
    Reconcile,
    Resolution,
}

impl Action {
    /// Upper-case label.
    pub fn label(self) -> &'static str {
        match self {
            Self::Establish => "ESTABLISH",
            Self::Investigate => "INVESTIGATE",
            Self::Confrontation => "CONFRONTATION",
            Self::Bargain => "BARGAIN",
            Self::Deception => "DECEPTION",
            Self::Revelation => "REVELATION",
            Self::Betrayal => "BETRAYAL",
            Self::Standoff => "STANDOFF",
            Self::Reconcile => "RECONCILE",
            Self::Resolution => "RESOLUTION",
        }
    }
}

/// The speech act behind a line of dialogue.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Intent {
    Observe,
    Confront,
    Bargain,
    Deflect,
    Reveal,
    Threaten,
    Plead,
}

/// One choice in a fork.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BranchOption {
    pub option_id: String,
    pub label: String,
    pub stance: Stance,
    pub action_type: Action,
    pub intent: Intent,
    pub tension_delta: f64,
    pub trust_delta: f64,
    pub leverage_delta: f64,
    pub stakes_delta: f64,
    pub consequence_summary: String,
}

/// A fork with its options and the one that was taken.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChoiceNode {
    pub node_id: String,
    pub beat_index: usize,
    pub prompt: String,
    pub options: Vec<BranchOption>,
    pub chosen_index: usize,
}

impl ChoiceNode {
    /// The option that was taken.
    pub fn chosen(&self) -> &BranchOption {
        &self.options[self.chosen_index]
    }
}

/// Decision rule for resolving forks without a human.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, ValueEnum, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BranchPolicy {
    /// Utility score from the speaker's traits.
    #[default]
    Balanced,
    Ruthless,
    Diplomatic,
    Deceptive,
    Random,
}

impl BranchPolicy {
    /// Lowercase name.
    pub fn name(self) -> &'static str {
        match self {
            Self::Balanced => "balanced",
            Self::Ruthless => "ruthless",
            Self::Diplomatic => "diplomatic",
            Self::Deceptive => "deceptive",
            Self::Random => "random",
        }
    }

    /// Every policy, for pickers.
    pub const ALL: [Self; 5] = [
        Self::Balanced,
        Self::Ruthless,
        Self::Diplomatic,
        Self::Deceptive,
        Self::Random,
    ];
}

/// Directed relationship values, each clamped to `[0, 1]`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Edge {
    pub trust: f64,
    pub tension: f64,
    pub leverage: f64,
    pub debt: f64,
}

fn round3(v: f64) -> f64 {
    (v * 1000.0).round() / 1000.0
}

/// Changes to apply to an [`Edge`].
#[derive(Debug, Clone, Copy, Default)]
pub struct Shift {
    pub trust: f64,
    pub tension: f64,
    pub leverage: f64,
    pub debt: f64,
}

/// Directed graph of trust, tension, leverage and debt between characters.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct RelationshipGraph {
    edges: BTreeMap<(u32, u32), Edge>,
}

impl RelationshipGraph {
    /// Randomly initializes every ordered pair.
    pub fn random(char_ids: &[u32], rng: &mut Rand) -> Self {
        let mut edges = BTreeMap::new();
        for &a in char_ids {
            for &b in char_ids {
                if a != b {
                    edges.insert(
                        (a, b),
                        Edge {
                            trust: round3(rng.uniform(0.18, 0.82)),
                            tension: round3(rng.uniform(0.20, 0.72)),
                            leverage: round3(rng.uniform(0.12, 0.88)),
                            debt: round3(rng.uniform(0.00, 0.45)),
                        },
                    );
                }
            }
        }
        Self { edges }
    }

    /// Edge from `a` to `b`. Missing edges read as neutral.
    pub fn get(&self, a: u32, b: u32) -> Edge {
        self.edges.get(&(a, b)).copied().unwrap_or(Edge {
            trust: 0.5,
            tension: 0.3,
            leverage: 0.5,
            debt: 0.0,
        })
    }

    /// Applies `shift` to the edge, creating it if absent.
    pub fn shift(&mut self, a: u32, b: u32, shift: Shift) {
        let edge = self.edges.entry((a, b)).or_insert_with(|| Edge {
            trust: 0.5,
            tension: 0.3,
            leverage: 0.5,
            debt: 0.0,
        });
        let clamp = |v: f64| round3(v.clamp(0.0, 1.0));
        edge.trust = clamp(edge.trust + shift.trust);
        edge.tension = clamp(edge.tension + shift.tension);
        edge.leverage = clamp(edge.leverage + shift.leverage);
        edge.debt = clamp(edge.debt + shift.debt);
    }
}

impl Serialize for RelationshipGraph {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let map: IndexMap<String, Edge> = self
            .edges
            .iter()
            .map(|((a, b), e)| (format!("{a}->{b}"), *e))
            .collect();
        map.serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for RelationshipGraph {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        use serde::de::Error;
        let map = IndexMap::<String, Edge>::deserialize(deserializer)?;
        let mut edges = BTreeMap::new();
        for (key, edge) in map {
            let (a, b) = key
                .split_once("->")
                .ok_or_else(|| D::Error::custom(format!("bad relationship key '{key}'")))?;
            let parse = |s: &str| {
                s.trim()
                    .parse::<u32>()
                    .map_err(|_| D::Error::custom(format!("bad character id in '{key}'")))
            };
            edges.insert((parse(a)?, parse(b)?), edge);
        }
        Ok(Self { edges })
    }
}

/// A recorded fork decision.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Decision {
    pub episode: u32,
    pub node_id: String,
    pub stance: Stance,
    pub label: String,
    pub consequence: String,
}

/// Persistent world state that evolves across a multi-episode season.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ContinuityState {
    pub series_title: String,
    pub genre: String,
    pub tone: String,
    pub environment: crate::registry::cinema::Environment,
    pub palette: String,
    pub macguffin: String,
    pub macguffin_holder: u32,
    pub episode_number: u32,
    pub cast: Vec<Character>,
    pub graph: RelationshipGraph,
    pub faction_power: IndexMap<String, f64>,
    #[serde(default)]
    pub open_threads: Vec<PlotThread>,
    #[serde(default)]
    pub revealed_secrets: Vec<u32>,
    #[serde(default)]
    pub decision_history: Vec<Decision>,
    #[serde(default)]
    pub episode_summaries: Vec<String>,
    #[serde(default = "default_tension")]
    pub carry_tension: f64,
    #[serde(default = "default_mystery")]
    pub carry_mystery: f64,
    #[serde(default = "default_stakes")]
    pub carry_stakes: f64,
}

fn default_tension() -> f64 {
    0.45
}
fn default_mystery() -> f64 {
    0.75
}
fn default_stakes() -> f64 {
    0.40
}

impl ContinuityState {
    /// Serializes to pretty JSON.
    pub fn to_json(&self) -> Result<String, serde_json::Error> {
        serde_json::to_string_pretty(self)
    }

    /// Parses a saved state.
    pub fn from_json(raw: &str) -> Result<Self, serde_json::Error> {
        serde_json::from_str(raw)
    }

    /// Looks up a character by id.
    pub fn character(&self, id: u32) -> Option<&Character> {
        self.cast.iter().find(|c| c.char_id == id)
    }
}

/// Inputs for [`build_branch_choice`].
pub struct ForkContext<'a> {
    pub node_id: &'a str,
    pub beat_index: usize,
    pub speaker: &'a Character,
    pub listener: &'a Character,
    pub location: &'a str,
    pub macguffin: &'a str,
    pub policy: BranchPolicy,
    pub override_index: Option<usize>,
}

/// Synthesizes a three-way choice fork from live state and resolves it.
pub fn build_branch_choice(ctx: &ForkContext<'_>, rng: &mut Rand) -> ChoiceNode {
    let ForkContext {
        node_id,
        speaker,
        listener,
        location,
        macguffin,
        ..
    } = *ctx;
    let option = |suffix: &str,
                  label: String,
                  stance: Stance,
                  action_type: Action,
                  intent: Intent,
                  deltas: [f64; 4],
                  consequence_summary: String| BranchOption {
        option_id: format!("{node_id}_{suffix}"),
        label,
        stance,
        action_type,
        intent,
        tension_delta: deltas[0],
        trust_delta: deltas[1],
        leverage_delta: deltas[2],
        stakes_delta: deltas[3],
        consequence_summary,
    };
    let options = vec![
        option(
            "A",
            format!("Seize the {macguffin} and corner {}", listener.name),
            Stance::Ruthless,
            Action::Betrayal,
            Intent::Threaten,
            [0.22, -0.30, 0.25, 0.18],
            format!(
                "{} takes control of the {macguffin}; {} becomes an enemy.",
                speaker.name, listener.name
            ),
        ),
        option(
            "B",
            format!("Broker a fragile truce with {}", listener.name),
            Stance::Diplomatic,
            Action::Bargain,
            Intent::Bargain,
            [-0.10, 0.22, 0.04, 0.06],
            format!(
                "{} and {} form an uneasy pact at {location}.",
                speaker.name, listener.name
            ),
        ),
        option(
            "C",
            format!("Leak {}'s secret to shift the balance", listener.name),
            Stance::Deceptive,
            Action::Revelation,
            Intent::Reveal,
            [0.16, -0.18, 0.20, 0.14],
            format!("Hidden truth detonates in {location}, fracturing faction loyalties."),
        ),
    ];

    let chosen_index = match ctx.override_index {
        Some(i) if i < options.len() => i,
        _ => match ctx.policy {
            BranchPolicy::Ruthless => 0,
            BranchPolicy::Diplomatic => 1,
            BranchPolicy::Deceptive => 2,
            BranchPolicy::Random => rng.below(options.len()),
            BranchPolicy::Balanced => {
                let t = &speaker.traits;
                let scores = [
                    t.ambition + t.resolve - t.empathy,
                    t.empathy * 1.4 - t.paranoia * 0.5,
                    t.deception * 1.3 + t.paranoia * 0.4,
                ];
                let mut best = 0;
                let mut best_score = f64::MIN;
                for (i, score) in scores.iter().enumerate() {
                    let noisy = score + rng.uniform(-0.15, 0.15);
                    if noisy > best_score {
                        best_score = noisy;
                        best = i;
                    }
                }
                best
            }
        },
    };

    ChoiceNode {
        node_id: node_id.to_string(),
        beat_index: ctx.beat_index,
        prompt: format!(
            "{} faces a split-second decision over the {macguffin} at {location}:",
            speaker.name
        ),
        options,
        chosen_index,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn character(id: u32, name: &str, traits: Traits) -> Character {
        Character {
            char_id: id,
            name: name.into(),
            archetype: "guardian".into(),
            faction: "Order".into(),
            traits,
            secret: "hid the key".into(),
            status: Status::Active,
            beliefs: IndexMap::new(),
            grudges: vec![],
            world_pos: [0.0, 0.0, 8.0],
        }
    }

    fn traits(ambition: f64, empathy: f64, paranoia: f64, resolve: f64, deception: f64) -> Traits {
        Traits {
            ambition,
            empathy,
            paranoia,
            resolve,
            deception,
        }
    }

    #[test]
    fn graph_shift_clamps_and_roundtrips() {
        let mut rng = Rand::new(1);
        let mut graph = RelationshipGraph::random(&[0, 1, 2], &mut rng);
        graph.shift(
            0,
            1,
            Shift {
                trust: 5.0,
                tension: -5.0,
                ..Shift::default()
            },
        );
        let edge = graph.get(0, 1);
        assert_eq!(edge.trust, 1.0);
        assert_eq!(edge.tension, 0.0);
        let json = serde_json::to_string(&graph).expect("serialize");
        assert!(json.contains("\"0->1\""));
        let back: RelationshipGraph = serde_json::from_str(&json).expect("parse");
        assert_eq!(back, graph);
        assert!(serde_json::from_str::<RelationshipGraph>("{\"nope\":{}}").is_err());
    }

    #[test]
    fn policies_pick_expected_options() {
        let speaker = character(0, "Ka", traits(0.9, 0.1, 0.5, 0.9, 0.2));
        let listener = character(1, "Ve", traits(0.3, 0.9, 0.2, 0.5, 0.2));
        let mut rng = Rand::new(4);
        for (policy, expected) in [
            (BranchPolicy::Ruthless, 0),
            (BranchPolicy::Diplomatic, 1),
            (BranchPolicy::Deceptive, 2),
        ] {
            let node = build_branch_choice(
                &ForkContext {
                    node_id: "N",
                    beat_index: 3,
                    speaker: &speaker,
                    listener: &listener,
                    location: "Dock",
                    macguffin: "key",
                    policy,
                    override_index: None,
                },
                &mut rng,
            );
            assert_eq!(node.chosen_index, expected);
            assert_eq!(node.options.len(), 3);
        }
        let balanced = build_branch_choice(
            &ForkContext {
                node_id: "N",
                beat_index: 3,
                speaker: &speaker,
                listener: &listener,
                location: "Dock",
                macguffin: "key",
                policy: BranchPolicy::Balanced,
                override_index: None,
            },
            &mut rng,
        );
        assert_eq!(
            balanced.chosen_index, 0,
            "ambitious, resolute speaker should be ruthless"
        );
        let overridden = build_branch_choice(
            &ForkContext {
                node_id: "N",
                beat_index: 3,
                speaker: &speaker,
                listener: &listener,
                location: "Dock",
                macguffin: "key",
                policy: BranchPolicy::Ruthless,
                override_index: Some(2),
            },
            &mut rng,
        );
        assert_eq!(overridden.chosen_index, 2);
    }

    #[test]
    fn status_serializes_lowercase() {
        let json = serde_json::to_string(&Status::Compromised).expect("serialize");
        assert_eq!(json, "\"compromised\"");
        assert_eq!(Status::Fugitive.to_string(), "fugitive");
    }
}
