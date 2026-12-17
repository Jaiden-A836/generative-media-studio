//! Performance: turns a [`Score`] into audio and routes it to the stems.
//!
//! Every note becomes a job with its own seeded generator, jobs are
//! synthesized in parallel batches, and the results are mixed in score order
//! so the output is identical from run to run.

use std::thread;

use super::fx::{self, FxKind};
use super::kit::{self, Kit, Piece};
use super::patch::{self, NoteSpec, Patch};
use super::phonetics::Syllable;
use super::score::{ChoirNote, Note, Score, Section, SungNote, VocalStyle};
use super::voice::{self, Speaker};
use super::{ALL_INSTRUMENTS, Instrument, Stereo, midi_to_hz};
use crate::rng::Rand;

/// The stereo stem buffers that notes are mixed into.
pub struct StemBus {
    stems: [Stereo; 8],
    sample_rate: u32,
    total_samples: usize,
    stereo_width: f64,
}

impl StemBus {
    /// Allocates silent stems of `total_samples` frames.
    pub fn new(total_samples: usize, sample_rate: u32, stereo_width: f64) -> Self {
        Self {
            stems: std::array::from_fn(|_| Stereo::silent(total_samples)),
            sample_rate,
            total_samples,
            stereo_width,
        }
    }

    /// Adds a mono note to a stem with constant-power panning.
    pub fn mix(&mut self, stem: Instrument, note: &[f64], start_sec: f64, pan: f64, amp: f64) {
        if start_sec < 0.0 {
            return;
        }
        let pan = (pan * self.stereo_width).clamp(-0.95, 0.95);
        let gain_left = (0.5 * (1.0 - pan)).sqrt() * amp;
        let gain_right = (0.5 * (1.0 + pan)).sqrt() * amp;
        let start = (start_sec * f64::from(self.sample_rate)) as usize;
        let end = self.total_samples.min(start + note.len());
        if end <= start {
            return;
        }
        let target = &mut self.stems[stem.index()];
        for (offset, &sample) in note[..end - start].iter().enumerate() {
            target.left[start + offset] += (sample * gain_left) as f32;
            target.right[start + offset] += (sample * gain_right) as f32;
        }
    }

    /// Consumes the bus, returning the stems in [`ALL_INSTRUMENTS`] order.
    pub fn into_stems(self) -> [Stereo; 8] {
        self.stems
    }
}

/// Fixed inputs for performing a score.
pub struct PerformCtx {
    pub sample_rate: u32,
    pub beat_sec: f64,
    pub swing: f64,
    pub brightness: f64,
}

/// A sound to perform: a patch note, a drum hit, a sung syllable, a choir note or an effect.
enum Voice {
    Patch(Patch, NoteSpec),
    Hit(Kit, Piece, f64),
    Sung {
        syllable: Syllable,
        hz: f64,
        from: Option<f64>,
        dur: f64,
        vel: f64,
        speaker: Speaker,
    },
    Choir {
        vowel: &'static str,
        hz: f64,
        dur: f64,
        vel: f64,
        speaker: Speaker,
    },
    Fx(FxKind, f64, f64, [f64; 3]),
}

/// One sound to render, with its stem, start time, pan, level and seed.
struct Job {
    voice: Voice,
    stem: Instrument,
    start: f64,
    pan: f64,
    amp: f64,
    seed: u64,
}

/// Renders one job into audio and returns it with its lead-in time.
fn run(job: &Job, sr: u32) -> (Vec<f64>, f64) {
    let mut rng = Rand::new(job.seed);
    match &job.voice {
        Voice::Patch(p, spec) => (patch::render(*p, spec, &mut rng), 0.0),
        Voice::Hit(kit, piece, vel) => (kit::hit(*kit, *piece, *vel, sr, &mut rng), 0.0),
        Voice::Sung {
            syllable,
            hz,
            from,
            dur,
            vel,
            speaker,
        } => {
            let sung = voice::sing_syllable(
                syllable,
                voice::Tone {
                    hz: *hz,
                    dur: *dur,
                    vel: *vel,
                },
                *from,
                speaker,
                sr,
                &mut rng,
            );
            (sung.audio, sung.lead)
        }
        Voice::Choir {
            vowel,
            hz,
            dur,
            vel,
            speaker,
        } => (
            voice::choir_note(
                vowel,
                voice::Tone {
                    hz: *hz,
                    dur: *dur,
                    vel: *vel,
                },
                3,
                speaker,
                sr,
                &mut rng,
            ),
            0.0,
        ),
        Voice::Fx(kind, dur, gain, chord) => {
            (fx::render(*kind, *dur, sr, *gain, chord, &mut rng), 0.0)
        }
    }
}

