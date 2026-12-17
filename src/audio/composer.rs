//! Song-level composition: form, harmony, melody, lyrics and layering.
//!
//! The composer plans a form (intro, verse, chorus, bridge and so on), writes
//! a progression and melody for each kind of section, and reuses them where a
//! listener expects repetition: every chorus carries the same hook, verses
//! share a tune with new words. Layers enter and leave per section, so the
//! arrangement builds instead of looping.

use std::collections::HashMap;

use super::Instrument;
use super::fx::FxKind;
use super::lyrics::LyricWriter;
use super::palette::{PaletteRequest, choose};
use super::pattern::{
    BarCtx, BassStyle, ChordVoicing, CompStyle, DrumStyle, StringStyle, emit_arp, emit_bass,
    emit_brass, emit_comp, emit_drums, emit_strings,
};
use super::phonetics::{Syllable, word_syllables};
use super::score::{
    Bar, ChoirNote, FxEvent, LyricLine, Note, Palette, Score, Section, SungNote, VocalStyle,
};
use crate::registry::audio::{AudioRegistry, Feeling, Groove, Region, Theme};
use crate::rng::Rand;

pub use super::score::{Bar as BarInfo, Section as SectionKind};

/// The overall shape of a piece: song, electronic or cinematic.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FormStyle {
    Song,
    Electronic,
    Cinematic,
}

/// The section type whose chord progression is being chosen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum ProgKind {
    Verse,
    Pre,
    Chorus,
    Bridge,
}

/// One melody note with its scale degree, start beat and length.
#[derive(Debug, Clone, Copy)]
struct MelNote {
    beat: f64,
    len: f64,
    degree: i32,
}

/// One section of the arrangement with its length, energy and transition strength.
#[derive(Debug, Clone)]
struct Plan {
    section: Section,
    bars: usize,
    energy: f64,
    variant: usize,
    trans: f64,
}

/// What the lead part plays in a section: a riff, a sparse riff, a counter-melody or the melody.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LeadRole {
    Riff,
    RiffSparse,
    Counter,
    Melody,
}

/// Which parts play in a section.
struct Layers {
    drums: DrumStyle,
    bass: Option<BassStyle>,
    pad: bool,
    comp: CompStyle,
    arp: bool,
    lead: LeadRole,
    strings: Option<StringStyle>,
    brass: bool,
    vocals: bool,
    choir: bool,
}

/// One chord of a progression as a scale degree, with an option for a coloured chord.
#[derive(Debug, Clone)]
struct ChordSlot {
    degree: i32,
    color: bool,
}

const CLASSIC: [[i32; 4]; 10] = [
    [0, 4, 5, 3],
    [0, 5, 3, 4],
    [5, 3, 0, 4],
    [0, 3, 5, 4],
    [0, 3, 4, 3],
    [5, 4, 3, 4],
    [0, 2, 3, 4],
    [0, 5, 1, 4],
    [0, 6, 5, 4],
    [3, 0, 4, 5],
];

/// Finds the chord tone nearest to a note.
fn nearest_chord_tone(target: i32, chord: &[i32], scale_len: i32) -> i32 {
    let mut best = chord[0];
    let mut best_dist = i32::MAX;
    for &tone in chord {
        for shift in [-scale_len * 2, -scale_len, 0, scale_len, scale_len * 2] {
            let dist = (target - (tone + shift)).abs();
            if dist < best_dist {
                best_dist = dist;
                best = tone + shift;
            }
        }
    }
    best
}

/// Maps a vowel letter to the phoneme used when singing it.
fn vowel_symbol(vowel: &str) -> &'static str {
    match vowel.to_ascii_uppercase().as_str() {
        "OH" | "OW" => "OW",
        "EE" | "IY" => "IY",
        "OO" | "UW" => "UW",
        "EH" => "EH",
        "AY" | "EY" => "EY",
        "IH" => "IH",
        "AW" | "AO" => "AO",
        _ => "AA",
    }
}

/// Chooses progression, melody, lyrics and layering for one piece.
pub struct Composer {
    registry: &'static AudioRegistry,
    feeling: &'static Feeling,
    theme: &'static Theme,
    region: &'static Region,
    pub scale_name: String,
    scale: &'static [i32],
    root: i32,
    matrix: &'static [Vec<(i32, f64)>],
    pub groove_name: String,
    pub groove: &'static Groove,
    primary_contour: &'static [i32],
    secondary_contour: &'static [i32],
    pub swing: f64,
    vowels: Vec<&'static str>,
    full_random: bool,
    chip: bool,
    form: FormStyle,
    rng: Rand,
    prev_voiced: Vec<f64>,
    trans: f64,
}

