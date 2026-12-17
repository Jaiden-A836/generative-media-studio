//! Rhythm-section and accompaniment patterns that turn chords into notes.

use super::kit::Piece;
use super::score::{Hit, Note, Palette, Score, Section};
use crate::registry::audio::Groove;
use crate::rng::Rand;

/// A chord as the performers play it.
#[derive(Debug, Clone)]
pub struct ChordVoicing {
    pub degree: i32,
    /// Voiced chord tones, ascending.
    pub midis: Vec<f64>,
    pub bass: f64,
    pub fifth: f64,
    /// Four quarter-note bass steps leading to the next chord.
    pub walk: [f64; 4],
}

/// Where we are in the piece.
pub struct BarCtx<'a> {
    pub beat0: f64,
    pub section: Section,
    pub in_section: usize,
    pub section_bars: usize,
    pub energy: f64,
    pub chords: &'a [ChordVoicing],
    pub fill: bool,
}

impl BarCtx<'_> {
    /// Returns how many beats each chord of the bar lasts.
    fn span(&self) -> f64 {
        4.0 / self.chords.len().max(1) as f64
    }

    /// Tells whether this is the last bar of a section.
    fn is_last(&self) -> bool {
        self.in_section + 1 == self.section_bars
    }
}

/// How the drums behave in a bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DrumStyle {
    Silent,
    Hats,
    Light,
    Half,
    Full,
    Build,
    Break,
}

/// Bass line shapes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BassStyle {
    Sustain,
    Eighths,
    Sixteenths,
    RootFifth,
    Sync,
    Walking,
    Octaves,
    Offbeat,
}

/// Chord accompaniment shapes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompStyle {
    None,
    Stabs,
    Pump,
    Broken,
    Strum,
}

/// String section shapes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StringStyle {
    Sustain,
    Ostinato8,
    Ostinato16,
    Pizzicato,
}

/// Adds a drum hit to the pattern.
fn hit(score_vec: &mut Vec<Hit>, beat: f64, piece: Piece, vel: f64) {
    score_vec.push(Hit {
        beat,
        piece,
        vel: vel.clamp(0.05, 1.0),
    });
}

/// Adds a pitched note to the pattern.
fn note(out: &mut Vec<Note>, beat: f64, len: f64, midi: f64, vel: f64) {
    out.push(Note {
        beat,
        len,
        midi,
        vel: vel.clamp(0.05, 1.0),
    });
}

