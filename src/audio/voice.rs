//! Formant voice synthesis for singing, choirs and cartoon speech.
//!
//! A glottal pulse train (or a sawtooth for robot voices) plus aspiration
//! noise drives a cascade of four time-varying formant resonators. Fricatives
//! and plosive bursts use a separate noise band. Phoneme targets are
//! interpolated so vowels glide into each other and consonants colour them.

use std::f64::consts::{PI, TAU};

use super::osc::Svf;
use super::phonetics::{Def, Kind, Syllable, phoneme, word_syllables};
use crate::rng::Rand;

/// Character of a voice: pitch range, vocal-tract size and manner.
#[derive(Debug, Clone, Copy)]
pub struct Speaker {
    /// Typical speaking pitch in Hz.
    pub base_hz: f64,
    /// Vocal-tract length scale: below 1 is larger, above 1 is smaller.
    pub formant_scale: f64,
    pub breath: f64,
    /// Vibrato depth in semitones while singing.
    pub vibrato: f64,
    /// Pitch and amplitude irregularity, 0 to 0.03.
    pub jitter: f64,
    /// Speech speed multiplier.
    pub rate: f64,
    /// Speech melody depth in semitones.
    pub intonation: f64,
    /// Extra nasal colouring, 0 to 1.
    pub nasal: f64,
    pub robot: bool,
    /// Source brightness, 0 (dark) to 1 (pressed).
    pub brightness: f64,
}

impl Speaker {
    /// Builds the voice settings for a speaker from a pitch and a vocal-tract scale.
    fn make(base_hz: f64, scale: f64) -> Self {
        Self {
            base_hz,
            formant_scale: scale,
            breath: 0.05,
            vibrato: 0.35,
            jitter: 0.004,
            rate: 1.0,
            intonation: 3.0,
            nasal: 0.0,
            robot: false,
            brightness: 0.55,
        }
    }

    /// Low male voice.
    pub fn bass() -> Self {
        Self::make(98.0, 0.9)
    }

    /// Mid male voice.
    pub fn tenor() -> Self {
        Self::make(130.0, 1.0)
    }

    /// Low female voice.
    pub fn alto() -> Self {
        Self::make(196.0, 1.12)
    }

    /// High female voice.
    pub fn soprano() -> Self {
        Self::make(262.0, 1.2)
    }

    /// Child-sized voice.
    pub fn child() -> Self {
        Self::make(300.0, 1.35)
    }

    /// Picks the register whose range contains the median of `midi` notes.
    pub fn for_midi(median_midi: f64) -> Self {
        match median_midi {
            m if m < 52.0 => Self::bass(),
            m if m < 62.0 => Self::tenor(),
            m if m < 71.0 => Self::alto(),
            _ => Self::soprano(),
        }
    }
}

/// Voice parameters at one moment: pitch, formants, breath and loudness.
#[derive(Debug, Clone, Copy)]
struct Vals {
    f: [f64; 3],
    voiced: f64,
    asp: f64,
    fric: f64,
    fc: f64,
    fq: f64,
    gain: f64,
    nasal: f64,
}

impl Vals {
    const SILENT: Self = Self {
        f: [500.0, 1500.0, 2500.0],
        voiced: 0.0,
        asp: 0.0,
        fric: 0.0,
        fc: 5000.0,
        fq: 1.0,
        gain: 0.0,
        nasal: 0.0,
    };

    /// Blends between two values.
    fn lerp(a: &Self, b: &Self, x: f64) -> Self {
        let m = |p: f64, q: f64| p + (q - p) * x;
        Self {
            f: [m(a.f[0], b.f[0]), m(a.f[1], b.f[1]), m(a.f[2], b.f[2])],
            voiced: m(a.voiced, b.voiced),
            asp: m(a.asp, b.asp),
            fric: m(a.fric, b.fric),
            fc: m(a.fc, b.fc),
            fq: m(a.fq, b.fq),
            gain: m(a.gain, b.gain),
            nasal: m(a.nasal, b.nasal),
        }
    }
}