impl Composer {
    /// Builds a composer; the same `rng` state always yields the same piece.
    pub fn new(
        registry: &'static AudioRegistry,
        feeling: &'static Feeling,
        theme: &'static Theme,
        region: &'static Region,
        mut rng: Rand,
        full_random: bool,
        chip: bool,
    ) -> Self {
        let scale_name = if let Some(name) = &region.scale_override {
            name.clone()
        } else if full_random && rng.chance(0.35) {
            let names: Vec<&String> = registry.scales.keys().collect();
            (*rng.pick(&names)).clone()
        } else {
            feeling.scale.clone()
        };
        let scale = registry.scales[&scale_name].as_slice();

        let [low, high] = feeling.root_range;
        let root = if full_random {
            rng.int(i64::from(low) - 2, i64::from(high) + 2) as i32
        } else {
            rng.int(i64::from(low), i64::from(high)) as i32
        };

        let matrix_name = if full_random && rng.chance(0.4) {
            let names: Vec<&String> = registry.markov.keys().collect();
            (*rng.pick(&names)).clone()
        } else {
            feeling.matrix.clone()
        };
        let matrix = registry.markov[&matrix_name].as_slice();

        let groove_name = if let (Some(bias), true) = (&region.groove_bias, rng.chance(0.70)) {
            bias.clone()
        } else if let (Some(hint), true) = (&theme.groove_hint, rng.chance(0.65)) {
            hint.clone()
        } else if full_random {
            let names: Vec<&String> = registry.grooves.keys().collect();
            (*rng.pick(&names)).clone()
        } else {
            rng.pick(&feeling.grooves).clone()
        };
        let groove = &registry.grooves[&groove_name];

        let contour_names: Vec<&String> = if full_random {
            registry.contours.keys().collect()
        } else {
            feeling.contours.iter().collect()
        };
        let primary_contour = registry.contours[*rng.pick(&contour_names)].as_slice();
        let all_contours: Vec<&String> = registry.contours.keys().collect();
        let secondary_contour = registry.contours[*rng.pick(&all_contours)].as_slice();

        let base_swing = if full_random {
            rng.uniform(0.0, 0.16)
        } else {
            0.02
        };
        let swing = (base_swing + region.swing_offset).min(0.22);
        let vowel_pool = region.vowels.as_ref().unwrap_or(&feeling.vowels);
        let vowels = vowel_pool.iter().map(|v| vowel_symbol(v)).collect();

        let kick_quarters = [0, 4, 8, 12].iter().all(|s| groove.kick[*s] != 0);
        let form = if matches!(theme.synth_mode.as_str(), "imax_brass" | "woodland_drone")
            || theme.parts.iter().any(|p| p == "orchestral") && !kick_quarters
        {
            FormStyle::Cinematic
        } else if kick_quarters
            || matches!(theme.synth_mode.as_str(), "djent_chainsaw" | "bot_vocoder")
        {
            FormStyle::Electronic
        } else {
            FormStyle::Song
        };

        Self {
            registry,
            feeling,
            theme,
            region,
            scale_name,
            scale,
            root,
            matrix,
            groove_name,
            groove,
            primary_contour,
            secondary_contour,
            swing,
            vowels,
            full_random,
            chip,
            form,
            rng,
            prev_voiced: Vec::new(),
            trans: 0.0,
        }
    }

    /// Returns the number of notes in the scale.
    fn scale_len(&self) -> i32 {
        self.scale.len() as i32
    }

    /// Converts a scale degree to a MIDI note number.
    fn degree_midi(&self, degree: i32, octave: i32) -> f64 {
        let len = self.scale_len();
        let oct = degree.div_euclid(len);
        let idx = degree.rem_euclid(len) as usize;
        f64::from(self.root + self.scale[idx] + (oct + octave) * 12) + self.trans
    }

    /// Folds a note into a playable range by octaves.
    fn fold(mut midi: f64, low: f64, high: f64) -> f64 {
        while midi > high {
            midi -= 12.0;
        }
        while midi < low {
            midi += 12.0;
        }
        midi
    }

    /// Picks the next scale degree in a melody from the previous one.
    fn next_degree(&mut self, current: i32) -> i32 {
        let len = self.scale_len();
        let row = &self.matrix[current.rem_euclid(7) as usize];
        let threshold = self.rng.unit();
        let mut cumulative = 0.0;
        for &(degree, probability) in row {
            cumulative += probability;
            if threshold <= cumulative {
                return degree.rem_euclid(len);
            }
        }
        row[row.len() - 1].0.rem_euclid(len)
    }

    /// Chooses the sections, their lengths and their layering for the piece.
    fn plan_form(&mut self, total: usize) -> Vec<Plan> {
        use Section::*;
        let kinds: Vec<Section> = match (self.form, total) {
            (_, 0..=4) => vec![Main],
            (FormStyle::Song, 5..=8) => vec![Intro, Chorus],
            (FormStyle::Song, 9..=14) => vec![Intro, Verse, Chorus, Outro],
            (FormStyle::Song, 15..=22) => vec![Intro, Verse, Chorus, Bridge, Chorus, Outro],
            (FormStyle::Song, 23..=34) => {
                vec![Intro, Verse, PreChorus, Chorus, Verse, Chorus, Outro]
            }
            (FormStyle::Song, _) => vec![
                Intro, Verse, PreChorus, Chorus, Verse, PreChorus, Chorus, Bridge, Chorus, Outro,
            ],
            (FormStyle::Electronic, 5..=8) => vec![Intro, Drop],
            (FormStyle::Electronic, 9..=16) => vec![Intro, Build, Drop, Outro],
            (FormStyle::Electronic, 17..=28) => vec![Intro, Build, Drop, Break, Drop, Outro],
            (FormStyle::Electronic, _) => {
                vec![Intro, Verse, Build, Drop, Break, Build, Drop, Outro]
            }
            (FormStyle::Cinematic, 5..=8) => vec![Intro, Climax],
            (FormStyle::Cinematic, 9..=16) => vec![Intro, Build, Climax, Outro],
            (FormStyle::Cinematic, 17..=28) => {
                vec![Intro, Verse, Build, Climax, Bridge, Climax, Outro]
            }
            (FormStyle::Cinematic, _) => {
                vec![Intro, Verse, Build, Climax, Bridge, Build, Climax, Outro]
            }
        };
        let weight = |s: Section| match s {
            Intro | Outro | PreChorus | Break | Build => 1.0,
            Bridge => 1.5,
            Main => 1.0,
            _ => 2.0,
        };
        let total_weight: f64 = kinds.iter().map(|k| weight(*k)).sum();
        let mut bars: Vec<usize> = kinds
            .iter()
            .map(|k| ((total as f64 * weight(*k) / total_weight).floor() as usize).max(1))
            .collect();
        let fractions: Vec<f64> = kinds
            .iter()
            .map(|k| {
                let ideal = total as f64 * weight(*k) / total_weight;
                ideal - ideal.floor()
            })
            .collect();
        while bars.iter().sum::<usize>() > total {
            let (idx, _) = bars
                .iter()
                .enumerate()
                .max_by_key(|(_, b)| **b)
                .unwrap_or((0, &1));
            if bars[idx] <= 1 {
                break;
            }
            bars[idx] -= 1;
        }
        let mut order: Vec<usize> = (0..kinds.len()).collect();
        order.sort_by(|a, b| fractions[*b].total_cmp(&fractions[*a]));
        let mut cursor = 0;
        while bars.iter().sum::<usize>() < total {
            bars[order[cursor % order.len()]] += 1;
            cursor += 1;
        }

        let last_peak = kinds.iter().rposition(|k| k.is_peak());
        let key_change = kinds.len() > 4 && self.rng.chance(0.3);
        let mut seen: HashMap<Section, usize> = HashMap::new();
        kinds
            .iter()
            .enumerate()
            .map(|(idx, section)| {
                let variant = *seen.entry(*section).and_modify(|v| *v += 1).or_insert(0);
                let base = match section {
                    Intro => 0.55,
                    Verse => 0.72,
                    PreChorus => 0.86,
                    Chorus | Drop | Climax => 1.0,
                    Bridge => 0.68,
                    Break => 0.5,
                    Build => 0.86,
                    Outro => 0.6,
                    Main => 0.95,
                };
                let jitter = self.rng.uniform(-0.03, 0.03);
                let late = if Some(idx) == last_peak { 0.04 } else { 0.0 };
                let after_key = key_change && last_peak.is_some_and(|p| idx >= p);
                Plan {
                    section: *section,
                    bars: bars[idx],
                    energy: (base + jitter + late).clamp(0.3, 1.05),
                    variant,
                    trans: if after_key { 2.0 } else { 0.0 },
                }
            })
            .collect()
    }