/// Writes kick, snare, toms and cymbals (`drums_on`) and hats and
/// percussion (`beats_on`) for one bar.
pub fn emit_drums(
    score: &mut Score,
    ctx: &BarCtx<'_>,
    style: DrumStyle,
    groove: &Groove,
    rng: &mut Rand,
    (drums_on, beats_on): (bool, bool),
) {
    if style == DrumStyle::Silent {
        return;
    }
    let palette: Palette = score.palette;
    let kit = palette.kit;
    let e = ctx.energy;
    let peak = ctx.section.is_peak();
    let step_beat = |step: usize| ctx.beat0 + step as f64 * 0.25;
    let electro = matches!(
        kit,
        super::kit::Kit::Electro | super::kit::Kit::Eight08 | super::kit::Kit::Industrial
    );

    let mut kick_steps: Vec<(usize, f64)> = Vec::new();
    let mut snare_steps: Vec<(usize, f64)> = Vec::new();
    match style {
        DrumStyle::Full => {
            for step in 0..16 {
                if groove.kick[step] != 0 {
                    kick_steps.push((step, if step % 8 == 0 { 1.0 } else { 0.82 }));
                }
                if groove.snare[step] != 0 {
                    snare_steps.push((step, 1.0));
                }
            }
            if !kick_steps.iter().any(|(s, _)| *s == 0) {
                kick_steps.push((0, 1.0));
            }
        }
        DrumStyle::Half => {
            for step in 0..16 {
                if groove.kick[step] != 0 && matches!(step, 0 | 6 | 10 | 11) {
                    kick_steps.push((step, if step == 0 { 1.0 } else { 0.78 }));
                }
            }
            snare_steps.push((8, 0.95));
        }
        DrumStyle::Light => {
            kick_steps.push((0, 0.9));
            if groove.kick[10] != 0 || rng.chance(0.4) {
                kick_steps.push((10, 0.7));
            }
            snare_steps.push((12, 0.45));
        }
        DrumStyle::Build => {
            for step in [0, 4, 8, 12] {
                kick_steps.push((step, 0.8 + 0.2 * e));
            }
            let ramp = ctx.in_section as f64 / ctx.section_bars.max(1) as f64;
            let dense = if ramp > 0.66 {
                1
            } else if ramp > 0.33 {
                2
            } else {
                4
            };
            for step in (0..16).filter(|s| s % dense == 0) {
                if ramp > 0.2 && (step >= 8 || ramp > 0.5) {
                    snare_steps.push((step, 0.35 + 0.65 * (step as f64 / 16.0) * (0.4 + ramp)));
                }
            }
        }
        DrumStyle::Break => {
            kick_steps.push((0, 0.7));
            snare_steps.push((12, 0.35));
        }
        DrumStyle::Hats | DrumStyle::Silent => {}
    }

    let mut fill_hits: Vec<(usize, Piece, f64)> = Vec::new();
    let mut fill_from = 16;
    if ctx.fill && matches!(style, DrumStyle::Full | DrumStyle::Half) {
        fill_from = if ctx.is_last() { 8 } else { 12 };
        match rng.below(4) {
            0 => {
                for step in fill_from..16 {
                    let t = (step - fill_from) as f64 / (16 - fill_from) as f64;
                    fill_hits.push((step, Piece::Snare, 0.45 + 0.55 * t));
                }
            }
            1 => {
                let tones = [230.0, 190.0, 150.0, 115.0];
                for (i, step) in (fill_from..16).enumerate() {
                    let tom = tones[(i * tones.len() / (16 - fill_from).max(1)).min(3)];
                    fill_hits.push((step, Piece::Tom(tom), 0.85));
                }
            }
            2 => {
                fill_hits.push((fill_from + 2, Piece::Kick, 0.9));
                fill_hits.push((fill_from + 3, Piece::Snare, 0.8));
                fill_hits.push((14, Piece::Kick, 0.95));
                fill_hits.push((15, Piece::Snare, 1.0));
            }
            _ => fill_from = 12,
        }
        kick_steps.retain(|(s, _)| *s < fill_from);
        snare_steps.retain(|(s, _)| *s < fill_from);
    }

    if drums_on {
        let mut kick_beats = Vec::new();
        for (step, vel) in kick_steps {
            kick_beats.push(step);
            hit(
                &mut score.drums,
                step_beat(step),
                Piece::Kick,
                vel * (0.7 + 0.3 * e),
            );
        }
        for (step, vel) in snare_steps {
            let piece = if style == DrumStyle::Break || (style == DrumStyle::Light && !electro) {
                Piece::Rim
            } else {
                Piece::Snare
            };
            hit(
                &mut score.drums,
                step_beat(step),
                piece,
                vel * (0.7 + 0.3 * e),
            );
            if electro && piece == Piece::Snare && peak {
                hit(&mut score.drums, step_beat(step), Piece::Clap, 0.55 * vel);
            }
            if piece == Piece::Snare
                && matches!(style, DrumStyle::Full)
                && matches!(
                    kit,
                    super::kit::Kit::Acoustic | super::kit::Kit::LoFi | super::kit::Kit::Tribal
                )
                && rng.chance(0.3)
            {
                let ghost = [3usize, 7, 11, 15][rng.below(4)];
                if ghost < fill_from && !kick_beats.contains(&ghost) {
                    hit(&mut score.drums, step_beat(ghost), Piece::Snare, 0.22);
                }
            }
        }
        for (step, piece, vel) in fill_hits {
            hit(
                &mut score.drums,
                step_beat(step),
                piece,
                vel * (0.75 + 0.25 * e),
            );
        }
        if ctx.in_section == 0 && (peak || ctx.section == Section::Bridge) {
            hit(&mut score.drums, ctx.beat0, Piece::Crash, 0.9);
        } else if peak && ctx.in_section.is_multiple_of(8) {
            hit(&mut score.drums, ctx.beat0, Piece::Crash, 0.7);
        }
        if ctx.section == Section::Bridge && style == DrumStyle::Half {
            for q in 0..4 {
                hit(&mut score.drums, ctx.beat0 + f64::from(q), Piece::Ride, 0.5);
            }
        }
    }

    if beats_on && (peak || !matches!(style, DrumStyle::Break | DrumStyle::Build)) {
        let sparse = e < 0.6;
        for step in 0..16 {
            if groove.hat[step] == 0 || (sparse && step % 2 == 1) || step >= fill_from {
                continue;
            }
            let accent = step % 4 == 0;
            let open = peak && step % 4 == 2 && rng.chance(0.4);
            let vel = if accent {
                0.85
            } else if step % 2 == 0 {
                0.6
            } else {
                0.38
            };
            let piece = if open {
                Piece::HatOpen
            } else {
                Piece::HatClosed
            };
            hit(
                &mut score.perc,
                step_beat(step),
                piece,
                vel * (0.6 + 0.4 * e),
            );
        }
        let mut count = 0usize;
        for step in 0..16 {
            if groove.perc[step] != 0
                && (peak || style == DrumStyle::Full || style == DrumStyle::Half)
            {
                let piece = palette.perc[count % 2];
                count += 1;
                hit(&mut score.perc, step_beat(step), piece, 0.45 + 0.3 * e);
            }
        }
    }
}

