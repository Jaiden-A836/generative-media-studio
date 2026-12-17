//! Markov harmony, recurring hooks and section arrangement.
//!
//! The composer walks a Markov chain over scale degrees, voice-leads each
//! chord from the previous one, writes a vocal phrase and a recurring hook
//! against chord tones, and lays the result out as an intro-to-outro arc.

use super::{Instrument, midi_to_hz};
use crate::registry::audio::{AudioRegistry, Feeling, Groove, Region, Theme};
use crate::rng::Rand;

/// Named part of the arrangement arc.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Section {
    Main,
    Intro,
    Verse,
    Build,
    Climax,
    Outro,
}

impl Section {
    /// Upper-case label used in summaries.
    pub fn label(self) -> &'static str {
        match self {
            Self::Main => "MAIN",
            Self::Intro => "INTRO",
            Self::Verse => "VERSE",
            Self::Build => "BUILD",
            Self::Climax => "CLIMAX",
            Self::Outro => "OUTRO",
        }
    }

    /// Sections that carry the full-strength theme.
    pub fn is_peak(self) -> bool {
        matches!(self, Self::Climax | Self::Main)
    }
}

/// A sung note inside a bar.
#[derive(Debug, Clone)]
pub struct PhraseNote {
    pub beat_offset: f64,
    pub beat_duration: f64,
    pub hz: f64,
    pub vowel: String,
}

/// A hook note inside a bar.
#[derive(Debug, Clone, Copy)]
pub struct HookNote {
    pub beat_offset: f64,
    pub beat_duration: f64,
    pub hz: f64,
}

/// Everything the performers need to play one bar.
#[derive(Debug, Clone)]
pub struct Bar {
    pub section: Section,
    pub energy: f64,
    pub is_section_start: bool,
    pub is_section_end: bool,
    pub is_fill_bar: bool,
    /// Set by external cues (story forks, reveals) to force an impact.
    pub accent: bool,
    pub instruments: Vec<Instrument>,
    pub bass_hz: f64,
    pub chord_hz: Vec<f64>,
    pub arp_hz: Vec<f64>,
    pub phrase: Vec<PhraseNote>,
    pub hook: Vec<HookNote>,
    pub vocal_active: bool,
    pub hook_active: bool,
}

/// Picks the chord degree nearest `target`, allowing octave wraps.
fn nearest_chord_tone(target: i32, chord: &[i32], scale_len: i32) -> i32 {
    let mut best = chord[0];
    let mut best_dist = i32::MAX;
    for &cd in chord {
        for shift in [-scale_len, 0, scale_len] {
            let dist = (target + shift - cd).abs();
            if dist < best_dist {
                best_dist = dist;
                best = cd;
            }
        }
    }
    best
}

/// Chooses progression, hooks and arrangement for one piece.
pub struct Composer {
    feeling: &'static Feeling,
    registry: &'static AudioRegistry,
    pub scale_name: String,
    scale: &'static [i32],
    root: i32,
    matrix: &'static [Vec<(i32, f64)>],
    pub groove_name: String,
    pub groove: &'static Groove,
    primary_contour: &'static [i32],
    secondary_contour: &'static [i32],
    pub swing: f64,
    vowels: Vec<String>,
    pub pluck_damping: f64,
    hook_motif: Vec<(f64, f64, i32)>,
    full_random: bool,
    rng: Rand,
    prev_voiced: Vec<i32>,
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
        let vowels = region
            .vowels
            .clone()
            .unwrap_or_else(|| feeling.vowels.clone());
        let pluck_damping = feeling.pluck_damping.max(region.pluck_damping);

        const HOOK_RHYTHMS: [[(f64, f64); 4]; 4] = [
            [(0.0, 0.70), (0.75, 0.70), (1.5, 0.90), (2.5, 1.20)],
            [(0.5, 0.45), (1.0, 0.45), (1.5, 0.90), (2.5, 1.30)],
            [(0.0, 0.90), (1.0, 0.45), (1.5, 0.45), (2.0, 1.60)],
            [(0.25, 0.50), (1.0, 0.50), (2.0, 0.75), (3.0, 0.85)],
        ];
        let rhythm = *rng.pick(&HOOK_RHYTHMS);
        let intervals = [
            0,
            *rng.pick(&[2, 3, 4]),
            *rng.pick(&[4, 5, 7]),
            *rng.pick(&[0, 2, -2]),
        ];
        let hook_motif = rhythm
            .iter()
            .zip(intervals)
            .map(|(&(off, dur), deg)| (off, dur, deg))
            .collect();

