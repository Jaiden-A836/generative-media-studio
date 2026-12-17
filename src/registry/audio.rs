//! Musical vocabulary: scales, harmony, grooves, feelings, themes, regions
//! and output quality tiers.

use std::sync::OnceLock;

use indexmap::IndexMap;
use serde::Deserialize;

const RAW: &str = include_str!("../../data/audio.json");

fn default_lyric() -> String {
    "epic".into()
}

/// A named emotional palette that steers scale, tempo, harmony and timbre.
#[derive(Debug, Clone, Deserialize)]
pub struct Feeling {
    pub description: String,
    pub scale: String,
    pub matrix: String,
    pub root_range: [i32; 2],
    pub bpm_range: [u32; 2],
    pub grooves: Vec<String>,
    pub contours: Vec<String>,
    pub reverb: f64,
    pub brightness: f64,
    pub dissonance: f64,
    pub pluck_damping: f64,
    pub vowels: Vec<String>,
    /// Lyric word bank used for sung words.
    #[serde(default = "default_lyric")]
    pub lyric: String,
}

/// A genre or franchise flavour: which parts play and how they sound.
#[derive(Debug, Clone, Deserialize)]
pub struct Theme {
    pub description: String,
    pub parts: Vec<String>,
    pub synth_mode: String,
    pub groove_hint: Option<String>,
    /// Overrides the feeling's lyric word bank.
    #[serde(default)]
    pub lyric: Option<String>,
}

/// A cultural colouring applied on top of feeling and theme.
#[derive(Debug, Clone, Deserialize)]
pub struct Region {
    pub description: String,
    pub scale_override: Option<String>,
    pub groove_bias: Option<String>,
    pub swing_offset: f64,
    pub pluck_damping: f64,
    pub vowels: Option<Vec<String>>,
    /// Preferred lead patch key.
    #[serde(default)]
    pub lead: Option<String>,
    /// Preferred drum kit key.
    #[serde(default)]
    pub kit: Option<String>,
}

/// Sixteen-step drum and arpeggio masks.
#[derive(Debug, Clone, Deserialize)]
pub struct Groove {
    pub kick: Vec<u8>,
    pub snare: Vec<u8>,
    pub hat: Vec<u8>,
    pub perc: Vec<u8>,
    pub arp_mask: Vec<u8>,
}

/// Output format and mastering character.
#[derive(Debug, Clone, Deserialize)]
pub struct Quality {
    pub sr: u32,
    pub bits: u32,
    pub sampwidth: u32,
    pub oversample: usize,
    pub reverb_mult: f64,
    pub drive: f64,
    pub stereo_width: f64,
    pub exciter: f64,
    pub haas_ms: f64,
}

/// Complete musical registry.
#[derive(Debug, Deserialize)]
pub struct AudioRegistry {
    pub scales: IndexMap<String, Vec<i32>>,
    /// Per matrix: seven rows (one per degree) of `(next_degree, probability)`.
    pub markov: IndexMap<String, Vec<Vec<(i32, f64)>>>,
    pub grooves: IndexMap<String, Groove>,
    pub phrase_rhythms: Vec<Vec<(f64, f64)>>,
    pub contours: IndexMap<String, Vec<i32>>,
    pub regions: IndexMap<String, Region>,
    pub themes: IndexMap<String, Theme>,
    pub feelings: IndexMap<String, Feeling>,
    pub qualities: IndexMap<String, Quality>,
}

impl AudioRegistry {
    /// Checks that every cross-reference in the tables resolves.
    pub fn validate(&self) -> Result<(), String> {
        for (name, f) in &self.feelings {
            if !self.scales.contains_key(&f.scale) {
                return Err(format!("feeling {name}: unknown scale {}", f.scale));
            }
            if !self.markov.contains_key(&f.matrix) {
                return Err(format!("feeling {name}: unknown matrix {}", f.matrix));
            }
            if let Some(g) = f.grooves.iter().find(|g| !self.grooves.contains_key(*g)) {
                return Err(format!("feeling {name}: unknown groove {g}"));
            }
            if let Some(c) = f.contours.iter().find(|c| !self.contours.contains_key(*c)) {
                return Err(format!("feeling {name}: unknown contour {c}"));
            }
            if f.grooves.is_empty() || f.contours.is_empty() || f.vowels.is_empty() {
                return Err(format!("feeling {name}: empty pool"));
            }
        }
        for (name, t) in &self.themes {
            if let Some(g) = &t.groove_hint
                && !self.grooves.contains_key(g)
            {
                return Err(format!("theme {name}: unknown groove {g}"));
            }
            if t.parts.is_empty() {
                return Err(format!("theme {name}: no parts"));
            }
        }
        for (name, r) in &self.regions {
            if let Some(s) = &r.scale_override
                && !self.scales.contains_key(s)
            {
                return Err(format!("region {name}: unknown scale {s}"));
            }
            if let Some(g) = &r.groove_bias
                && !self.grooves.contains_key(g)
            {
                return Err(format!("region {name}: unknown groove {g}"));
            }
        }
        for (name, m) in &self.markov {
            if m.len() != 7 || m.iter().any(Vec::is_empty) {
                return Err(format!("matrix {name}: needs seven non-empty rows"));
            }
        }
        for (name, g) in &self.grooves {
            let lens = [&g.kick, &g.snare, &g.hat, &g.perc, &g.arp_mask];
            if lens.iter().any(|v| v.len() != 16) {
                return Err(format!("groove {name}: patterns must have 16 steps"));
            }
        }
        if self.scales.values().any(Vec::is_empty) || self.contours.values().any(Vec::is_empty) {
            return Err("empty scale or contour".into());
        }
        Ok(())
    }
}

/// Returns the embedded musical registry.
pub fn audio() -> &'static AudioRegistry {
    static CELL: OnceLock<AudioRegistry> = OnceLock::new();
    CELL.get_or_init(|| serde_json::from_str(RAW).expect("embedded data/audio.json must parse"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_registry_is_consistent() {
        let reg = audio();
        reg.validate().expect("registry references must resolve");
        assert_eq!(reg.feelings.len(), 120);
        assert_eq!(reg.themes.len(), 82);
        assert_eq!(reg.regions.len(), 50);
        assert_eq!(reg.qualities.len(), 12);
    }
}