/// Writes the bass line for one bar.
pub fn emit_bass(
    score: &mut Score,
    ctx: &BarCtx<'_>,
    style: BassStyle,
    groove: &Groove,
    rng: &mut Rand,
) {
    let vel0 = 0.55 + 0.4 * ctx.energy;
    let span = ctx.span();
    for (slot, chord) in ctx.chords.iter().enumerate() {
        let start = ctx.beat0 + slot as f64 * span;
        let root = chord.bass;
        let out = &mut score.bass;
        match style {
            BassStyle::Sustain => note(out, start, span * 0.97, root, vel0),
            BassStyle::Eighths => {
                let n = (span * 2.0) as usize;
                for k in 0..n {
                    let midi = if k % 4 == 3 { root + 12.0 } else { root };
                    let accent = if k % 2 == 0 { 1.0 } else { 0.78 };
                    note(out, start + k as f64 * 0.5, 0.45, midi, vel0 * accent);
                }
            }
            BassStyle::Sixteenths => {
                let n = (span * 4.0) as usize;
                for k in 0..n {
                    let midi = if k % 8 == 6 { root + 12.0 } else { root };
                    let accent = if k % 4 == 0 { 1.0 } else { 0.6 };
                    note(out, start + k as f64 * 0.25, 0.22, midi, vel0 * accent);
                }
            }
            BassStyle::RootFifth => {
                note(out, start, span * 0.35, root, vel0);
                note(
                    out,
                    start + span * 0.375,
                    span * 0.12,
                    chord.fifth,
                    vel0 * 0.75,
                );
                note(out, start + span * 0.5, span * 0.22, root, vel0 * 0.9);
                note(
                    out,
                    start + span * 0.875,
                    span * 0.12,
                    root + 12.0,
                    vel0 * 0.7,
                );
            }
            BassStyle::Sync => {
                let mut steps: Vec<usize> = (0..16)
                    .filter(|s| groove.kick[*s] != 0 && (*s as f64) < span * 4.0)
                    .collect();
                if steps.is_empty() {
                    steps.push(0);
                }
                if steps[0] != 0 {
                    steps.insert(0, 0);
                }
                if rng.chance(0.35) && span * 4.0 > 14.0 {
                    steps.push(14);
                }
                let total = span * 4.0;
                for (i, step) in steps.iter().enumerate() {
                    let next = steps.get(i + 1).map_or(total, |n| *n as f64);
                    let len = ((next - *step as f64) * 0.25 * 0.9).max(0.15);
                    let midi = match i % 4 {
                        3 => chord.fifth,
                        2 if rng.chance(0.4) => root + 12.0,
                        _ => root,
                    };
                    note(
                        out,
                        start + *step as f64 * 0.25,
                        len,
                        midi,
                        vel0 * if *step == 0 { 1.0 } else { 0.85 },
                    );
                }
            }
            BassStyle::Walking => {
                for k in 0..(span as usize).max(1) {
                    let accent = if k == 0 { 1.0 } else { 0.8 };
                    note(out, start + k as f64, 0.92, chord.walk[k], vel0 * accent);
                }
            }
            BassStyle::Octaves => {
                let n = (span * 2.0) as usize;
                for k in 0..n {
                    let midi = if k % 2 == 1 { root + 12.0 } else { root };
                    note(
                        out,
                        start + k as f64 * 0.5,
                        0.4,
                        midi,
                        vel0 * if k % 2 == 0 { 1.0 } else { 0.75 },
                    );
                }
            }
            BassStyle::Offbeat => {
                let n = (span * 2.0) as usize;
                for k in 0..n {
                    if k % 2 == 1 {
                        note(out, start + k as f64 * 0.5, 0.38, root, vel0);
                    } else if k == 0 {
                        note(out, start, 0.2, root, vel0 * 0.6);
                    }
                }
            }
        }
    }
}