    /// Builds the chord progression for a section.
    fn progression(&mut self, kind: ProgKind) -> Vec<ChordSlot> {
        let len = self.scale_len();
        let classic_chance = if self.feeling.dissonance < 0.25 {
            0.6
        } else {
            0.3
        };
        let mut degrees: Vec<i32> = if len == 7 && self.rng.chance(classic_chance) {
            let mut p = *self.rng.pick(&CLASSIC);
            if kind == ProgKind::Pre {
                p = [3, 3, 4, 4];
            }
            if kind == ProgKind::Bridge {
                p.rotate_left(self.rng.below(3) + 1);
            }
            p.to_vec()
        } else {
            let mut d = match kind {
                ProgKind::Verse => 0,
                ProgKind::Chorus => *self.rng.pick(&[0, 3, 5 % len]),
                ProgKind::Bridge => *self.rng.pick(&[5 % len, 3, 1]),
                ProgKind::Pre => *self.rng.pick(&[3, 5 % len]),
            };
            let mut out = vec![d];
            for _ in 0..3 {
                d = self.next_degree(d);
                out.push(d);
            }
            out
        };
        for d in &mut degrees {
            *d = d.rem_euclid(len);
        }
        if matches!(kind, ProgKind::Pre | ProgKind::Bridge) {
            degrees[3] = 4 % len;
        }
        let color_chance = (self.feeling.dissonance + 0.1).min(0.7);
        degrees
            .into_iter()
            .map(|degree| ChordSlot {
                degree,
                color: self.rng.chance(color_chance),
            })
            .collect()
    }

    /// Spreads a chord over the register for a part.
    fn voicing(&mut self, slot: &ChordSlot, next: &ChordSlot) -> ChordVoicing {
        let mut tones = vec![slot.degree, slot.degree + 2, slot.degree + 4];
        if slot.color {
            tones.push(slot.degree + 6);
        }
        let mut base: Vec<f64> = tones.iter().map(|d| self.degree_midi(*d, 1)).collect();
        base.sort_by(f64::total_cmp);
        let target = 64.0 + self.trans;
        let prev_centroid = if self.prev_voiced.is_empty() {
            None
        } else {
            Some(self.prev_voiced.iter().sum::<f64>() / self.prev_voiced.len() as f64)
        };
        let mut best: Option<(f64, Vec<f64>)> = None;
        for inversion in 0..base.len() {
            let mut voiced = base.clone();
            for v in voiced.iter_mut().take(inversion) {
                *v += 12.0;
            }
            for shift in [-12.0, 0.0, 12.0] {
                let candidate: Vec<f64> = voiced.iter().map(|m| m + shift).collect();
                let centroid = candidate.iter().sum::<f64>() / candidate.len() as f64;
                let mut cost = (centroid - target).abs() * 0.4;
                if let Some(prev) = prev_centroid {
                    cost += (centroid - prev).abs();
                }
                if best.as_ref().is_none_or(|(c, _)| cost < *c) {
                    let mut sorted = candidate;
                    sorted.sort_by(f64::total_cmp);
                    best = Some((cost, sorted));
                }
            }
        }
        let midis = best.map_or(base, |(_, v)| v);
        self.prev_voiced = midis.clone();

        let (low, high) = (31.0 + self.trans, 46.0 + self.trans);
        let bass = Self::fold(self.degree_midi(slot.degree, -1), low, high);
        let fifth = Self::fold(
            self.degree_midi(slot.degree + 4, -1),
            bass + 3.0,
            bass + 9.5,
        );
        let third = Self::fold(
            self.degree_midi(slot.degree + 2, -1),
            bass + 2.0,
            bass + 6.0,
        );
        let next_bass = Self::fold(self.degree_midi(next.degree, -1), low, high);
        let below = Self::fold(
            self.degree_midi(next.degree - 1, -1),
            next_bass - 4.0,
            next_bass - 1.0,
        );
        ChordVoicing {
            degree: slot.degree,
            midis,
            bass,
            fifth,
            walk: [bass, third, fifth, below],
        }
    }

    /// Chooses a rhythm cell for the melody.
    fn rhythm_cell(&mut self, dense: bool) -> Vec<(f64, f64)> {
        let candidates: Vec<&Vec<(f64, f64)>> = self
            .registry
            .phrase_rhythms
            .iter()
            .filter(|c| {
                if dense {
                    c.len() >= 3
                } else {
                    (2..=5).contains(&c.len())
                }
            })
            .collect();
        if candidates.is_empty() {
            return vec![(0.0, 1.8), (2.0, 1.8)];
        }
        (*self.rng.pick(&candidates)).clone()
    }

