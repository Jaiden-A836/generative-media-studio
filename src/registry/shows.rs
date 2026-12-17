//! Show formats: cast archetypes, sets, plot lines, jokes and house style for
//! animated series.

use std::sync::OnceLock;

use indexmap::IndexMap;
use serde::{Deserialize, Serialize};
use serde_json::Value;

const RAW: &str = include_str!("../../data/shows.json");

/// Colours and title card look of a format. Colours are `#rrggbb`.
#[derive(Debug, Clone, Deserialize)]
pub struct ShowPalette {
    pub sky: [String; 2],
    pub ground: String,
    pub ink: String,
    pub accent: String,
    pub title_bg: String,
    pub title_fg: String,
    pub subtitle: String,
}

/// How the format's score is generated.
#[derive(Debug, Clone, Deserialize)]
pub struct ShowMusic {
    pub feeling: String,
    pub theme: String,
    pub region: String,
    pub title_feeling: String,
    pub bpm: f64,
    /// Whether the opening theme is a sung song.
    pub sung_theme: bool,
    /// Level of the underscore under dialogue.
    pub gain: f64,
}

/// Voice settings of a character role.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VoiceDef {
    pub base_hz: f64,
    pub formant_scale: f64,
    pub rate: f64,
    pub intonation: f64,
    pub nasal: f64,
    pub breath: f64,
    pub robot: bool,
    pub jitter: f64,
    pub brightness: f64,
}

/// Appearance options of a character role.
#[derive(Debug, Clone, Deserialize)]
pub struct LookDef {
    pub skin: Vec<String>,
    pub hair: Vec<String>,
    pub hair_style: String,
    pub outfit: Vec<String>,
    pub outfit_style: String,
    pub accessory: Vec<String>,
    pub ears: String,
    pub eyes: u8,
    pub head: String,
}

/// A character archetype of a format.
#[derive(Debug, Clone, Deserialize)]
pub struct RoleDef {
    pub role: String,
    pub label: String,
    pub names: Vec<String>,
    pub species: Vec<String>,
    pub voice: VoiceDef,
    pub look: LookDef,
    pub body: String,
    pub catchphrases: Vec<String>,
    /// Guests are cast fresh for each episode.
    pub guest: bool,
}

/// A short scripted exchange in one place.
#[derive(Debug, Clone, Deserialize)]
pub struct Exchange {
    pub set: String,
    pub mood: String,
    pub lines: Vec<String>,
}

/// A joke that is set up, called back and paid off.
#[derive(Debug, Clone, Deserialize)]
pub struct Gag {
    pub name: String,
    pub setup: Exchange,
    pub callbacks: Vec<Exchange>,
    pub payoff: Exchange,
}

/// A story line with four stages.
#[derive(Debug, Clone, Deserialize)]
pub struct Plot {
    pub id: String,
    pub title: String,
    pub slots: IndexMap<String, Vec<Value>>,
    pub roles: Vec<String>,
    pub setup: Vec<Exchange>,
    pub escalate: Vec<Exchange>,
    pub crisis: Vec<Exchange>,
    pub resolve: Vec<Exchange>,
    pub song: Option<Exchange>,
    pub twists: Vec<Exchange>,
}

/// One series style.
#[derive(Debug, Clone, Deserialize)]
pub struct ShowFormat {
    pub name: String,
    pub tagline: String,
    pub description: String,
    pub art: String,
    pub palette: ShowPalette,
    pub music: ShowMusic,
    pub title_patterns: Vec<String>,
    pub title_words: IndexMap<String, Vec<String>>,
    pub episode_titles: Vec<String>,
    pub roles: Vec<RoleDef>,
    pub slots: IndexMap<String, Vec<Value>>,
    pub sets: Vec<String>,
    pub cold_opens: Vec<Exchange>,
    pub banter: Vec<Exchange>,
    pub gags: Vec<Gag>,
    pub tags: Vec<Exchange>,
    pub plots_a: Vec<Plot>,
    pub plots_b: Vec<Plot>,
    pub theme_song: Vec<String>,
}

/// All show formats.
#[derive(Debug, Deserialize)]
pub struct ShowRegistry {
    pub formats: IndexMap<String, ShowFormat>,
}

/// The embedded show registry.
pub fn shows() -> &'static ShowRegistry {
    static CELL: OnceLock<ShowRegistry> = OnceLock::new();
    CELL.get_or_init(|| serde_json::from_str(RAW).expect("embedded data/shows.json must parse"))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Checks that the embedded show data parses and each style is complete.
    #[test]
    fn embedded_registry_parses() {
        let reg = shows();
        assert_eq!(reg.formats.len(), 5);
        for (key, fmt) in &reg.formats {
            assert!(!fmt.roles.is_empty(), "{key} has no cast");
            assert!(!fmt.plots_a.is_empty(), "{key} has no main plots");
            assert!(!fmt.plots_b.is_empty(), "{key} has no side plots");
            assert!(!fmt.cold_opens.is_empty(), "{key} has no cold opens");
        }
    }
}