/// Writes sustained pads and rhythmic chord parts for one bar.
pub fn emit_comp(
    score: &mut Score,
    ctx: &BarCtx<'_>,
    comp: CompStyle,
    pad_on: bool,
    stab_steps: &[usize],
    rng: &mut Rand,
) {
    let span = ctx.span();
    let vel = 0.4 + 0.45 * ctx.energy;
    for (slot, chord) in ctx.chords.iter().enumerate() {
        let start = ctx.beat0 + slot as f64 * span;
        if pad_on {
            for &m in &chord.midis {
                note(&mut score.pad, start, span * 1.02, m, vel * 0.8);
            }
        }
        let tones = &chord.midis;
        let out = &mut score.keys;
        match comp {
            CompStyle::None => {}
            CompStyle::Stabs => {
                for &step in stab_steps {
                    let beat = step as f64 * 0.25;
                    if beat >= slot as f64 * span && beat < (slot + 1) as f64 * span {
                        for &m in tones {
                            note(out, ctx.beat0 + beat, 0.38, m, vel * 0.9);
                        }
                    }
                }
            }
            CompStyle::Pump => {
                for q in 0..(span as usize).max(1) {
                    for &m in tones {
                        note(out, start + q as f64, 0.45, m, vel * 0.85);
                    }
                }
            }
            CompStyle::Broken => {
                let n = (span * 2.0) as usize;
                for k in 0..n {
                    let m = tones[k % tones.len()] + if k % 4 == 3 { 12.0 } else { 0.0 };
                    note(
                        out,
                        start + k as f64 * 0.5,
                        0.55,
                        m,
                        vel * if k % 2 == 0 { 1.0 } else { 0.7 },
                    );
                }
            }
            CompStyle::Strum => {
                for half in 0..(span / 2.0).ceil() as usize {
                    for (i, &m) in tones.iter().enumerate() {
                        let jitter = rng.uniform(0.0, 0.01);
                        note(
                            out,
                            start + half as f64 * 2.0 + i as f64 * 0.045 + jitter,
                            1.9,
                            m,
                            vel * (1.0 - i as f64 * 0.04),
                        );
                    }
                }
            }
        }
    }
}