    /// Writes a melody over a progression, with the hook repeating in each chorus.
    fn melody(
        &mut self,
        prog: &[ChordSlot],
        bars: usize,
        dense: bool,
        contour: &[i32],
    ) -> Vec<Vec<MelNote>> {
        let len = self.scale_len();
        let cell_a = self.rhythm_cell(dense);
        let cell_b = self.rhythm_cell(dense);
        let cell_c = self.rhythm_cell(dense);
        let rise = *self.rng.pick(&[1, 1, 2, -1]);
        let mut prev = len + 2;
        let mut out = Vec::with_capacity(bars);
        for bar in 0..bars {
            let slot = &prog[bar % prog.len()];
            let tones = [slot.degree, slot.degree + 2, slot.degree + 4];
            let last = bar + 1 == bars;
            let cell = if last && bars > 1 {
                &cell_c
            } else if bar % 4 == 2 {
                &cell_b
            } else {
                &cell_a
            };
            let seq_shift = match bar % 4 {
                1 => rise,
                2 => 0,
                3 => 0,
                _ => 0,
            };
            let mut notes = Vec::new();
            let anchor = slot.degree + len;
            for (k, &(beat, dur)) in cell.iter().enumerate() {
                let offset = contour[(k + bar) % contour.len()];
                let candidate = anchor + offset + seq_shift;
                let frac = beat.rem_euclid(1.0);
                let strong = frac < 0.05;
                let mut degree = if strong || self.rng.chance(0.55) {
                    nearest_chord_tone(candidate, &tones, len)
                } else {
                    candidate
                };
                while degree < slot.degree + len - 2 {
                    degree += len;
                }
                while degree > slot.degree + len + 8 {
                    degree -= len;
                }
                let limit = if k == 0 { 4 } else { 3 };
                if (degree - prev).abs() > limit {
                    degree = prev + (degree - prev).signum() * limit;
                }
                prev = degree;
                notes.push(MelNote {
                    beat,
                    len: dur * 0.94,
                    degree,
                });
            }
            if last
                && bars > 1
                && let Some(final_note) = notes.last_mut()
            {
                let target = nearest_chord_tone(final_note.degree, &tones, len);
                final_note.degree = target;
                final_note.len = (3.95 - final_note.beat).max(0.5);
                prev = target;
            }
            out.push(notes);
        }
        out
    }

    /// Writes a short repeating riff that is separate from the melody.
    fn riff(&mut self) -> Vec<(f64, f64, i32)> {
        let grid = [0usize, 2, 3, 4, 6, 7, 8, 10, 11, 12, 14];
        let count = self.rng.int(3, 6) as usize;
        let mut steps = vec![if self.rng.chance(0.6) { 0 } else { 2 }];
        while steps.len() < count {
            let pick = *self.rng.pick(&grid);
            if !steps.contains(&pick) {
                steps.push(pick);
            }
        }
        steps.sort_unstable();
        let mut offsets = Vec::new();
        let mut last = 0;
        for (k, step) in steps.iter().enumerate() {
            let pool: &[i32] = if step % 4 == 0 {
                &[0, 2, 4, 0, 4]
            } else {
                &[-1, 1, 3, 5, 2, 4]
            };
            let mut off = *self.rng.pick(pool);
            if k > 0 && off == last {
                off += 1;
            }
            last = off;
            offsets.push(off);
        }
        if let Some(final_off) = offsets.last_mut() {
            *final_off = *self.rng.pick(&[0, 2, 4]);
        }
        steps
            .iter()
            .enumerate()
            .map(|(k, step)| {
                let next = steps.get(k + 1).copied().unwrap_or(16);
                let len = ((next - step) as f64 * 0.25 * 0.9).clamp(0.2, 1.5);
                (*step as f64 * 0.25, len, offsets[k])
            })
            .collect()
    }

    /// Picks a bass style for the piece.
    fn pick_bass(&mut self, busy: bool) -> BassStyle {
        let name = self.groove_name.as_str();
        let pool: &[BassStyle] = if name.contains("jazz") || name.contains("swing") {
            &[BassStyle::Walking, BassStyle::RootFifth]
        } else if name.contains("dnb") || name.contains("neurofunk") || name.contains("breakcore") {
            &[BassStyle::Sync, BassStyle::Sixteenths]
        } else if name.contains("four_on_floor")
            || name.contains("house")
            || name.contains("trance")
        {
            if busy {
                &[BassStyle::Offbeat, BassStyle::Eighths, BassStyle::Octaves]
            } else {
                &[BassStyle::Offbeat, BassStyle::Sustain]
            }
        } else if name.contains("metal") || name.contains("gabber") || name.contains("djent") {
            &[BassStyle::Sixteenths, BassStyle::Eighths]
        } else if busy {
            &[
                BassStyle::Sync,
                BassStyle::Eighths,
                BassStyle::RootFifth,
                BassStyle::Octaves,
            ]
        } else {
            &[BassStyle::Sustain, BassStyle::RootFifth, BassStyle::Sync]
        };
        *self.rng.pick(pool)
    }

    /// Decides which parts play in each section.
    fn layers(&self, plan: &Plan, style: &SongStyle, vocals_present: bool) -> Layers {
        let dense_drums = if style.half_time_verse {
            DrumStyle::Half
        } else {
            DrumStyle::Full
        };
        let melodic_lead = !vocals_present;
        match plan.section {
            Section::Intro => Layers {
                drums: if plan.variant == 0 && self.form != FormStyle::Cinematic {
                    DrumStyle::Hats
                } else {
                    DrumStyle::Silent
                },
                bass: None,
                pad: true,
                comp: CompStyle::None,
                arp: true,
                lead: LeadRole::RiffSparse,
                strings: Some(StringStyle::Sustain),
                brass: false,
                vocals: false,
                choir: false,
            },
            Section::Verse => Layers {
                drums: dense_drums,
                bass: Some(style.verse_bass),
                pad: true,
                comp: style.comp_verse,
                arp: plan.variant > 0 && !style.comp_verse.eq(&CompStyle::None),
                lead: if plan.variant == 0 {
                    LeadRole::Counter
                } else {
                    LeadRole::RiffSparse
                },
                strings: Some(StringStyle::Sustain),
                brass: false,
                vocals: true,
                choir: false,
            },
            Section::PreChorus => Layers {
                drums: DrumStyle::Build,
                bass: Some(BassStyle::Eighths),
                pad: true,
                comp: CompStyle::Pump,
                arp: false,
                lead: LeadRole::Counter,
                strings: Some(StringStyle::Ostinato8),
                brass: false,
                vocals: true,
                choir: false,
            },
            Section::Chorus | Section::Drop | Section::Climax | Section::Main => Layers {
                drums: DrumStyle::Full,
                bass: Some(style.chorus_bass),
                pad: true,
                comp: style.comp_chorus,
                arp: true,
                lead: if melodic_lead {
                    LeadRole::Melody
                } else {
                    LeadRole::Riff
                },
                strings: Some(if self.theme.synth_mode == "imax_brass" {
                    StringStyle::Ostinato16
                } else {
                    style.chorus_strings
                }),
                brass: true,
                vocals: true,
                choir: true,
            },
            Section::Bridge => Layers {
                drums: if plan.variant == 0 {
                    DrumStyle::Half
                } else {
                    DrumStyle::Light
                },
                bass: Some(BassStyle::Sustain),
                pad: true,
                comp: CompStyle::Strum,
                arp: false,
                lead: if melodic_lead {
                    LeadRole::Melody
                } else {
                    LeadRole::Counter
                },
                strings: Some(StringStyle::Sustain),
                brass: false,
                vocals: true,
                choir: false,
            },
            Section::Break => Layers {
                drums: DrumStyle::Break,
                bass: None,
                pad: true,
                comp: CompStyle::None,
                arp: true,
                lead: LeadRole::Riff,
                strings: Some(StringStyle::Sustain),
                brass: false,
                vocals: false,
                choir: true,
            },
            Section::Build => Layers {
                drums: DrumStyle::Build,
                bass: Some(BassStyle::Eighths),
                pad: true,
                comp: CompStyle::Pump,
                arp: true,
                lead: LeadRole::RiffSparse,
                strings: Some(StringStyle::Ostinato8),
                brass: false,
                vocals: false,
                choir: false,
            },
            Section::Outro => Layers {
                drums: DrumStyle::Light,
                bass: Some(BassStyle::Sustain),
                pad: true,
                comp: CompStyle::None,
                arp: true,
                lead: LeadRole::RiffSparse,
                strings: Some(StringStyle::Sustain),
                brass: false,
                vocals: false,
                choir: true,
            },
        }
    }

