//! Lyric writing: lines that fit a given number of notes and rhyme on cue.

use std::collections::HashMap;

use super::phonetics::word_syllables;
use crate::registry::lyrics::{Flavor, LyricBook, lyrics};
use crate::rng::Rand;

/// Writes singable lines from a mood's word bank.
pub struct LyricWriter {
    book: &'static LyricBook,
    flavor: &'static Flavor,
    rng: Rand,
    counts: HashMap<String, usize>,
}

/// Capitalises the first letter of a string.
fn capitalise(text: &str) -> String {
    text.split(' ')
        .map(|w| {
            let mut chars = w.chars();
            match chars.next() {
                Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

impl LyricWriter {
    /// Starts a writer for `flavor` (falls back to the first mood).
    pub fn new(flavor: &str, rng: Rand) -> Self {
        let book = lyrics();
        let flavor = book
            .flavors
            .get(flavor)
            .or_else(|| book.flavors.values().next())
            .expect("lyric book has at least one flavor");
        Self {
            book,
            flavor,
            rng,
            counts: HashMap::new(),
        }
    }

    /// Syllables a phrase takes to sing.
    pub fn syllables(&mut self, text: &str) -> usize {
        text.split_whitespace()
            .map(|w| {
                let key = w.trim_matches(|c: char| !c.is_alphabetic()).to_lowercase();
                *self
                    .counts
                    .entry(key.clone())
                    .or_insert_with(|| word_syllables(&key).len().max(1))
            })
            .sum()
    }

    /// Fills a line pattern with words that match its syllable and rhyme needs.
    fn fill(&mut self, template: &str, rhyme: &str) -> String {
        let mut out = String::new();
        let mut rest = template;
        while let Some(start) = rest.find('{') {
            out.push_str(&rest[..start]);
            let end = rest[start..].find('}').map_or(rest.len(), |e| start + e);
            let word: String = match &rest[start + 1..end] {
                "N" => self.rng.pick(&self.flavor.nouns).clone(),
                "A" => self.rng.pick(&self.flavor.adjs).clone(),
                "V" => self.rng.pick(&self.flavor.verbs).clone(),
                "G" => self.rng.pick(&self.flavor.ings).clone(),
                "P" => self.rng.pick(&self.flavor.places).clone(),
                "R" => rhyme.to_string(),
                _ => String::new(),
            };
            out.push_str(&word);
            rest = &rest[(end + 1).min(rest.len())..];
        }
        out.push_str(rest);
        out
    }

    /// Picks a rhyme group, avoiding `not` when possible.
    pub fn rhyme_group(&mut self, not: &[usize]) -> usize {
        for _ in 0..16 {
            let idx = self.rng.below(self.book.rhymes.len());
            if !not.contains(&idx) {
                return idx;
            }
        }
        self.rng.below(self.book.rhymes.len())
    }

    /// A line of exactly `n` syllables. With `group`, the last word rhymes.
    pub fn line(&mut self, n: usize, group: Option<usize>) -> String {
        if n == 0 {
            return String::new();
        }
        if n > 11 {
            let head = n / 2;
            let first = self.line(head, None);
            let second = self.line(n - head, group);
            return format!("{first} {second}");
        }
        for _ in 0..400 {
            let candidate = match group {
                Some(g) => {
                    let entry = self.rng.pick(&self.book.rhymes[g]).clone();
                    let (word, pos) = entry.split_once(':').unwrap_or((&entry, "n"));
                    let templates = &self.book.end_templates[pos];
                    let template = self.rng.pick(templates).clone();
                    self.fill(&template, word)
                }
                None => {
                    let template = self.rng.pick(&self.book.openers).clone();
                    self.fill(&template, "")
                }
            };
            let count = self.syllables(&candidate);
            if count == n {
                return candidate;
            }
            if count < n && n - count <= 3 {
                let key = (n - count).to_string();
                let filler = self.rng.pick(&self.book.fillers[&key]).clone();
                let padded = format!("{filler} {candidate}");
                if self.syllables(&padded) == n {
                    return padded;
                }
            }
        }
        let mut line = String::new();
        let mut left = n;
        while left > 0 {
            let take = left.min(2);
            let key = take.to_string();
            let filler = self.rng.pick(&self.book.fillers[&key]).clone();
            if !line.is_empty() {
                line.push(' ');
            }
            line.push_str(&filler);
            left -= take;
        }
        line
    }

    /// A short song title in title case.
    pub fn title(&mut self) -> String {
        let template = self.rng.pick(&self.book.titles).clone();
        capitalise(&self.fill(&template, ""))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Checks that written lines fit the requested syllable count.
    #[test]
    fn lines_fit_the_requested_syllable_count() {
        for flavor in ["epic", "love", "tech"] {
            let mut writer = LyricWriter::new(flavor, Rand::new(11));
            for n in 1..=14 {
                let line = writer.line(n, None);
                assert_eq!(writer.syllables(&line), n, "{flavor} n={n}: {line}");
            }
        }
    }

    /// Checks that rhyming lines end in words of the same rhyme group.
    #[test]
    fn rhyming_lines_end_in_the_same_group() {
        let mut writer = LyricWriter::new("epic", Rand::new(3));
        let group = writer.rhyme_group(&[]);
        let allowed: Vec<String> = writer.book.rhymes[group]
            .iter()
            .map(|e| e.split(':').next().unwrap_or("").to_string())
            .collect();
        for n in [6, 7, 8, 9] {
            let line = writer.line(n, Some(group));
            let last = line.split_whitespace().last().unwrap_or("");
            assert!(allowed.iter().any(|w| w == last), "{line} / {allowed:?}");
        }
    }

    /// Checks that the same seed writes the same words.
    #[test]
    fn same_seed_writes_the_same_words() {
        let a = LyricWriter::new("dark", Rand::new(5)).line(8, None);
        let b = LyricWriter::new("dark", Rand::new(5)).line(8, None);
        assert_eq!(a, b);
    }

    /// Checks that titles start with capital letters.
    #[test]
    fn titles_are_capitalised() {
        let title = LyricWriter::new("space", Rand::new(2)).title();
        assert!(title.chars().next().is_some_and(char::is_uppercase));
    }
}