/// Writes an arpeggio over `tones` using the groove's arpeggio mask.
pub fn emit_arp(
    score: &mut Score,
    ctx: &BarCtx<'_>,
    mask: &[u8],
    bar_index: usize,
    rng: &mut Rand,
) {
    let span = ctx.span();
    for (slot, chord) in ctx.chords.iter().enumerate() {
        let mut seq: Vec<f64> = chord.midis.clone();
        let top = seq.last().copied().unwrap_or(72.0);
        seq.push(chord.midis[0] + 12.0);
        seq.push(top + 7.0);
        if (bar_index + slot) % 2 == 1 {
            seq.reverse();
        }
        let first = (slot as f64 * span * 4.0) as usize;
        let last = ((slot + 1) as f64 * span * 4.0) as usize;
        let mut k = 0usize;
        for step in first..last.min(16) {
            if mask.get(step).copied().unwrap_or(0) == 0 {
                continue;
            }
            let humanize = rng.uniform(0.85, 1.0);
            note(
                &mut score.arp,
                ctx.beat0 + step as f64 * 0.25,
                0.5,
                seq[k % seq.len()],
                (0.35 + 0.45 * ctx.energy) * humanize,
            );
            k += 1;
        }
    }
}

/// Writes the string section for one bar.
pub fn emit_strings(score: &mut Score, ctx: &BarCtx<'_>, style: StringStyle) {
    let span = ctx.span();
    let vel = 0.35 + 0.5 * ctx.energy;
    for (slot, chord) in ctx.chords.iter().enumerate() {
        let start = ctx.beat0 + slot as f64 * span;
        let tones: Vec<f64> = chord.midis.iter().map(|m| m - 12.0).collect();
        match style {
            StringStyle::Sustain => {
                for &m in tones.iter().chain(chord.midis.iter().take(1)) {
                    note(&mut score.strings, start, span * 1.03, m, vel);
                }
            }
            StringStyle::Ostinato8 | StringStyle::Ostinato16 => {
                let unit = if style == StringStyle::Ostinato8 {
                    0.5
                } else {
                    0.25
                };
                let n = (span / unit) as usize;
                let seq = [0usize, 1, 2, 1];
                for k in 0..n {
                    let m = tones[seq[k % 4] % tones.len()] + if k % 8 == 7 { 12.0 } else { 0.0 };
                    note(
                        &mut score.strings,
                        start + k as f64 * unit,
                        unit * 0.8,
                        m,
                        vel * if k % 4 == 0 { 1.0 } else { 0.8 },
                    );
                }
            }
            StringStyle::Pizzicato => {
                for k in 0..(span * 2.0) as usize {
                    let m = chord.midis[k % chord.midis.len()];
                    note(
                        &mut score.strings,
                        start + k as f64 * 0.5,
                        0.25,
                        m,
                        vel * 0.9,
                    );
                }
            }
        }
    }
}