    /// Splits a word into its syllables for singing.
    fn syllables_of(text: &str) -> Vec<Syllable> {
        text.split_whitespace()
            .flat_map(|w| word_syllables(w.trim_matches(|c: char| !c.is_alphabetic())))
            .collect()
    }

    /// Composes the whole piece for `total_bars` using the `active` stems.
    pub fn compose(&mut self, total_bars: usize, active: &[Instrument]) -> Score {
        let total_bars = total_bars.max(2);
        let has = |i: Instrument| active.contains(&i);
        let len = self.scale_len();
        let plan = self.plan_form(total_bars);

        let flavor = self
            .theme
            .lyric
            .clone()
            .unwrap_or_else(|| self.feeling.lyric.clone());
        let mut writer = LyricWriter::new(&flavor, Rand::new(self.rng.next_u64()));
        let title = writer.title();

        let mut palette_rng = Rand::new(self.rng.next_u64());
        let orchestral_theme = self.theme.parts.iter().any(|p| p == "orchestral");
        let palette: Palette = choose(
            &PaletteRequest {
                synth_mode: &self.theme.synth_mode,
                region_lead: self.region.lead.as_deref(),
                region_kit: self.region.kit.as_deref(),
                chip_quality: self.chip,
                feeling_brightness: self.feeling.brightness,
                lyric_flavor: &flavor,
                has_vocals: has(Instrument::Vocals),
                orchestral_theme,
                full_random: self.full_random,
            },
            &mut palette_rng,
        );

        let style = SongStyle {
            verse_bass: self.pick_bass(false),
            chorus_bass: self.pick_bass(true),
            comp_verse: *self.rng.pick(&[
                CompStyle::Strum,
                CompStyle::Broken,
                CompStyle::Stabs,
                CompStyle::None,
            ]),
            comp_chorus: *self
                .rng
                .pick(&[CompStyle::Stabs, CompStyle::Pump, CompStyle::Broken]),
            stab_steps: self
                .rng
                .pick(&[
                    vec![2, 6, 10, 14],
                    vec![3, 6, 10, 13],
                    vec![0, 3, 8, 11],
                    vec![2, 5, 10, 13],
                ])
                .clone(),
            half_time_verse: self.rng.chance(0.3),
            chorus_strings: *self.rng.pick(&[
                StringStyle::Sustain,
                StringStyle::Ostinato8,
                StringStyle::Ostinato16,
            ]),
        };

        let vocal_melody_shift = palette.singer_shift;
        let vocals_present = has(Instrument::Vocals);

        let mut progs: HashMap<ProgKind, Vec<ChordSlot>> = HashMap::new();
        let mut melodies: HashMap<ProgKind, Vec<Vec<MelNote>>> = HashMap::new();
        let riff = self.riff();
        let riff_b = self.riff();
        let mut chorus_lines: Option<Vec<String>> = None;
        let mut rhyme_scheme_abab = self.rng.chance(0.5);
        let mut groups: Vec<usize> = Vec::new();
        let mut hook_vowel_idx = 0usize;

        let mut bars: Vec<Bar> = Vec::with_capacity(total_bars);
        for p in &plan {
            for b in 0..p.bars {
                let progress = b as f64 / p.bars.saturating_sub(1).max(1) as f64;
                let energy = match p.section {
                    Section::Build | Section::PreChorus => p.energy * (0.8 + 0.2 * progress),
                    Section::Outro => p.energy * (1.0 - 0.4 * progress),
                    Section::Intro => p.energy * (0.8 + 0.2 * progress),
                    _ => p.energy,
                };
                bars.push(Bar {
                    section: p.section,
                    energy,
                    is_section_start: b == 0,
                    is_section_end: b + 1 == p.bars,
                    is_fill_bar: b + 1 == p.bars || b % 4 == 3,
                    accent: false,
                    cue_scale: 1.0,
                    instruments: active.to_vec(),
                });
            }
        }
        let mut score = Score::new(title, bars, palette);
        let groove = self.groove;

        let mut bar_idx = 0usize;
        self.prev_voiced.clear();
        for (pi, p) in plan.iter().enumerate() {
            self.trans = p.trans;
            let kind = match p.section {
                Section::Verse | Section::Main => ProgKind::Verse,
                Section::PreChorus | Section::Build => ProgKind::Pre,
                Section::Bridge | Section::Break => ProgKind::Bridge,
                Section::Intro => {
                    if self.form == FormStyle::Song {
                        ProgKind::Verse
                    } else {
                        ProgKind::Chorus
                    }
                }
                _ => ProgKind::Chorus,
            };
            let kind = if p.section == Section::Main {
                ProgKind::Chorus
            } else {
                kind
            };
            progs.entry(kind).or_insert_with(|| self.progression(kind));
            let prog = progs[&kind].clone();
            let layers = self.layers(p, &style, vocals_present);

            let dense = matches!(kind, ProgKind::Chorus);
            if let std::collections::hash_map::Entry::Vacant(e) = melodies.entry(kind) {
                let contour = if dense || kind == ProgKind::Pre {
                    self.primary_contour
                } else {
                    self.secondary_contour
                };
                let m = self.melody(&prog, prog.len().min(4), dense, contour);
                e.insert(m);
            }
            let melody = melodies[&kind].clone();

            let per_bar_chords: usize = if self.rng.chance(0.18) && p.section != Section::Intro {
                2
            } else {
                1
            };

            let singing = layers.vocals && has(Instrument::Vocals) && p.section != Section::Main
                || (p.section == Section::Main && has(Instrument::Vocals));
            let mut section_lines: Vec<String> = Vec::new();
            if singing && palette.vocal != VocalStyle::Choir {
                let pairs = p.bars.div_ceil(2);
                let is_chorus = p.section.is_peak();
                if is_chorus && let Some(existing) = &chorus_lines {
                    section_lines = existing.clone();
                } else {
                    groups.clear();
                    let g1 = writer.rhyme_group(&[]);
                    let g2 = writer.rhyme_group(&[g1]);
                    rhyme_scheme_abab = !rhyme_scheme_abab || p.section.is_peak();
                    for pair in 0..pairs {
                        let mut count = 0;
                        for k in 0..2 {
                            let b = pair * 2 + k;
                            if b < p.bars {
                                count += melody[b % melody.len()].len();
                            }
                        }
                        let g = if rhyme_scheme_abab {
                            if pair % 2 == 0 { g1 } else { g2 }
                        } else if (pair / 2) % 2 == 0 {
                            g1
                        } else {
                            g2
                        };
                        let rhymed = pair % 2 == 1 || !rhyme_scheme_abab;
                        let line = writer.line(
                            count.max(1),
                            if rhymed || pair + 1 == pairs {
                                Some(g)
                            } else {
                                None
                            },
                        );
                        section_lines.push(line);
                    }
                    if is_chorus {
                        chorus_lines = Some(section_lines.clone());
                    }
                }
            }
            let mut line_syllables: Vec<Vec<Syllable>> = section_lines
                .iter()
                .map(|l| Self::syllables_of(l))
                .collect();

            for b in 0..p.bars {
                let beat0 = bar_idx as f64 * 4.0;
                let bar = score.bars[bar_idx].clone();
                let last_bar_of_piece = bar_idx + 1 == total_bars;
                let slots: Vec<ChordSlot> = {
                    let first = &prog[b % prog.len()];
                    let mut s = vec![first.clone()];
                    if per_bar_chords == 2 {
                        s.push(prog[(b + 1) % prog.len()].clone());
                    }
                    if last_bar_of_piece {
                        s = vec![ChordSlot {
                            degree: 0,
                            color: false,
                        }];
                    } else if bar.is_section_end
                        && p.section != Section::Chorus
                        && self.rng.chance(0.4)
                    {
                        s[0] = ChordSlot {
                            degree: 4 % len,
                            color: false,
                        };
                    }
                    s
                };
                let next_first = if b + 1 < p.bars {
                    prog[(b + 1) % prog.len()].clone()
                } else {
                    plan.get(pi + 1)
                        .map(|_| prog[0].clone())
                        .unwrap_or(ChordSlot {
                            degree: 0,
                            color: false,
                        })
                };
                let voicings: Vec<ChordVoicing> = slots
                    .iter()
                    .enumerate()
                    .map(|(i, s)| {
                        let next = slots
                            .get(i + 1)
                            .cloned()
                            .unwrap_or_else(|| next_first.clone());
                        self.voicing(s, &next)
                    })
                    .collect();
                let ctx = BarCtx {
                    beat0,
                    section: p.section,
                    in_section: b,
                    section_bars: p.bars,
                    energy: bar.energy,
                    chords: &voicings,
                    fill: bar.is_fill_bar && p.section != Section::Intro,
                };

                let drums_on = has(Instrument::Drums);
                let beats_on = has(Instrument::Beats);
                if drums_on || beats_on {
                    let style = if last_bar_of_piece && p.section == Section::Outro {
                        DrumStyle::Silent
                    } else {
                        layers.drums
                    };
                    let mut rng = Rand::new(self.rng.next_u64());
                    emit_drums(
                        &mut score,
                        &ctx,
                        style,
                        groove,
                        &mut rng,
                        (drums_on, beats_on),
                    );
                }
                if has(Instrument::Bass)
                    && let Some(bass_style) = layers.bass
                {
                    let mut rng = Rand::new(self.rng.next_u64());
                    let st = if last_bar_of_piece {
                        BassStyle::Sustain
                    } else {
                        bass_style
                    };
                    emit_bass(&mut score, &ctx, st, groove, &mut rng);
                }
                if has(Instrument::Synths) {
                    let mut rng = Rand::new(self.rng.next_u64());
                    emit_comp(
                        &mut score,
                        &ctx,
                        layers.comp,
                        layers.pad,
                        &style.stab_steps,
                        &mut rng,
                    );
                    if layers.arp {
                        emit_arp(&mut score, &ctx, &groove.arp_mask, bar_idx, &mut rng);
                    }
                }
                if has(Instrument::Orchestral) {
                    if let Some(strings) = layers.strings {
                        emit_strings(&mut score, &ctx, strings);
                    }
                    if layers.brass && self.theme.synth_mode == "imax_brass" && b % 2 == 0 {
                        emit_brass(&mut score, &ctx);
                    }
                }

                if has(Instrument::Lead) {
                    self.emit_lead(&mut score, &layers, &ctx, &melody, &riff, &riff_b, b, p);
                }

                if has(Instrument::Vocals) {
                    let chord_tones = voicings[0].midis.clone();
                    if singing {
                        let lead_notes = &melody[b % melody.len()];
                        let pair_line = b / 2;
                        let in_pair_offset: usize = if b % 2 == 1 {
                            melody[(b - 1) % melody.len()].len()
                        } else {
                            0
                        };
                        if palette.vocal == VocalStyle::Choir {
                            for n in lead_notes {
                                let midi = self.degree_midi(n.degree, 0)
                                    + palette.singer_shift.max(-12.0) * 0.0;
                                let vowel = self.vowels[hook_vowel_idx % self.vowels.len()];
                                hook_vowel_idx += 1;
                                score.choir.push(ChoirNote {
                                    note: Note {
                                        beat: beat0 + n.beat,
                                        len: n.len,
                                        midi,
                                        vel: 0.7 + 0.25 * bar.energy,
                                    },
                                    vowel,
                                });
                            }
                        } else if let Some(syls) = line_syllables.get_mut(pair_line) {
                            for (k, n) in lead_notes.iter().enumerate() {
                                let idx = in_pair_offset + k;
                                let syl = syls.get(idx).or_else(|| syls.last()).cloned();
                                let Some(syllable) = syl else { continue };
                                let midi = self.degree_midi(n.degree, 0) + vocal_melody_shift;
                                let note = Note {
                                    beat: beat0 + n.beat,
                                    len: n.len,
                                    midi,
                                    vel: 0.75 + 0.2 * bar.energy,
                                };
                                score.vocals.push(SungNote {
                                    note,
                                    syllable: syllable.clone(),
                                    harmony: false,
                                });
                                if p.section.is_peak()
                                    && p.variant > 0
                                    && palette.vocal == VocalStyle::Sung
                                {
                                    let third =
                                        self.degree_midi(n.degree + 2, 0) + vocal_melody_shift;
                                    score.vocals.push(SungNote {
                                        note: Note {
                                            midi: third,
                                            vel: note.vel * 0.6,
                                            ..note
                                        },
                                        syllable,
                                        harmony: true,
                                    });
                                }
                            }
                            if (b % 2 == 1 || b + 1 == p.bars)
                                && let Some(text) = section_lines.get(pair_line)
                            {
                                score.lyrics.push(LyricLine {
                                    section: p.section,
                                    bar: bar_idx - (b % 2),
                                    text: text.clone(),
                                });
                            }
                        }
                    }
                    if layers.choir
                        && (p.section.is_peak()
                            || matches!(p.section, Section::Outro | Section::Break))
                    {
                        let vowel = ["UW", "AA", "OW", "IY"][(bar_idx / 2) % 4];
                        let tones = &chord_tones[..chord_tones.len().min(3)];
                        for &m in tones {
                            score.choir.push(ChoirNote {
                                note: Note {
                                    beat: beat0,
                                    len: 4.0,
                                    midi: m + 12.0,
                                    vel: 0.45 * bar.energy.min(1.0),
                                },
                                vowel,
                            });
                        }
                    }
                }

                if has(Instrument::Cinematic) {
                    self.emit_fx(
                        &mut score,
                        p,
                        b,
                        beat0,
                        &voicings[0],
                        plan.get(pi + 1).map(|n| n.section),
                    );
                }
                bar_idx += 1;
            }
        }
        score
    }

