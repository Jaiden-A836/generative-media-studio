//! Algorithmic music engine: composition, synthesis, mixing, mastering,
//! export and preview playback.

pub mod composer;
pub mod dsp;
pub mod export;
pub mod fx;
pub mod instruments;
pub mod kit;
pub mod lyrics;
pub mod mastering;
pub mod osc;
pub mod palette;
pub mod patch;
pub mod pattern;
pub mod phonetics;
pub mod playback;
pub mod render;
pub mod reverb;
pub mod score;
pub mod voice;

use std::fmt;
use std::str::FromStr;

/// One of the eight instrument stems.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Instrument {
    Vocals,
    Drums,
    Beats,
    Bass,
    Synths,
    Lead,
    Orchestral,
    Cinematic,
}

/// Every stem, in mix order.
pub const ALL_INSTRUMENTS: [Instrument; 8] = [
    Instrument::Vocals,
    Instrument::Drums,
    Instrument::Beats,
    Instrument::Bass,
    Instrument::Synths,
    Instrument::Lead,
    Instrument::Orchestral,
    Instrument::Cinematic,
];

impl Instrument {
    /// Lowercase identifier used on the command line and in file names.
    pub fn name(self) -> &'static str {
        match self {
            Self::Vocals => "vocals",
            Self::Drums => "drums",
            Self::Beats => "beats",
            Self::Bass => "bass",
            Self::Synths => "synths",
            Self::Lead => "lead",
            Self::Orchestral => "orchestral",
            Self::Cinematic => "cinematic",
        }
    }

    /// Calibrated headroom weight so dense multi-stem mixes stay clean.
    pub fn mix_weight(self) -> f32 {
        match self {
            Self::Vocals => 0.90,
            Self::Drums => 0.96,
            Self::Beats => 0.70,
            Self::Bass => 0.92,
            Self::Synths => 0.74,
            Self::Lead => 0.82,
            Self::Orchestral => 0.80,
            Self::Cinematic => 0.85,
        }
    }

    /// One-line description of how the stem is built.
    pub fn articulation(self) -> &'static str {
        match self {
            Self::Vocals => {
                "Formant voices singing generated lyrics, with harmonies and a vowel choir"
            }
            Self::Drums => {
                "Kit-based kick, snare, toms and cymbals with fills, ghost notes and section dynamics"
            }
            Self::Beats => "Hi-hats, shakers and hand percussion locked to the groove",
            Self::Bass => "Sub, saw, FM, acid, plucked or 808 bass following the kick pattern",
            Self::Synths => "Pads, chord comping and arpeggios on a per-song patch palette",
            Self::Lead => "Hook riffs, doubled melodies and counter-lines on a distinct lead patch",
            Self::Orchestral => "Strings with ostinatos and sustains, plus brass stabs",
            Self::Cinematic => {
                "Impacts, risers, downlifters, sub-drops and sparkles at section changes"
            }
        }
    }

    /// Position in [`ALL_INSTRUMENTS`].
    pub fn index(self) -> usize {
        self as usize
    }

    /// Whether a stem shares reverb and how strongly (1.0 = baseline wet).
    pub fn reverb_scale(self) -> Option<f64> {
        match self {
            Self::Vocals => Some(1.1),
            Self::Orchestral => Some(1.20),
            Self::Synths => Some(0.85),
            Self::Lead => Some(0.8),
            Self::Cinematic => Some(1.05),
            Self::Drums | Self::Beats | Self::Bass => None,
        }
    }
}

impl fmt::Display for Instrument {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

impl FromStr for Instrument {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let wanted = s.trim().to_ascii_lowercase();
        ALL_INSTRUMENTS
            .into_iter()
            .find(|i| i.name() == wanted)
            .ok_or_else(|| {
                format!(
                    "unknown instrument '{s}' (expected one of: {})",
                    ALL_INSTRUMENTS.map(Instrument::name).join(", ")
                )
            })
    }
}

/// Parses a comma-separated instrument list such as `vocals,drums`.
pub fn parse_instruments(list: &str) -> Result<Vec<Instrument>, String> {
    let mut out = Vec::new();
    for part in list.split(',').filter(|p| !p.trim().is_empty()) {
        let inst: Instrument = part.parse()?;
        if !out.contains(&inst) {
            out.push(inst);
        }
    }
    if out.is_empty() {
        return Err("instrument list is empty".into());
    }
    Ok(out)
}

/// A stereo buffer of 32-bit samples.
#[derive(Debug, Clone, Default)]
pub struct Stereo {
    pub left: Vec<f32>,
    pub right: Vec<f32>,
}

impl Stereo {
    /// Silent buffer of `frames` samples per channel.
    pub fn silent(frames: usize) -> Self {
        Self {
            left: vec![0.0; frames],
            right: vec![0.0; frames],
        }
    }

    /// Number of sample frames.
    pub fn len(&self) -> usize {
        self.left.len()
    }

    /// True when there are no frames.
    pub fn is_empty(&self) -> bool {
        self.left.is_empty()
    }

    /// Absolute peak across both channels.
    pub fn peak(&self) -> f32 {
        self.left
            .iter()
            .chain(self.right.iter())
            .fold(0.0_f32, |acc, s| acc.max(s.abs()))
    }

    /// True when every sample is exactly zero.
    pub fn is_silent(&self) -> bool {
        self.left.iter().chain(self.right.iter()).all(|s| *s == 0.0)
    }
}

/// Converts a MIDI note number to Hertz.
pub fn midi_to_hz(midi_note: f64) -> f64 {
    440.0 * 2.0_f64.powf((midi_note - 69.0) / 12.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a4_is_440() {
        assert!((midi_to_hz(69.0) - 440.0).abs() < 1e-9);
        assert!((midi_to_hz(81.0) - 880.0).abs() < 1e-9);
    }

    #[test]
    fn instrument_lists_parse() {
        let parsed = parse_instruments("Vocals, drums,vocals").expect("valid list");
        assert_eq!(parsed, vec![Instrument::Vocals, Instrument::Drums]);
        assert!(parse_instruments("kazoo").is_err());
        assert!(parse_instruments(" , ").is_err());
    }
}