/// Writes brass stabs for one bar.
pub fn emit_brass(score: &mut Score, ctx: &BarCtx<'_>) {
    let vel = 0.5 + 0.45 * ctx.energy;
    let Some(chord) = ctx.chords.first() else {
        return;
    };
    let tones: Vec<f64> = chord.midis.iter().map(|m| m - 12.0).collect();
    for &m in &tones {
        note(&mut score.brass, ctx.beat0, 1.5, m, vel);
        note(&mut score.brass, ctx.beat0 + 2.5, 0.8, m, vel * 0.85);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::kit::Kit;
    use crate::audio::palette::{PaletteRequest, choose};
    use crate::registry::audio;

    /// Builds an empty score for pattern tests.
    fn empty_score() -> Score {
        let palette = choose(
            &PaletteRequest {
                synth_mode: "supersaw",
                region_lead: None,
                region_kit: None,
                chip_quality: false,
                feeling_brightness: 1.0,
                lyric_flavor: "epic",
                has_vocals: true,
                orchestral_theme: false,
                full_random: false,
            },
            &mut Rand::new(1),
        );
        Score::new("t".into(), Vec::new(), palette)
    }

    /// Builds a chord voicing for pattern tests.
    fn voicing() -> ChordVoicing {
        ChordVoicing {
            degree: 0,
            midis: vec![60.0, 64.0, 67.0],
            bass: 36.0,
            fifth: 43.0,
            walk: [36.0, 38.0, 40.0, 43.0],
        }
    }

    /// Checks that a full drum pattern includes kick, snare and hats.
    #[test]
    fn full_drums_hit_kick_snare_and_hats() {
        let reg = audio();
        let groove = &reg.grooves["four_on_floor"];
        let chords = [voicing()];
        let ctx = BarCtx {
            beat0: 8.0,
            section: Section::Chorus,
            in_section: 1,
            section_bars: 8,
            energy: 1.0,
            chords: &chords,
            fill: false,
        };
        let mut score = empty_score();
        score.palette.kit = Kit::Acoustic;
        emit_drums(
            &mut score,
            &ctx,
            DrumStyle::Full,
            groove,
            &mut Rand::new(2),
            (true, true),
        );
        assert!(score.drums.iter().any(|h| h.piece == Piece::Kick));
        assert!(score.drums.iter().any(|h| h.piece == Piece::Snare));
        assert!(score.perc.iter().any(|h| h.piece == Piece::HatClosed));
        assert!(score.drums.iter().all(|h| h.beat >= 8.0 && h.beat < 12.0));
    }

    /// Checks that every bass style stays inside the bar.
    #[test]
    fn every_bass_style_stays_inside_the_bar() {
        let reg = audio();
        let groove = &reg.grooves["four_on_floor"];
        let chords = [voicing()];
        for style in [
            BassStyle::Sustain,
            BassStyle::Eighths,
            BassStyle::Sixteenths,
            BassStyle::RootFifth,
            BassStyle::Sync,
            BassStyle::Walking,
            BassStyle::Octaves,
            BassStyle::Offbeat,
        ] {
            let ctx = BarCtx {
                beat0: 4.0,
                section: Section::Verse,
                in_section: 0,
                section_bars: 4,
                energy: 0.8,
                chords: &chords,
                fill: false,
            };
            let mut score = empty_score();
            emit_bass(&mut score, &ctx, style, groove, &mut Rand::new(3));
            assert!(!score.bass.is_empty(), "{style:?}");
            assert!(
                score.bass.iter().all(|n| n.beat >= 4.0 && n.beat < 8.0),
                "{style:?} leaves the bar"
            );
        }
    }

    /// Checks that fills replace the end of the bar.
    #[test]
    fn fills_replace_the_end_of_the_bar() {
        let reg = audio();
        let groove = &reg.grooves["four_on_floor"];
        let chords = [voicing()];
        let ctx = BarCtx {
            beat0: 0.0,
            section: Section::Verse,
            in_section: 3,
            section_bars: 4,
            energy: 0.9,
            chords: &chords,
            fill: true,
        };
        let mut score = empty_score();
        emit_drums(
            &mut score,
            &ctx,
            DrumStyle::Full,
            groove,
            &mut Rand::new(4),
            (true, false),
        );
        let late = score.drums.iter().filter(|h| h.beat >= 3.0).count();
        assert!(late >= 2);
    }

    /// Checks that chord comping and strings produce notes.
    #[test]
    fn comp_and_strings_produce_notes() {
        let chords = [voicing()];
        let ctx = BarCtx {
            beat0: 0.0,
            section: Section::Chorus,
            in_section: 0,
            section_bars: 4,
            energy: 1.0,
            chords: &chords,
            fill: false,
        };
        let mut score = empty_score();
        for style in [
            CompStyle::Stabs,
            CompStyle::Pump,
            CompStyle::Broken,
            CompStyle::Strum,
        ] {
            emit_comp(
                &mut score,
                &ctx,
                style,
                true,
                &[2, 6, 10, 14],
                &mut Rand::new(1),
            );
        }
        emit_strings(&mut score, &ctx, StringStyle::Ostinato8);
        emit_brass(&mut score, &ctx);
        assert!(score.keys.len() > 10 && !score.pad.is_empty());
        assert!(!score.strings.is_empty() && !score.brass.is_empty());
    }
}
