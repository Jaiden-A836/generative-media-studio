//! Cinematic vocabulary: narrative formats, genres, tones, colour palettes,
//! character archetypes and render quality profiles.

use std::sync::OnceLock;

use indexmap::IndexMap;
use serde::{Deserialize, Serialize};

const RAW: &str = include_str!("../../data/cinema.json");

/// How a story is structured: acts, length, cast size, forks and episodes.
#[derive(Debug, Clone, Deserialize)]
pub struct Format {
    pub description: String,
    pub acts: Vec<String>,
    pub default_beats: usize,
    pub cast_size: [usize; 2],
    pub branch_points: usize,
    pub episodes: usize,
}

/// Weather particles drawn over a shot.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Weather {
    Rain,
    Fog,
    Clear,
    Ash,
    Snow,
    Stars,
    Dust,
}

/// Procedural set dressing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Environment {
    CyberCity,
    RuinedCitadel,
    CanyonRidge,
    MistForest,
    BrutalistCorridor,
    OrbitalDeck,
}

/// Story world: biases, factions, props and places.
#[derive(Debug, Clone, Deserialize)]
pub struct Genre {
    pub description: String,
    pub tension_bias: f64,
    pub mystery_bias: f64,
    pub pacing: f64,
    pub weather_pool: Vec<Weather>,
    pub environment: Environment,
    pub palette: String,
    pub factions: Vec<String>,
    pub macguffins: Vec<String>,
    pub locations: Vec<String>,
}

/// Emotional register: tension arc and cinematography habits.
#[derive(Debug, Clone, Deserialize)]
pub struct Tone {
    /// Opening, peak and closing tension.
    pub tension_curve: [f64; 3],
    pub cut_rate: f64,
    pub dutch_prob: f64,
    pub contrast: f64,
}

/// Seven-colour grade used by the renderer.
#[derive(Debug, Clone, Deserialize)]
pub struct Palette {
    pub sky_top: [u8; 3],
    pub sky_bot: [u8; 3],
    pub ground: [u8; 3],
    pub accent: [u8; 3],
    pub rim: [u8; 3],
    pub silhouette: [u8; 3],
    pub fog: [u8; 3],
}

/// Baseline personality for a character type.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Archetype {
    pub ambition: f64,
    pub empathy: f64,
    pub paranoia: f64,
    pub resolve: f64,
    pub deception: f64,
}

/// Name-building syllables.
#[derive(Debug, Clone, Deserialize)]
pub struct NameSyllables {
    pub starts: Vec<String>,
    pub mids: Vec<String>,
    pub ends: Vec<String>,
}

/// Frame size, rate and film look.
#[derive(Debug, Clone, Copy, Deserialize)]
pub struct RenderQuality {
    pub width: usize,
    pub height: usize,
    pub fps: u32,
    pub grain: f64,
    pub letterbox: bool,
}

/// Complete cinematic registry.
#[derive(Debug, Deserialize)]
pub struct CinemaRegistry {
    pub formats: IndexMap<String, Format>,
    pub genres: IndexMap<String, Genre>,
    pub tones: IndexMap<String, Tone>,
    pub palettes: IndexMap<String, Palette>,
    pub archetypes: IndexMap<String, Archetype>,
    pub name_syllables: NameSyllables,
    pub qualities: IndexMap<String, RenderQuality>,
}

impl CinemaRegistry {
    /// Checks that every cross-reference in the tables resolves.
    pub fn validate(&self) -> Result<(), String> {
        for (name, g) in &self.genres {
            if !self.palettes.contains_key(&g.palette) {
                return Err(format!("genre {name}: unknown palette {}", g.palette));
            }
            if g.factions.is_empty()
                || g.locations.is_empty()
                || g.macguffins.is_empty()
                || g.weather_pool.is_empty()
            {
                return Err(format!("genre {name}: empty pool"));
            }
        }
        for (name, f) in &self.formats {
            if f.acts.is_empty() || f.cast_size[0] < 2 || f.cast_size[0] > f.cast_size[1] {
                return Err(format!("format {name}: invalid acts or cast size"));
            }
        }
        Ok(())
    }
}

/// Returns the embedded cinematic registry.
pub fn cinema() -> &'static CinemaRegistry {
    static CELL: OnceLock<CinemaRegistry> = OnceLock::new();
    CELL.get_or_init(|| serde_json::from_str(RAW).expect("embedded data/cinema.json must parse"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_registry_is_consistent() {
        let reg = cinema();
        reg.validate().expect("registry references must resolve");
        assert_eq!(reg.formats.len(), 5);
        assert_eq!(reg.genres.len(), 6);
        assert_eq!(reg.qualities.len(), 4);
    }
}