    /// Writes the lead part into the score.
    #[allow(clippy::too_many_arguments)]
    fn emit_lead(
        &mut self,
        score: &mut Score,
        layers: &Layers,
        ctx: &BarCtx<'_>,
        melody: &[Vec<MelNote>],
        riff: &[(f64, f64, i32)],
        riff_b: &[(f64, f64, i32)],
        b: usize,
        plan: &Plan,
    ) {
        let chord = &ctx.chords[0];
        let vel = 0.5 + 0.42 * ctx.energy;
        let play_riff = |score: &mut Score,
                         comp: &Self,
                         pattern: &[(f64, f64, i32)],
                         to_counter: bool,
                         octave: i32,
                         v: f64| {
            for &(beat, len, off) in pattern {
                let n = Note {
                    beat: ctx.beat0 + beat,
                    len,
                    midi: comp.degree_midi(chord.degree + off, 1 + octave),
                    vel: v,
                };
                if to_counter {
                    score.counter.push(n);
                } else {
                    score.lead.push(n);
                }
            }
        };
        match layers.lead {
            LeadRole::Riff => {
                let pattern = if b % 4 == 3 { riff_b } else { riff };
                play_riff(score, self, pattern, false, 0, vel);
            }
            LeadRole::RiffSparse => {
                if b % 2 == 1 || plan.section == Section::Outro && b.is_multiple_of(2) && b > 0 {
                    play_riff(score, self, riff, plan.variant % 2 == 1, 0, vel * 0.8);
                }
            }
            LeadRole::Counter => {
                let tones = [
                    chord.degree + 4,
                    chord.degree + 2,
                    chord.degree + 6,
                    chord.degree + 4,
                ];
                let degree = tones[b % tones.len()];
                let start = if b.is_multiple_of(2) { 0.0 } else { 2.0 };
                score.counter.push(Note {
                    beat: ctx.beat0 + start,
                    len: if b.is_multiple_of(2) { 3.6 } else { 1.9 },
                    midi: self.degree_midi(degree, 1),
                    vel: vel * 0.75,
                });
            }
            LeadRole::Melody => {
                for n in &melody[b % melody.len()] {
                    score.lead.push(Note {
                        beat: ctx.beat0 + n.beat,
                        len: n.len,
                        midi: self.degree_midi(n.degree, 0),
                        vel,
                    });
                }
                if b % 2 == 1 {
                    play_riff(score, self, riff, true, 1, vel * 0.5);
                }
            }
        }
    }