/// Renders the queued jobs in parallel and mixes them into the stems.
fn flush(jobs: &mut Vec<Job>, bus: &mut StemBus, sr: u32) {
    if jobs.is_empty() {
        return;
    }
    let workers = thread::available_parallelism()
        .map_or(2, usize::from)
        .clamp(1, 8);
    let chunk = jobs.len().div_ceil(workers);
    let mut results: Vec<(Vec<f64>, f64)> = Vec::with_capacity(jobs.len());
    thread::scope(|scope| {
        let handles: Vec<_> = jobs
            .chunks(chunk)
            .map(|part| scope.spawn(move || part.iter().map(|j| run(j, sr)).collect::<Vec<_>>()))
            .collect();
        for handle in handles {
            if let Ok(part) = handle.join() {
                results.extend(part);
            }
        }
    });
    for (job, (audio, lead)) in jobs.iter().zip(results) {
        bus.mix(job.stem, &audio, job.start - lead, job.pan, job.amp);
    }
    jobs.clear();
}

/// Performs a whole score into `bus`.
pub fn perform(score: &Score, ctx: &PerformCtx, bus: &mut StemBus, rng: &mut Rand) {
    let sr = ctx.sample_rate;
    let beat_sec = ctx.beat_sec;
    let pal = score.palette;
    let mut jobs: Vec<Job> = Vec::new();
    const BATCH: usize = 192;

    let scale_at = |beat: f64| -> f64 {
        let idx = ((beat / 4.0).floor().max(0.0) as usize).min(score.bars.len().saturating_sub(1));
        score.bars.get(idx).map_or(1.0, |b| b.cue_scale)
    };
    let time_of = |beat: f64, rng: &mut Rand, human: f64| -> f64 {
        let sixteenth = beat * 4.0;
        let nearest = sixteenth.round();
        let swung = if (sixteenth - nearest).abs() < 0.02 && (nearest as i64).rem_euclid(2) == 1 {
            ctx.swing * 0.25
        } else {
            0.0
        };
        (beat + swung) * beat_sec + rng.gaussian(0.0, human)
    };

    let push = |jobs: &mut Vec<Job>, bus: &mut StemBus, job: Job| {
        jobs.push(job);
        if jobs.len() >= BATCH {
            flush(jobs, bus, sr);
        }
    };

    let spec_for = |n: &Note, hz_shift: f64| NoteSpec {
        hz: midi_to_hz(n.midi + hz_shift),
        hold: (n.len * beat_sec).max(0.04),
        vel: (n.vel * scale_at(n.beat)).clamp(0.05, 1.0),
        bright: ctx.brightness,
        sample_rate: sr,
    };

    for h in &score.drums {
        let pan = match h.piece {
            Piece::Tom(hz) => ((hz - 170.0) / 300.0).clamp(-0.4, 0.4),
            Piece::Crash => 0.35,
            Piece::Ride => 0.3,
            Piece::Snare | Piece::Rim | Piece::Clap => 0.04,
            _ => 0.0,
        };
        let seed = rng.next_u64();
        let start = time_of(h.beat, rng, pal.human * 0.4);
        push(
            &mut jobs,
            bus,
            Job {
                voice: Voice::Hit(
                    pal.kit,
                    h.piece,
                    (h.vel * scale_at(h.beat)).clamp(0.05, 1.0),
                ),
                stem: Instrument::Drums,
                start,
                pan,
                amp: 1.0,
                seed,
            },
        );
    }
    flush(&mut jobs, bus, sr);

    for (i, h) in score.perc.iter().enumerate() {
        let pan = match h.piece {
            Piece::HatClosed | Piece::HatOpen => -0.25,
            _ => 0.3 * if i % 2 == 0 { 1.0 } else { -0.6 },
        };
        let seed = rng.next_u64();
        let start = time_of(h.beat, rng, pal.human * 0.4);
        push(
            &mut jobs,
            bus,
            Job {
                voice: Voice::Hit(
                    pal.kit,
                    h.piece,
                    (h.vel * scale_at(h.beat)).clamp(0.05, 1.0),
                ),
                stem: Instrument::Beats,
                start,
                pan,
                amp: 0.9,
                seed,
            },
        );
    }
    flush(&mut jobs, bus, sr);

    let melodic = |notes: &[Note],
                   patch: Patch,
                   stem: Instrument,
                   pan_of: &dyn Fn(usize, &Note) -> f64,
                   amp: f64,
                   echo: f64,
                   jobs: &mut Vec<Job>,
                   bus: &mut StemBus,
                   rng: &mut Rand| {
        for (i, n) in notes.iter().enumerate() {
            let spec = spec_for(n, 0.0);
            let start = time_of(n.beat, rng, pal.human);
            let pan = pan_of(i, n);
            let seed = rng.next_u64();
            push(
                jobs,
                bus,
                Job {
                    voice: Voice::Patch(patch, spec),
                    stem,
                    start,
                    pan,
                    amp,
                    seed,
                },
            );
            if echo > 0.0 {
                push(
                    jobs,
                    bus,
                    Job {
                        voice: Voice::Patch(
                            patch,
                            NoteSpec {
                                vel: spec.vel * 0.8,
                                ..spec
                            },
                        ),
                        stem,
                        start: start + beat_sec * 0.75,
                        pan: -pan * 1.5 + 0.2,
                        amp: amp * echo,
                        seed,
                    },
                );
            }
        }
    };

    melodic(
        &score.bass,
        pal.bass,
        Instrument::Bass,
        &|_, _| 0.0,
        0.9,
        0.0,
        &mut jobs,
        bus,
        rng,
    );
    flush(&mut jobs, bus, sr);

    melodic(
        &score.pad,
        pal.pad,
        Instrument::Synths,
        &|i, _| if i % 2 == 0 { -0.4 } else { 0.4 },
        0.55,
        0.0,
        &mut jobs,
        bus,
        rng,
    );
    melodic(
        &score.keys,
        pal.keys,
        Instrument::Synths,
        &|_, n| ((n.midi - 64.0) / 30.0).clamp(-0.4, 0.4),
        0.75,
        0.0,
        &mut jobs,
        bus,
        rng,
    );
    melodic(
        &score.arp,
        pal.arp,
        Instrument::Synths,
        &|i, _| if i % 2 == 0 { 0.3 } else { -0.3 },
        0.6,
        pal.echo * 0.8,
        &mut jobs,
        bus,
        rng,
    );
    flush(&mut jobs, bus, sr);

    melodic(
        &score.lead,
        pal.lead,
        Instrument::Lead,
        &|_, _| -0.08,
        0.85,
        pal.echo,
        &mut jobs,
        bus,
        rng,
    );
    melodic(
        &score.counter,
        pal.counter,
        Instrument::Lead,
        &|_, _| 0.22,
        0.7,
        pal.echo,
        &mut jobs,
        bus,
        rng,
    );
    flush(&mut jobs, bus, sr);

    melodic(
        &score.strings,
        pal.strings,
        Instrument::Orchestral,
        &|_, n| if n.midi < 60.0 { -0.35 } else { 0.35 },
        0.75,
        0.0,
        &mut jobs,
        bus,
        rng,
    );
    melodic(
        &score.brass,
        pal.brass,
        Instrument::Orchestral,
        &|_, _| 0.12,
        0.8,
        0.0,
        &mut jobs,
        bus,
        rng,
    );
    flush(&mut jobs, bus, sr);

    for ev in &score.fx {
        let seed = rng.next_u64();
        let chord = ev.chord_midi.map(midi_to_hz);
        push(
            &mut jobs,
            bus,
            Job {
                voice: Voice::Fx(ev.kind, ev.len * beat_sec, ev.gain, chord),
                stem: Instrument::Cinematic,
                start: ev.beat * beat_sec,
                pan: 0.0,
                amp: 1.0,
                seed,
            },
        );
    }
    for (idx, bar) in score.bars.iter().enumerate() {
        if bar.accent && bar.instruments.contains(&Instrument::Cinematic) {
            let seed = rng.next_u64();
            push(
                &mut jobs,
                bus,
                Job {
                    voice: Voice::Fx(FxKind::Impact, beat_sec * 4.0, 0.8 * bar.energy, [0.0; 3]),
                    stem: Instrument::Cinematic,
                    start: idx as f64 * 4.0 * beat_sec,
                    pan: 0.0,
                    amp: 1.0,
                    seed,
                },
            );
        }
    }
    flush(&mut jobs, bus, sr);

    let mut sung: Vec<&SungNote> = score.vocals.iter().collect();
    sung.sort_by(|a, b| a.note.beat.total_cmp(&b.note.beat));
    let mut last_main_end: Option<(f64, f64)> = None;
    for s in sung {
        let n = &s.note;
        let from = if s.harmony {
            None
        } else {
            match last_main_end {
                Some((end, hz)) if n.beat - end < 0.3 && n.beat >= end - 0.01 => Some(hz),
                _ => None,
            }
        };
        let hz = midi_to_hz(n.midi);
        if !s.harmony {
            last_main_end = Some((n.beat + n.len, hz));
        }
        let mut speaker = pal.singer;
        if s.harmony {
            speaker.formant_scale *= 1.04;
            speaker.vibrato *= 0.7;
        }
        let seed = rng.next_u64();
        let start = time_of(n.beat, rng, pal.human * 0.5);
        push(
            &mut jobs,
            bus,
            Job {
                voice: Voice::Sung {
                    syllable: s.syllable.clone(),
                    hz,
                    from,
                    dur: (n.len * beat_sec).max(0.1),
                    vel: (n.vel * scale_at(n.beat)).clamp(0.1, 1.2),
                    speaker,
                },
                stem: Instrument::Vocals,
                start,
                pan: if s.harmony { 0.3 } else { -0.02 },
                amp: 1.0,
                seed,
            },
        );
    }
    flush(&mut jobs, bus, sr);

    for (i, c) in score.choir.iter().enumerate() {
        let ChoirNote { note, vowel } = c;
        let high = note.midi >= 66.0;
        let mut speaker = if high {
            Speaker::soprano()
        } else {
            Speaker::alto()
        };
        if pal.vocal == VocalStyle::Vocoder {
            speaker.robot = true;
            speaker.vibrato = 0.0;
        }
        let seed = rng.next_u64();
        push(
            &mut jobs,
            bus,
            Job {
                voice: Voice::Choir {
                    vowel,
                    hz: midi_to_hz(note.midi),
                    dur: (note.len * beat_sec).max(0.15),
                    vel: (note.vel * scale_at(note.beat)).clamp(0.1, 1.0),
                    speaker,
                },
                stem: Instrument::Vocals,
                start: note.beat * beat_sec,
                pan: if i % 2 == 0 { -0.3 } else { 0.3 },
                amp: 0.8,
                seed,
            },
        );
    }
    flush(&mut jobs, bus, sr);
}

/// Instruments in stem order, for iterating alongside [`StemBus::into_stems`].
pub fn stem_order() -> [Instrument; 8] {
    ALL_INSTRUMENTS
}

/// True when `section` should read as a climax in summaries.
pub fn is_peak(section: Section) -> bool {
    section.is_peak()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Checks that mixing keeps samples in bounds and respects panning.
    #[test]
    fn mixing_respects_bounds_and_pan() {
        let mut bus = StemBus::new(100, 1000, 1.0);
        bus.mix(Instrument::Synths, &[1.0; 50], 0.08, 0.9, 1.0);
        bus.mix(Instrument::Synths, &[1.0; 10], 5.0, 0.0, 1.0);
        let stems = bus.into_stems();
        let synths = &stems[Instrument::Synths.index()];
        assert_eq!(synths.left[79], 0.0);
        assert!(synths.right[80] > synths.left[80]);
        assert_eq!(synths.left[99], synths.left[80]);
    }
}