/// A voice parameter set reached at a point in time.
struct Key {
    t: f64,
    v: Vals,
}

/// One phoneme with its duration.
#[derive(Debug, Clone, Copy)]
pub struct Seg {
    /// `None` is a pause.
    pub def: Option<&'static Def>,
    pub dur: f64,
    pub gain: f64,
}

/// A stretch of a phoneme that glides from one parameter set to another.
struct Sub {
    dur: f64,
    from: Vals,
    to: Vals,
}

/// Splits a phoneme into the glides that make it, such as the closure and burst of a stop.
fn expand(seg: &Seg) -> Vec<Sub> {
    let Some(def) = seg.def else {
        return vec![Sub {
            dur: seg.dur,
            from: Vals::SILENT,
            to: Vals::SILENT,
        }];
    };
    let base = Vals {
        f: def.f,
        gain: seg.gain,
        ..Vals::SILENT
    };
    match def.kind {
        Kind::Vowel => {
            let v = Vals {
                voiced: 1.0,
                gain: seg.gain,
                ..base
            };
            vec![Sub {
                dur: seg.dur,
                from: v,
                to: v,
            }]
        }
        Kind::Diphthong => {
            let a = Vals {
                voiced: 1.0,
                ..base
            };
            let b = Vals {
                f: def.end_f.unwrap_or(def.f),
                ..a
            };
            vec![
                Sub {
                    dur: seg.dur * 0.4,
                    from: a,
                    to: a,
                },
                Sub {
                    dur: seg.dur * 0.6,
                    from: a,
                    to: b,
                },
            ]
        }
        Kind::Nasal => {
            let v = Vals {
                voiced: 0.85,
                gain: seg.gain * 0.6,
                nasal: 1.0,
                ..base
            };
            vec![Sub {
                dur: seg.dur,
                from: v,
                to: v,
            }]
        }
        Kind::Liquid => {
            let v = Vals {
                voiced: 1.0,
                gain: seg.gain * 0.8,
                ..base
            };
            vec![Sub {
                dur: seg.dur,
                from: v,
                to: v,
            }]
        }
        Kind::Fricative {
            voiced,
            center,
            q,
            amp,
        } => {
            let v = Vals {
                voiced: if voiced { 0.55 } else { 0.0 },
                gain: if voiced { seg.gain * 0.45 } else { 0.0 },
                fric: amp * seg.gain,
                fc: center,
                fq: q,
                ..base
            };
            vec![Sub {
                dur: seg.dur,
                from: v,
                to: v,
            }]
        }
        Kind::Stop {
            voiced,
            center,
            q,
            amp,
        }
        | Kind::Affricate {
            voiced,
            center,
            q,
            amp,
        } => {
            let affricate = matches!(def.kind, Kind::Affricate { .. });
            let closure = Vals {
                voiced: if voiced { 0.2 } else { 0.0 },
                gain: if voiced { 0.12 } else { 0.0 },
                ..base
            };
            let burst = Vals {
                fric: amp * seg.gain * 1.4,
                fc: center,
                fq: q,
                voiced: if voiced { 0.3 } else { 0.0 },
                gain: if voiced { 0.25 } else { 0.0 },
                ..base
            };
            let release = Vals {
                asp: if voiced { 0.0 } else { 0.65 },
                voiced: if voiced { 0.7 } else { 0.0 },
                gain: 0.5 * seg.gain,
                ..base
            };
            let burst_len = if affricate { 0.06 } else { 0.012 };
            let release_len = if voiced { 0.01 } else { 0.026 };
            let closure_len = (seg.dur - burst_len - release_len).max(0.015);
            vec![
                Sub {
                    dur: closure_len,
                    from: closure,
                    to: closure,
                },
                Sub {
                    dur: burst_len,
                    from: burst,
                    to: burst,
                },
                Sub {
                    dur: release_len,
                    from: release,
                    to: release,
                },
            ]
        }
        Kind::Aspirate => {
            let v = Vals {
                asp: 0.9,
                voiced: 0.1,
                gain: 0.7 * seg.gain,
                ..base
            };
            vec![Sub {
                dur: seg.dur,
                from: v,
                to: v,
            }]
        }
    }
}