        Self {
            feeling,
            registry,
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
            pluck_damping,
            hook_motif,
            full_random,
            rng,
            prev_voiced: Vec::new(),
        }
    }

    /// Takes the generator back so rendering can keep drawing from it.
    pub fn into_rng(self) -> Rand {
        self.rng
    }

    fn scale_len(&self) -> i32 {
        self.scale.len() as i32
    }

    fn degree_to_midi(&self, degree: i32, octave_offset: i32) -> i32 {
        let len = self.scale_len();
        let octave = degree.div_euclid(len);
        let index = degree.rem_euclid(len) as usize;
        self.root + self.scale[index] + (octave + octave_offset) * 12
    }

    fn degree_hz(&self, degree: i32, octave_offset: i32) -> f64 {
        midi_to_hz(f64::from(self.degree_to_midi(degree, octave_offset)))
    }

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

    /// Voice-leads a triad (optionally with a color tone) from the previous
    /// chord and returns `(voiced degrees, chord Hz, bass Hz)`.
    fn voice_lead_chord(&mut self, degree: i32, allow_color: bool) -> (Vec<i32>, Vec<f64>, f64) {
        let len = self.scale_len();
        let mut raw = vec![degree, degree + 2, degree + 4];
        if allow_color && self.rng.chance(0.35) {
            let extra = *self.rng.pick(&[6, 7]);
            raw.push(degree + extra);
        }

        let mut voiced = Vec::with_capacity(3);
        if self.prev_voiced.is_empty() {
            let inversion = *self.rng.pick(&[0usize, 1, 2]);
            for (idx, value) in raw.iter().enumerate() {
                let lift = i32::from(idx < inversion);
                voiced.push(value + lift * len);
            }
        } else {
            for &prev in self.prev_voiced.iter().take(3) {
                let mut best = raw[0];
                let mut best_d = i32::MAX;
                for &r in &raw {
                    for shift in -2..=2 {
                        let cand = r + shift * len;
                        let d = (cand - prev).abs();
                        if d < best_d {
                            best_d = d;
                            best = cand;
                        }
                    }
                }
                voiced.push(best);
            }
            while voiced.len() < 3 {
                voiced.push(raw[voiced.len()] + len);
            }
        }

        let chord_midi: Vec<i32> = voiced.iter().map(|&d| self.degree_to_midi(d, 1)).collect();
        let mut bass_midi = self.degree_to_midi(degree, 0);
        let lowest = chord_midi.iter().copied().min().unwrap_or(bass_midi);
        if lowest - bass_midi < 12 {
            bass_midi -= 12;
        }
        let chord_hz = chord_midi
            .iter()
            .map(|&m| midi_to_hz(f64::from(m)))
            .collect();
        self.prev_voiced = voiced.clone();
        (voiced, chord_hz, midi_to_hz(f64::from(bass_midi)))
    }

    fn arc(
        &mut self,
        total_bars: usize,
        active: &[Instrument],
    ) -> Vec<(Section, f64, Vec<Instrument>, f64)> {
        let pick = |filter: &dyn Fn(&Instrument) -> bool,
                    fallback: &[Instrument]|
         -> Vec<Instrument> {
            let chosen: Vec<Instrument> = active.iter().copied().filter(|i| filter(i)).collect();
            if chosen.is_empty() {
                fallback.to_vec()
            } else {
                chosen
            }
        };
        let atmos = |i: &Instrument| {
            matches!(
                i,
                Instrument::Synths | Instrument::Orchestral | Instrument::Cinematic
            )
        };

        if total_bars <= 4 {
            return vec![(Section::Main, 1.0, active.to_vec(), 0.92)];
        }
        if total_bars <= 8 {
            let intro = pick(&atmos, active);
            return vec![
                (Section::Intro, 0.35, intro, 0.62),
                (Section::Climax, 0.65, active.to_vec(), 1.00),
            ];
        }

        let w_intro = self.rng.uniform(0.12, 0.20);
        let w_verse = self.rng.uniform(0.22, 0.30);
        let w_build = self.rng.uniform(0.14, 0.22);
        let w_climax = self.rng.uniform(0.24, 0.34);
        let w_outro = (1.0 - (w_intro + w_verse + w_build + w_climax)).max(0.08);
        let head = &active[..active.len().min(2)];
        let intro = pick(&atmos, head);
        let verse = pick(&|i| *i != Instrument::Cinematic, active);
        let build = pick(&|i| *i != Instrument::Vocals, active);
        let outro = pick(
            &|i| {
                matches!(
                    i,
                    Instrument::Vocals
                        | Instrument::Orchestral
                        | Instrument::Synths
                        | Instrument::Cinematic
                )
            },
            head,
        );
        vec![
            (Section::Intro, w_intro, intro, 0.56),
            (Section::Verse, w_verse, verse, 0.78),
            (Section::Build, w_build, build, 0.88),
            (Section::Climax, w_climax, active.to_vec(), 1.00),
            (Section::Outro, w_outro, outro, 0.64),
        ]
    }

    /// Lays out `total_bars` bars for the given instruments.
    pub fn build_arrangement(&mut self, total_bars: usize, active: &[Instrument]) -> Vec<Bar> {
        let total_bars = total_bars.max(2);
        let arc = self.arc(total_bars, active);
        let len = self.scale_len();
        let mut plan = Vec::with_capacity(total_bars);
        let mut degree = if self.full_random {
            *self.rng.pick(&[0, 0, len - 2, 2])
        } else {
            0
        };
        let mut assigned = 0usize;
        self.prev_voiced.clear();
        let phrase_rhythms = &self.registry.phrase_rhythms;

        for (idx, (section, weight, section_insts, energy)) in arc.iter().enumerate() {
            let section_bars = if idx == arc.len() - 1 {
                total_bars.saturating_sub(assigned).max(1)
            } else {
                let mut n = ((total_bars as f64 * weight).round() as usize).max(1);
                if assigned + n >= total_bars {
                    n = total_bars.saturating_sub(assigned).max(1);
                }
                n
            };
            assigned += section_bars;

            let section_rhythm = self.rng.pick(phrase_rhythms);
            let contour = if section.is_peak() || *section == Section::Intro {
                self.primary_contour
            } else {
                self.secondary_contour
            };

            for bar_offset in 0..section_bars {
                let is_end = bar_offset == section_bars - 1;
                let is_fill = is_end || bar_offset % 4 == 3;

                if is_end && self.rng.chance(0.72) && ![0, 3, 4].contains(&degree.rem_euclid(len)) {
                    degree = *self.rng.pick(&[0, 0, 3, 4]) % len;
                }

                let color_chance = self.feeling.dissonance + if is_end { 0.0 } else { 0.15 };
                let allow_color = self.rng.chance(color_chance);
                let (voiced, chord_hz, bass_hz) = self.voice_lead_chord(degree, allow_color);
                let _ = voiced;

                let mut chord_tones = vec![degree, degree + 2, degree + 4];
                if allow_color {
                    chord_tones.push(degree + 6);
                }

                let rhythm = if bar_offset % 2 == 1 && self.rng.chance(0.55) {
                    self.rng.pick(phrase_rhythms)
                } else {
                    section_rhythm
                };

                let phrase_pair = (bar_offset / 2) % 2;
                let vocal_active = section.is_peak() || phrase_pair == 0;
                let hook_active = section.is_peak() || phrase_pair == 1;

                let mut phrase = Vec::new();
                let anchor = degree + len;
                for (step, &(beat_off, beat_dur)) in rhythm.iter().enumerate() {
                    let skip_tail =
                        !section.is_peak() && step == rhythm.len() - 1 && self.rng.chance(0.55);
                    if !vocal_active || skip_tail {
                        continue;
                    }
                    let offset = contour[(step + bar_offset) % contour.len()];
                    let candidate = anchor + offset;
                    let frac = beat_off.rem_euclid(1.0);
                    let strong = frac < 0.05 || (frac - 0.5).abs() > 0.45;
                    let melody = if strong || self.rng.chance(0.65) {
                        let mut m = nearest_chord_tone(candidate, &chord_tones, len);
                        while m < degree + len - 2 {
                            m += len;
                        }
                        while m > degree + len * 2 + 4 {
                            m -= len;
                        }
                        m
                    } else {
                        let mut m = candidate;
                        if self.rng.chance(0.4) {
                            m += *self.rng.pick(&[-1, 1]);
                        }
                        m
                    };
                    let vowel = self.rng.pick(&self.vowels).clone();
                    let shrink = if *section == Section::Outro {
                        0.85
                    } else {
                        0.95
                    };
                    phrase.push(PhraseNote {
                        beat_offset: beat_off,
                        beat_duration: beat_dur * shrink,
                        hz: self.degree_hz(melody, 1),
                        vowel,
                    });
                }

                let mut hook = Vec::new();
                if hook_active
                    && matches!(
                        section,
                        Section::Verse | Section::Climax | Section::Main | Section::Build
                    )
                {
                    let lift = if *section == Section::Climax { 2 } else { 1 };
                    for (h_idx, &(h_off, h_dur, shift)) in self.hook_motif.iter().enumerate() {
                        let mut target = degree + shift;
                        if h_idx % 2 == 0 {
                            target = nearest_chord_tone(target, &chord_tones, len);
                        }
                        let tail =
                            i32::from(bar_offset % 2 == 1 && h_idx == self.hook_motif.len() - 1);
                        hook.push(HookNote {
                            beat_offset: h_off,
                            beat_duration: h_dur * 0.92,
                            hz: self.degree_hz(target + tail, lift),
                        });
                    }
                }

                let mut arp_degrees = [
                    degree + len,
                    degree + 2 + len,
                    degree + 4 + len,
                    if allow_color {
                        degree + 6 + len
                    } else {
                        degree + 4 + len
                    },
                    degree + 4 + len * 2,
                ];
                if self.rng.chance(0.5) {
                    arp_degrees.reverse();
                }
                let arp_hz = arp_degrees.iter().map(|&d| self.degree_hz(d, 0)).collect();

                let progress = bar_offset as f64 / (section_bars.saturating_sub(1)).max(1) as f64;
                let bar_energy = match section {
                    Section::Build => energy * (0.75 + 0.25 * progress),
                    Section::Outro => energy * (1.0 - 0.35 * progress),
                    _ => *energy,
                };

                plan.push(Bar {
                    section: *section,
                    energy: bar_energy,
                    is_section_start: bar_offset == 0,
                    is_section_end: is_end,
                    is_fill_bar: is_fill,
                    accent: false,
                    instruments: section_insts.clone(),
                    bass_hz,
                    chord_hz,
                    arp_hz,
                    phrase,
                    hook,
                    vocal_active,
                    hook_active,
                });
                degree = self.next_degree(degree);
            }
        }
        plan
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::ALL_INSTRUMENTS;
    use crate::registry::audio;

    fn composer(seed: u64, full_random: bool) -> Composer {
        let reg = audio();
        Composer::new(
            reg,
            &reg.feelings["heroic"],
            &reg.themes["cinematic"],
            &reg.regions["global"],
            Rand::new(seed),
            full_random,
        )
    }

    #[test]
    fn arrangement_covers_requested_bars() {
        for bars in [2, 4, 6, 8, 12, 33] {
            let mut c = composer(5, false);
            let plan = c.build_arrangement(bars, &ALL_INSTRUMENTS);
            assert_eq!(plan.len(), bars.max(2), "bars={bars}");
            assert!(plan[0].is_section_start);
            assert!(plan.last().is_some_and(|b| b.is_section_end));
        }
    }

    #[test]
    fn long_pieces_use_the_full_arc() {
        let mut c = composer(9, false);
        let plan = c.build_arrangement(24, &ALL_INSTRUMENTS);
        let mut seen: Vec<Section> = Vec::new();
        for bar in &plan {
            if seen.last() != Some(&bar.section) {
                seen.push(bar.section);
            }
        }
        assert_eq!(
            seen,
            vec![
                Section::Intro,
                Section::Verse,
                Section::Build,
                Section::Climax,
                Section::Outro
            ]
        );
    }

    #[test]
    fn same_seed_gives_identical_plan() {
        let a = composer(77, true).build_arrangement(16, &ALL_INSTRUMENTS);
        let b = composer(77, true).build_arrangement(16, &ALL_INSTRUMENTS);
        for (x, y) in a.iter().zip(&b) {
            assert_eq!(x.chord_hz, y.chord_hz);
            assert_eq!(x.section, y.section);
            assert_eq!(x.phrase.len(), y.phrase.len());
        }
    }

    #[test]
    fn frequencies_are_audible() {
        let mut c = composer(3, true);
        for bar in c.build_arrangement(16, &ALL_INSTRUMENTS) {
            assert!(bar.bass_hz > 20.0 && bar.bass_hz < 2000.0);
            assert!(bar.chord_hz.len() >= 3);
            assert!(bar.chord_hz.iter().all(|f| *f > 20.0 && *f < 8000.0));
            assert_eq!(bar.arp_hz.len(), 5);
        }
    }
}
