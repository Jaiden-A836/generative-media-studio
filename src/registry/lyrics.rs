//! Word banks, rhyme groups and sentence templates for generated lyrics.

use std::sync::OnceLock;

use indexmap::IndexMap;
use serde::Deserialize;

const RAW: &str = include_str!("../../data/lyrics.json");

/// Vocabulary for one lyrical mood.
#[derive(Debug, Clone, Deserialize)]
pub struct Flavor {
    pub nouns: Vec<String>,
    pub adjs: Vec<String>,
    pub verbs: Vec<String>,
    pub ings: Vec<String>,
    pub places: Vec<String>,
}

/// Everything the lyric writer draws from.
#[derive(Debug, Deserialize)]
pub struct LyricBook {
    pub flavors: IndexMap<String, Flavor>,
    /// Groups of rhyming `word:pos` entries, where pos is `n`, `v` or `a`.
    pub rhymes: Vec<Vec<String>>,
    /// Line templates keyed by the part of speech of the rhyming last word.
    pub end_templates: IndexMap<String, Vec<String>>,
    pub openers: Vec<String>,
    pub fillers: IndexMap<String, Vec<String>>,
    pub titles: Vec<String>,
}

impl LyricBook {
    /// Checks that tables are non-empty and references resolve.
    pub fn validate(&self) -> Result<(), String> {
        if self.flavors.is_empty() || self.rhymes.is_empty() {
            return Err("lyric book has no flavors or rhymes".into());
        }
        for (name, f) in &self.flavors {
            let pools = [&f.nouns, &f.adjs, &f.verbs, &f.ings, &f.places];
            if pools.iter().any(|p| p.len() < 4) {
                return Err(format!("flavor {name}: every word pool needs 4+ words"));
            }
        }
        for group in &self.rhymes {
            if group.len() < 3 {
                return Err(format!("rhyme group {group:?} is too small"));
            }
            for entry in group {
                match entry.split_once(':') {
                    Some((word, pos)) if !word.is_empty() && matches!(pos, "n" | "v" | "a") => {}
                    _ => return Err(format!("bad rhyme entry '{entry}'")),
                }
            }
        }
        for pos in ["n", "v", "a"] {
            if self.end_templates.get(pos).is_none_or(Vec::is_empty) {
                return Err(format!("no end templates for '{pos}'"));
            }
        }
        if self.openers.is_empty() || self.titles.is_empty() {
            return Err("openers and titles must not be empty".into());
        }
        for size in ["1", "2", "3"] {
            if self.fillers.get(size).is_none_or(Vec::is_empty) {
                return Err(format!("no fillers of {size} syllables"));
            }
        }
        Ok(())
    }
}

/// Returns the embedded lyric book.
pub fn lyrics() -> &'static LyricBook {
    static CELL: OnceLock<LyricBook> = OnceLock::new();
    CELL.get_or_init(|| serde_json::from_str(RAW).expect("embedded data/lyrics.json must parse"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_lyric_book_is_consistent() {
        lyrics().validate().expect("lyric book must validate");
    }
}