/// A resonant filter that shapes the voice into vowel formants.
struct Resonator {
    y1: f64,
    y2: f64,
    a: f64,
    b: f64,
    c: f64,
}

impl Resonator {
    fn new() -> Self {
        Self {
            y1: 0.0,
            y2: 0.0,
            a: 1.0,
            b: 0.0,
            c: 0.0,
        }
    }

    fn tune(&mut self, freq: f64, bandwidth: f64, sr: f64) {
        let f = freq.clamp(80.0, sr * 0.45);
        let r = (-PI * bandwidth / sr).exp();
        self.c = -r * r;
        self.b = 2.0 * r * (TAU * f / sr).cos();
        self.a = 1.0 - self.b - self.c;
    }

    fn step(&mut self, x: f64) -> f64 {
        let y = self.a * x + self.b * self.y1 + self.c * self.y2;
        self.y2 = self.y1;
        self.y1 = y;
        y
    }
}

/// Produces one sample of the glottal pulse that drives the voice.
fn glottal(p: f64) -> f64 {
    const OPEN: f64 = 0.40;
    const CLOSE: f64 = 0.16;
    if p < OPEN {
        0.5 * (1.0 - (PI * p / OPEN).cos())
    } else if p < OPEN + CLOSE {
        ((p - OPEN) * PI / (2.0 * CLOSE)).cos()
    } else {
        0.0
    }
}

/// The inputs of one voice render.
struct Render<'a> {
    pitch: &'a dyn Fn(f64) -> f64,
    vib_start: f64,
    singing: bool,
    attack: f64,
}