    /// Writes transition effects such as risers and impacts into the score.
    fn emit_fx(
        &mut self,
        score: &mut Score,
        plan: &Plan,
        b: usize,
        beat0: f64,
        chord: &ChordVoicing,
        next: Option<Section>,
    ) {
        let tones = [
            chord.midis[0],
            chord.midis[1 % chord.midis.len()],
            chord.midis[2 % chord.midis.len()],
        ];
        let mut push = |kind: FxKind, at: f64, len: f64, gain: f64| {
            score.fx.push(FxEvent {
                beat: at,
                kind,
                len,
                gain,
                chord_midi: tones,
            });
        };
        let start = b == 0;
        let end = b + 1 == plan.bars;
        if start && beat0 == 0.0 && plan.section == Section::Intro {
            push(FxKind::SubDrop, beat0, 8.0, 0.55);
        }
        if start && beat0 > 0.0 {
            match plan.section {
                Section::Chorus | Section::Drop | Section::Climax => {
                    push(FxKind::Impact, beat0, 4.0, 0.85);
                    if plan.variant == 0 {
                        push(FxKind::SubDrop, beat0, 6.0, 0.4);
                    }
                }
                Section::Bridge | Section::Break => push(FxKind::Downlift, beat0, 6.0, 0.5),
                Section::Verse => push(FxKind::Downlift, beat0, 4.0, 0.35),
                _ => push(FxKind::Sparkle, beat0 + 0.5, 3.0, 0.3),
            }
        }
        let peak_next = next.is_some_and(Section::is_peak);
        if end
            && peak_next
            && matches!(
                plan.section,
                Section::PreChorus
                    | Section::Build
                    | Section::Bridge
                    | Section::Break
                    | Section::Intro
                    | Section::Verse
            )
        {
            let bars = plan.bars.min(2);
            push(
                FxKind::Riser,
                beat0 + 4.0 - bars as f64 * 4.0,
                bars as f64 * 4.0,
                0.55,
            );
            push(FxKind::ReverseSparkle, beat0 + 2.0, 2.0, 0.4);
        }
        if plan.section.is_peak() && b.is_multiple_of(2) && b > 0 {
            push(FxKind::Sparkle, beat0 + 0.5, 3.0, 0.22);
        }
    }
}

