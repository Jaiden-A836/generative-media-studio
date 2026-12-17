//! The symbolic score: everything the composer decides, before any sound.

use super::Instrument;
use super::fx::FxKind;
use super::kit::{Kit, Piece};
use super::patch::Patch;
use super::phonetics::Syllable;
use super::voice::Speaker;

/// Named part of the arrangement.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Section {
    Main,
    Intro,
    Verse,
    PreChorus,
    Chorus,
    Bridge,
    Break,
    Build,
    Drop,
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
            Self::PreChorus => "PRE-CHORUS",
            Self::Chorus => "CHORUS",
            Self::Bridge => "BRIDGE",
            Self::Break => "BREAK",
            Self::Build => "BUILD",
            Self::Drop => "DROP",
            Self::Climax => "CLIMAX",
            Self::Outro => "OUTRO",
        }
    }

    /// Sections that carry the full-strength theme.
    pub fn is_peak(self) -> bool {
        matches!(self, Self::Chorus | Self::Drop | Self::Climax | Self::Main)
    }
}

/// A pitched note. `beat` counts quarter notes from the start of the piece.
#[derive(Debug, Clone, Copy)]
pub struct Note {
    pub beat: f64,
    pub len: f64,
    pub midi: f64,
    pub vel: f64,
}

/// A sung syllable on a note.
#[derive(Debug, Clone)]
pub struct SungNote {
    pub note: Note,
    pub syllable: Syllable,
    /// True for the quieter harmony voice.
    pub harmony: bool,
}

/// A held vowel for choir pads.
#[derive(Debug, Clone, Copy)]
pub struct ChoirNote {
    pub note: Note,
    pub vowel: &'static str,
}

/// One struck drum or percussion sound.
#[derive(Debug, Clone, Copy)]
pub struct Hit {
    pub beat: f64,
    pub piece: Piece,
    pub vel: f64,
}

/// A transition effect.
#[derive(Debug, Clone, Copy)]
pub struct FxEvent {
    pub beat: f64,
    pub kind: FxKind,
    /// Length in beats.
    pub len: f64,
    pub gain: f64,
    pub chord_midi: [f64; 3],
}

/// What the lead vocal does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VocalStyle {
    /// A solo voice singing generated lyrics.
    Sung,
    /// A vowel choir carrying the melody.
    Choir,
    /// A robotic voice singing generated lyrics.
    Vocoder,
}

impl VocalStyle {
    /// Name used in summaries.
    pub fn label(self) -> &'static str {
        match self {
            Self::Sung => "sung lyrics",
            Self::Choir => "choir",
            Self::Vocoder => "vocoder",
        }
    }
}

/// The sounds chosen for one piece.
#[derive(Debug, Clone, Copy)]
pub struct Palette {
    pub lead: Patch,
    pub counter: Patch,
    pub pad: Patch,
    pub keys: Patch,
    pub arp: Patch,
    pub bass: Patch,
    pub strings: Patch,
    pub brass: Patch,
    pub kit: Kit,
    pub perc: [Piece; 2],
    pub vocal: VocalStyle,
    pub singer: Speaker,
    /// Semitones added to the vocal melody to suit the singer.
    pub singer_shift: f64,
    /// Random timing error in seconds.
    pub human: f64,
    /// Sidechain depth, 0 to 0.6.
    pub duck: f64,
    /// Lead echo level.
    pub echo: f64,
}

/// Everything the performers need to know about one bar.
#[derive(Debug, Clone)]
pub struct Bar {
    pub section: Section,
    pub energy: f64,
    pub is_section_start: bool,
    pub is_section_end: bool,
    pub is_fill_bar: bool,
    /// Set by external cues (story forks, reveals) to force an impact.
    pub accent: bool,
    /// Multiplier from story intensity cues.
    pub cue_scale: f64,
    pub instruments: Vec<Instrument>,
}

/// One line of generated lyrics.
#[derive(Debug, Clone)]
pub struct LyricLine {
    pub section: Section,
    pub bar: usize,
    pub text: String,
}

/// A complete composition ready to be performed.
#[derive(Debug, Clone)]
pub struct Score {
    pub title: String,
    pub bars: Vec<Bar>,
    pub palette: Palette,
    pub lead: Vec<Note>,
    pub counter: Vec<Note>,
    pub bass: Vec<Note>,
    pub pad: Vec<Note>,
    pub keys: Vec<Note>,
    pub arp: Vec<Note>,
    pub strings: Vec<Note>,
    pub brass: Vec<Note>,
    pub vocals: Vec<SungNote>,
    pub choir: Vec<ChoirNote>,
    pub drums: Vec<Hit>,
    pub perc: Vec<Hit>,
    pub fx: Vec<FxEvent>,
    pub lyrics: Vec<LyricLine>,
}

impl Score {
    /// Empty score over `bars`.
    pub fn new(title: String, bars: Vec<Bar>, palette: Palette) -> Self {
        Self {
            title,
            bars,
            palette,
            lead: Vec::new(),
            counter: Vec::new(),
            bass: Vec::new(),
            pad: Vec::new(),
            keys: Vec::new(),
            arp: Vec::new(),
            strings: Vec::new(),
            brass: Vec::new(),
            vocals: Vec::new(),
            choir: Vec::new(),
            drums: Vec::new(),
            perc: Vec::new(),
            fx: Vec::new(),
            lyrics: Vec::new(),
        }
    }

    /// Total notes and hits across every layer.
    pub fn event_count(&self) -> usize {
        self.lead.len()
            + self.counter.len()
            + self.bass.len()
            + self.pad.len()
            + self.keys.len()
            + self.arp.len()
            + self.strings.len()
            + self.brass.len()
            + self.vocals.len()
            + self.choir.len()
            + self.drums.len()
            + self.perc.len()
            + self.fx.len()
    }
}