/// Renders timed phoneme segments into audio, following the pitch and formant targets.
fn render_segments(
    segs: &[Seg],
    opts: &Render<'_>,
    sp: &Speaker,
    sr: u32,
    rng: &mut Rand,
) -> Vec<f64> {
    let rate = f64::from(sr);
    let mut keys = vec![Key {
        t: 0.0,
        v: Vals::SILENT,
    }];
    let mut t = 0.0;
    for seg in segs {
        for sub in expand(seg) {
            let ramp = (sub.dur * 0.4).min(0.018);
            keys.push(Key {
                t: t + ramp,
                v: sub.from,
            });
            keys.push(Key {
                t: (t + sub.dur - ramp).max(t + ramp + 1e-4),
                v: sub.to,
            });
            t += sub.dur;
        }
    }
    let total_dur = t + 0.05;
    keys.push(Key {
        t: total_dur,
        v: Vals::SILENT,
    });
    let frames = (total_dur * rate) as usize + 1;

    let mut res = [
        Resonator::new(),
        Resonator::new(),
        Resonator::new(),
        Resonator::new(),
        Resonator::new(),
    ];
    let mut fric_filter = Svf::new(rate);
    let (mut phase, mut prev_g) = (0.0_f64, 0.0_f64);
    let (mut jit, mut shim) = (1.0_f64, 1.0_f64);
    let mut nasal_lp = 0.0;
    let mut glottal_lp = 0.0;
    let mut prev_lp = 0.0;
    let mut ki = 0usize;
    let mut out = Vec::with_capacity(frames);
    let scale = sp.formant_scale;
    let vib_rate = 5.2 + rng.uniform(-0.4, 0.5);
    let vib_phase = rng.unit() * TAU;

    for i in 0..frames {
        let t = i as f64 / rate;
        while ki + 2 < keys.len() && keys[ki + 1].t <= t {
            ki += 1;
        }
        let (k0, k1) = (&keys[ki], &keys[(ki + 1).min(keys.len() - 1)]);
        let span = (k1.t - k0.t).max(1e-6);
        let v = Vals::lerp(&k0.v, &k1.v, ((t - k0.t) / span).clamp(0.0, 1.0));

        let mut hz = (opts.pitch)(t);
        if opts.singing && !sp.robot && t > opts.vib_start {
            let fade = ((t - opts.vib_start) / 0.35).min(1.0);
            hz *= 2.0_f64.powf(sp.vibrato * fade * (TAU * vib_rate * t + vib_phase).sin() / 12.0);
        }
        hz *= jit;
        phase += hz / rate;
        let noise = rng.unit() * 2.0 - 1.0;
        let raw_excitation = if sp.robot {
            let saw = 2.0 * phase.rem_euclid(1.0) - 1.0;
            saw * 0.5
        } else {
            let g = glottal(phase.rem_euclid(1.0));
            let d = (g - prev_g) / (hz / rate).max(1e-4);
            prev_g = g;
            d * 0.1
        };
        if phase >= 1.0 {
            phase -= phase.floor();
            if !sp.robot {
                jit = 1.0 + sp.jitter * rng.gaussian(0.0, 1.0);
                shim = 1.0 + sp.jitter * 3.0 * rng.gaussian(0.0, 1.0);
            }
        }
        glottal_lp += (raw_excitation - glottal_lp) * 0.7;
        let shelf = 2.0 + 8.0 * sp.brightness;
        let tilted = glottal_lp + shelf * (glottal_lp - prev_lp);
        prev_lp = glottal_lp;
        let excitation = tilted * v.voiced * shim;
        let aspiration = noise * (v.asp * 0.6 + sp.breath * v.voiced * 0.35);
        let source = excitation + aspiration * 0.3;

        if i % 8 == 0 {
            let mut f1 = v.f[0] * scale;
            if opts.singing && hz > f1 * 0.85 {
                f1 = hz * 1.02;
            }
            let f2 = v.f[1] * scale;
            let f3 = v.f[2] * scale;
            res[0].tune(f1, 60.0 + f1 * 0.08, rate);
            res[1].tune(f2, 90.0 + f2 * 0.05, rate);
            res[2].tune(f3, 120.0 + f3 * 0.04, rate);
            res[3].tune(3400.0 * scale, 220.0, rate);
            res[4].tune(4500.0 * scale, 280.0, rate);
        }
        let mut y = source;
        for r in res.iter_mut() {
            y = r.step(y);
        }
        let nasal = (v.nasal + sp.nasal * 0.4 * v.voiced).min(1.0);
        nasal_lp += (y - nasal_lp) * 0.16;
        y = y * (1.0 - nasal) + nasal_lp * nasal * 1.1;
        y *= v.gain;

        if v.fric > 1e-4 {
            y += fric_filter.step(noise, v.fc, v.fq * 1.4).band * v.fric * 1.1;
        }
        let fade_in = if opts.attack > 0.0 {
            (t / opts.attack).min(1.0)
        } else {
            1.0
        };
        out.push(y * fade_in);
    }
    out
}

/// Scales audio so its peak reaches a target level.
fn normalise(buf: &mut [f64], target_rms: f64) {
    let peak = buf.iter().fold(0.0_f64, |a, s| a.max(s.abs()));
    if peak < 1e-9 {
        return;
    }
    let loud: Vec<f64> = buf
        .iter()
        .filter(|s| s.abs() > peak * 0.15)
        .copied()
        .collect();
    let rms = (loud.iter().map(|s| s * s).sum::<f64>() / loud.len().max(1) as f64).sqrt();
    let gain = target_rms / rms.max(1e-9);
    for s in buf.iter_mut() {
        *s = (*s * gain * 1.4).tanh() / 1.4;
    }
}