/// The bass, comping and string choices that give a song its character.
struct SongStyle {
    verse_bass: BassStyle,
    chorus_bass: BassStyle,
    comp_verse: CompStyle,
    comp_chorus: CompStyle,
    stab_steps: Vec<usize>,
    half_time_verse: bool,
    chorus_strings: StringStyle,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::ALL_INSTRUMENTS;
    use crate::registry::audio;

    /// Builds a composer with a fixed seed for tests.
    fn composer(seed: u64, full_random: bool) -> Composer {
        let reg = audio();
        Composer::new(
            reg,
            &reg.feelings["heroic"],
            &reg.themes["cinematic"],
            &reg.regions["global"],
            Rand::new(seed),
            full_random,
            false,
        )
    }

    /// Checks that the arrangement covers the requested number of bars.
    #[test]
    fn arrangement_covers_requested_bars() {
        for bars in [2, 4, 6, 8, 12, 16, 24, 33, 48] {
            let score = composer(5, false).compose(bars, &ALL_INSTRUMENTS);
            assert_eq!(score.bars.len(), bars.max(2), "bars={bars}");
            assert!(score.bars[0].is_section_start);
            assert!(score.bars.last().is_some_and(|b| b.is_section_end));
        }
    }

    /// Checks that long pieces have distinct sections.
    #[test]
    fn long_pieces_have_distinct_sections() {
        let score = composer(9, false).compose(40, &ALL_INSTRUMENTS);
        let mut seen: Vec<Section> = Vec::new();
        for bar in &score.bars {
            if seen.last() != Some(&bar.section) {
                seen.push(bar.section);
            }
        }
        assert!(seen.len() >= 5, "{seen:?}");
        assert!(seen.contains(&Section::Intro));
        assert!(seen.iter().any(|s| s.is_peak()));
    }

    /// Checks that the same seed gives an identical score.
    #[test]
    fn same_seed_gives_identical_score() {
        let a = composer(77, true).compose(16, &ALL_INSTRUMENTS);
        let b = composer(77, true).compose(16, &ALL_INSTRUMENTS);
        assert_eq!(a.event_count(), b.event_count());
        assert_eq!(a.lyrics.len(), b.lyrics.len());
        for (x, y) in a.bass.iter().zip(&b.bass) {
            assert_eq!(x.midi, y.midi);
            assert_eq!(x.beat, y.beat);
        }
    }

    /// Checks that all pitches are in a playable range.
    #[test]
    fn pitches_are_in_a_playable_range() {
        let score = composer(3, true).compose(24, &ALL_INSTRUMENTS);
        for n in score
            .lead
            .iter()
            .chain(&score.counter)
            .chain(&score.keys)
            .chain(&score.pad)
        {
            assert!(n.midi > 40.0 && n.midi < 108.0, "{n:?}");
            assert!(n.len > 0.0 && n.vel > 0.0 && n.vel <= 1.0);
        }
        for n in &score.bass {
            assert!(n.midi >= 24.0 && n.midi < 64.0, "{n:?}");
        }
    }

    /// Checks that choruses repeat the hook and the words.
    #[test]
    fn choruses_repeat_the_hook_and_the_words() {
        let score = composer(21, false).compose(40, &ALL_INSTRUMENTS);
        let chorus_lines: Vec<&str> = score
            .lyrics
            .iter()
            .filter(|l| l.section.is_peak())
            .map(|l| l.text.as_str())
            .collect();
        assert!(chorus_lines.len() >= 4, "{chorus_lines:?}");
        let half = chorus_lines.len() / 2;
        assert_eq!(chorus_lines[..half], chorus_lines[half..half * 2]);
    }

    /// Checks that sections are not copies of each other.
    #[test]
    fn sections_are_not_clones_of_each_other() {
        let score = composer(14, false).compose(40, &ALL_INSTRUMENTS);
        let first_verse = score.bars.iter().position(|b| b.section == Section::Verse);
        let first_peak = score.bars.iter().position(|b| b.section.is_peak());
        let (Some(verse), Some(peak)) = (first_verse, first_peak) else {
            panic!("expected a verse and a peak section");
        };
        let drum_density = |from: usize| {
            score
                .drums
                .iter()
                .filter(|h| h.beat >= from as f64 * 4.0 && h.beat < (from + 4) as f64 * 4.0)
                .count()
        };
        assert!(drum_density(peak) > drum_density(verse));
    }

    /// Checks that only the requested parts get events.
    #[test]
    fn only_requested_layers_get_events() {
        let score = composer(4, false).compose(16, &[Instrument::Drums, Instrument::Bass]);
        assert!(!score.drums.is_empty() && !score.bass.is_empty());
        assert!(score.vocals.is_empty() && score.lead.is_empty() && score.strings.is_empty());
        assert!(score.fx.is_empty() && score.pad.is_empty());
    }
}