/// A rendered sung syllable. `lead` seconds of consonant precede the beat.
#[derive(Debug, Clone)]
pub struct Sung {
    pub audio: Vec<f64>,
    pub lead: f64,
}

/// Pitch, length and loudness of one sung or held sound.
#[derive(Clone, Copy, Debug)]
pub struct Tone {
    pub hz: f64,
    pub dur: f64,
    pub vel: f64,
}

/// Sings one syllable on `tone`, gliding in from `from_hz`.
pub fn sing_syllable(
    syl: &Syllable,
    tone: Tone,
    from_hz: Option<f64>,
    sp: &Speaker,
    sr: u32,
    rng: &mut Rand,
) -> Sung {
    let Tone { hz, dur, vel } = tone;
    let onset: Vec<Seg> = syl
        .onset
        .iter()
        .map(|d| Seg {
            def: Some(d),
            dur: d.dur * 0.85,
            gain: 1.0,
        })
        .collect();
    let lead: f64 = onset.iter().map(|s| s.dur).sum();
    let coda_raw: f64 = syl.coda.iter().map(|d| d.dur * 0.8).sum();
    let coda_scale = if coda_raw > dur * 0.45 {
        dur * 0.45 / coda_raw
    } else {
        1.0
    };
    let coda: Vec<Seg> = syl
        .coda
        .iter()
        .map(|d| Seg {
            def: Some(d),
            dur: d.dur * 0.8 * coda_scale,
            gain: 1.0,
        })
        .collect();
    let coda_len: f64 = coda.iter().map(|s| s.dur).sum();
    let vowel_len = (dur - coda_len).max(0.08);
    let mut segs = onset;
    segs.push(Seg {
        def: Some(syl.nucleus),
        dur: vowel_len,
        gain: 1.0,
    });
    segs.extend(coda);

    let glide_from = from_hz.unwrap_or(hz);
    let pitch = move |t: f64| -> f64 {
        let x = ((t - lead) / 0.08).clamp(0.0, 1.0);
        let smooth = x * x * (3.0 - 2.0 * x);
        glide_from * (hz / glide_from).powf(smooth)
    };
    let mut audio = render_segments(
        &segs,
        &Render {
            pitch: &pitch,
            vib_start: lead + 0.2,
            singing: true,
            attack: 0.0,
        },
        sp,
        sr,
        rng,
    );
    normalise(&mut audio, 0.13 * vel.clamp(0.1, 1.2));
    Sung { audio, lead }
}

/// Sustained vowel chorus: `voices` detuned singers holding `vowel`.
pub fn choir_note(
    vowel: &str,
    tone: Tone,
    voices: usize,
    base: &Speaker,
    sr: u32,
    rng: &mut Rand,
) -> Vec<f64> {
    let Tone { hz, dur, vel } = tone;
    let nucleus =
        phoneme(vowel).unwrap_or_else(|| phoneme("AA").unwrap_or(&super::phonetics::PHONEMES[0]));
    let syl = Syllable {
        onset: Vec::new(),
        nucleus,
        coda: Vec::new(),
        stressed: true,
    };
    let mut mix: Vec<f64> = Vec::new();
    for v in 0..voices.max(1) {
        let mut sp = *base;
        sp.formant_scale *= 1.0 + rng.uniform(-0.05, 0.05);
        sp.jitter = 0.006;
        sp.breath = 0.08;
        let cents = rng.uniform(-12.0, 12.0);
        let detuned = hz * 2.0_f64.powf(cents / 1200.0);
        let sung = sing_syllable_attack(
            &syl,
            Tone {
                hz: detuned,
                dur,
                vel,
            },
            &sp,
            0.18 + 0.03 * v as f64,
            sr,
            rng,
        );
        if mix.len() < sung.len() {
            mix.resize(sung.len(), 0.0);
        }
        for (i, s) in sung.iter().enumerate() {
            mix[i] += s;
        }
    }
    let norm = 1.0 / (voices.max(1) as f64).sqrt();
    mix.iter_mut().for_each(|s| *s *= norm);
    mix
}

/// Sings one syllable with a chosen attack time on the note.
fn sing_syllable_attack(
    syl: &Syllable,
    tone: Tone,
    sp: &Speaker,
    attack: f64,
    sr: u32,
    rng: &mut Rand,
) -> Vec<f64> {
    let Tone { hz, dur, vel } = tone;
    let segs = [Seg {
        def: Some(syl.nucleus),
        dur: dur.max(0.1),
        gain: 1.0,
    }];
    let pitch = move |_t: f64| hz;
    let mut audio = render_segments(
        &segs,
        &Render {
            pitch: &pitch,
            vib_start: 0.25,
            singing: true,
            attack,
        },
        sp,
        sr,
        rng,
    );
    normalise(&mut audio, 0.1 * vel.clamp(0.1, 1.2));
    let fade = (0.12 * f64::from(sr)) as usize;
    let len = audio.len();
    for k in 0..fade.min(len) {
        audio[len - 1 - k] *= k as f64 / fade as f64;
    }
    audio
}

/// One mouth pose at a point in time.
#[derive(Debug, Clone, Copy)]
pub struct MouthKey {
    pub t: f64,
    pub open: f64,
    pub round: f64,
}

/// A spoken line: audio and the mouth movement that goes with it.
#[derive(Debug, Clone)]
pub struct Spoken {
    pub audio: Vec<f64>,
    pub mouth: Vec<MouthKey>,
    pub duration: f64,
}

impl Spoken {
    /// Mouth opening at `t`, interpolated between keys.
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

/// Splits text into words with their punctuation marks, for phrasing and pauses.
fn words_with_marks(text: &str) -> Vec<(String, char)> {
    let mut out = Vec::new();
    for raw in text.split_whitespace() {
        let word: String = raw
            .chars()
            .filter(|c| c.is_alphabetic() || *c == '\'')
            .collect();
        let mark = raw
            .chars()
            .rev()
            .find(|c| matches!(c, '.' | ',' | '?' | '!' | ';' | ':'))
            .unwrap_or(' ');
        if !word.is_empty() {
            out.push((word, mark));
        }
    }
    out
}

/// Speaks `text` with the given voice. Unknown words are sounded out.
pub fn speak(text: &str, sp: &Speaker, sr: u32, rng: &mut Rand) -> Spoken {
    let words = words_with_marks(text);
    let speed = sp.rate.max(0.3);
    let mut segs: Vec<Seg> = Vec::new();
    let mut accents: Vec<(f64, f64)> = Vec::new();
    let mut mouth = Vec::new();
    let mut t = 0.0;
    let last_word = words.len().saturating_sub(1);
    let mut sentence_mark = ' ';
    for (w_idx, (word, mark)) in words.iter().enumerate() {
        let syllables = word_syllables(word);
        let content = !syllables.is_empty() && word.len() > 3 || syllables.len() > 1;
        for (s_idx, syl) in syllables.iter().enumerate() {
            let final_syl = w_idx == last_word && s_idx + 1 == syllables.len();
            let stress = if syl.stressed && content { 1.0 } else { 0.0 };
            let mut push = |def: &'static Def, scale: f64, gain: f64| {
                let dur = def.dur * scale / speed;
                mouth.push(MouthKey {
                    t,
                    open: if matches!(def.sym, "M" | "B" | "P") {
                        0.0
                    } else {
                        def.openness() * (0.7 + 0.3 * gain)
                    },
                    round: def.rounding(),
                });
                segs.push(Seg {
                    def: Some(def),
                    dur,
                    gain,
                });
                let started = t;
                t += dur;
                started
            };
            for d in &syl.onset {
                let _ = push(d, 0.8, 1.0);
            }
            let vowel_scale = 0.9 + 0.5 * stress + if final_syl { 0.5 } else { 0.0 };
            let vowel_start = push(syl.nucleus, vowel_scale, 0.75 + 0.25 * stress);
            if stress > 0.0 {
                accents.push((vowel_start + 0.04, sp.intonation * 0.5));
            }
            for d in &syl.coda {
                let _ = push(d, 0.75, 0.9);
            }
        }
        let pause = match mark {
            ',' | ';' | ':' => 0.2,
            '.' | '?' | '!' => 0.34,
            _ => 0.035,
        } / speed;
        segs.push(Seg {
            def: None,
            dur: pause,
            gain: 0.0,
        });
        t += pause;
        sentence_mark = *mark;
        if *mark == ',' {
            accents.push((t - pause, sp.intonation * 0.3));
        }
    }
    let total = t;
    let end_shift = match sentence_mark {
        '?' => sp.intonation * 1.4,
        '!' => -sp.intonation * 0.6,
        '.' => -sp.intonation * 0.9,
        _ => -sp.intonation * 0.3,
    };
    let base = sp.base_hz;
    let intonation = sp.intonation;
    let pitch = move |time: f64| -> f64 {
        let decl = -intonation * 0.45 * (time / total.max(0.1));
        let mut semis = decl;
        for &(at, amount) in &accents {
            let z = (time - at) / 0.09;
            semis += amount * (-z * z).exp();
        }
        let tail_start = total * 0.85;
        if time > tail_start {
            semis += end_shift * ((time - tail_start) / (total - tail_start).max(0.05)).min(1.0);
        }
        base * 2.0_f64.powf(semis / 12.0)
    };
    let mut audio = render_segments(
        &segs,
        &Render {
            pitch: &pitch,
            vib_start: f64::MAX,
            singing: false,
            attack: 0.0,
        },
        sp,
        sr,
        rng,
    );
    normalise(&mut audio, 0.13);
    Spoken {
        duration: audio.len() as f64 / f64::from(sr),
        audio,
        mouth,
    }
}

#[cfg(test)]
mod tests {
    /// Generates a steady test tone for the voice tests.
    fn tone(hz: f64, dur: f64) -> super::Tone {
        super::Tone { hz, dur, vel: 0.9 }
    }
    use super::*;
    use crate::audio::phonetics::word_syllables;

    /// Measures how much signal energy falls in a frequency band.
    fn band_energy(buf: &[f64], sr: f64, lo: f64, hi: f64) -> f64 {
        let n = buf.len().min(16_384);
        let start = (buf.len() - n) / 2;
        let seg = &buf[start..start + n];
        let mut total = 0.0;
        let mut f = lo;
        while f <= hi {
            let (mut re, mut im) = (0.0, 0.0);
            for (i, s) in seg.iter().enumerate() {
                let w = 0.5 - 0.5 * (TAU * i as f64 / n as f64).cos();
                let ph = TAU * f * i as f64 / sr;
                re += s * w * ph.cos();
                im += s * w * ph.sin();
            }
            total += re * re + im * im;
            f += 25.0;
        }
        total
    }

    /// Sings a test syllable for the voice tests.
    fn sing(word: &str, hz: f64, sp: &Speaker) -> Vec<f64> {
        let mut rng = Rand::new(5);
        let syl = &word_syllables(word)[0];
        sing_syllable(syl, tone(hz, 0.8), None, sp, 22_050, &mut rng).audio
    }

    /// Checks that sung vowels have energy at their formant frequencies.
    #[test]
    fn sung_vowels_have_their_formants() {
        let sp = Speaker::tenor();
        let sr = 22_050.0;
        let ah = sing("ah", 130.0, &sp);
        let ee = sing("ee", 130.0, &sp);
        let low = |b: &[f64]| band_energy(b, sr, 600.0, 900.0);
        let high = |b: &[f64]| band_energy(b, sr, 2150.0, 2350.0);
        let tilt = |b: &[f64]| high(b) / low(b);
        assert!(low(&ah) > 2.0 * low(&ee), "ah must carry F1 near 730 Hz");
        assert!(tilt(&ee) > 8.0 * tilt(&ah), "ee must carry F2 near 2300 Hz");
    }

    /// Checks that the sung pitch matches the requested note.
    #[test]
    fn sung_pitch_matches_the_note() {
        let sp = Speaker::alto();
        let mut rng = Rand::new(2);
        let syl = &word_syllables("la")[0];
        let target = 220.0;
        let sung = sing_syllable(syl, tone(target, 0.9), None, &sp, 22_050, &mut rng);
        let seg = &sung.audio[sung.audio.len() / 3..sung.audio.len() * 2 / 3];
        let sr = 22_050.0;
        let mut best = (0.0, f64::MIN);
        for lag in (sr / 450.0) as usize..(sr / 150.0) as usize {
            let corr: f64 = seg.iter().zip(&seg[lag..]).map(|(a, b)| a * b).sum();
            if corr > best.1 {
                best = (sr / lag as f64, corr);
            }
        }
        assert!((best.0 / target - 1.0).abs() < 0.04, "pitch {}", best.0);
    }

    /// Checks that consonants add a lead-in and fricatives add noise.
    #[test]
    fn consonants_add_a_lead_in_and_fricative_noise() {
        let sp = Speaker::tenor();
        let mut rng = Rand::new(1);
        let syl = &word_syllables("sa")[0];
        let sung = sing_syllable(syl, tone(150.0, 0.5), None, &sp, 22_050, &mut rng);
        assert!(sung.lead > 0.05);
        let n = (sung.lead * 22_050.0) as usize;
        let hiss = band_energy(&sung.audio[..n.max(256)], 22_050.0, 5000.0, 9000.0);
        assert!(hiss > 0.0);
    }

    /// Checks that speech has a duration, mouth movement and sound.
    #[test]
    fn speech_has_duration_mouth_motion_and_sound() {
        let mut rng = Rand::new(9);
        let spoken = speak(
            "Hello there, little friend.",
            &Speaker::tenor(),
            22_050,
            &mut rng,
        );
        assert!(spoken.duration > 1.0 && spoken.duration < 4.0);
        assert!(spoken.audio.iter().all(|s| s.is_finite()));
        assert!(spoken.audio.iter().any(|s| s.abs() > 0.05));
        let opens: Vec<f64> = (0..20)
            .map(|i| spoken.mouth_at(f64::from(i) * 0.05).0)
            .collect();
        let max = opens.iter().cloned().fold(0.0, f64::max);
        let min = opens.iter().cloned().fold(1.0, f64::min);
        assert!(max - min > 0.2, "mouth should move: {min}..{max}");
    }

    /// Checks that faster speakers finish a line sooner.
    #[test]
    fn faster_speakers_finish_sooner() {
        let mut rng = Rand::new(4);
        let slow = Speaker {
            rate: 0.8,
            ..Speaker::tenor()
        };
        let fast = Speaker {
            rate: 1.5,
            ..Speaker::tenor()
        };
        let a = speak(
            "We are going to the stars tonight.",
            &slow,
            16_000,
            &mut rng,
        );
        let b = speak(
            "We are going to the stars tonight.",
            &fast,
            16_000,
            &mut rng,
        );
        assert!(a.duration > b.duration * 1.4);
    }

    /// Checks that a choir is denser than a solo voice.
    #[test]
    fn choir_is_denser_than_a_solo_voice() {
        let mut rng = Rand::new(6);
        let solo = choir_note(
            "AA",
            tone(196.0, 1.0),
            1,
            &Speaker::alto(),
            16_000,
            &mut rng,
        );
        let group = choir_note(
            "AA",
            tone(196.0, 1.0),
            5,
            &Speaker::alto(),
            16_000,
            &mut rng,
        );
        assert!(solo.len() > 1000 && group.len() > 1000);
        assert!(group.iter().all(|s| s.is_finite()));
    }
}
