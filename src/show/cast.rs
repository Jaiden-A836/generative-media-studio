//! Characters: names, looks and voices drawn from a format's role archetypes.

use std::collections::HashSet;

use serde::Serialize;

use crate::registry::shows::{RoleDef, VoiceDef};
use crate::rng::Rand;

/// An RGB colour.
pub type Color = [u8; 3];

/// Parses `#rrggbb`; anything malformed gives mid grey.
pub fn hex(code: &str) -> Color {
    let digits = code.trim_start_matches('#');
    if digits.len() != 6 {
        return [128; 3];
    }
    let channel = |i: usize| u8::from_str_radix(&digits[i..i + 2], 16).unwrap_or(128);
    [channel(0), channel(2), channel(4)]
}

/// Concrete look of one character.
#[derive(Debug, Clone, Serialize)]
pub struct Design {
    pub skin: Color,
    pub hair: Color,
    pub hair_style: String,
    pub outfit: Color,
    pub outfit_style: String,
    pub accessories: Vec<String>,
    pub ears: String,
    pub eyes: u8,
    pub head: String,
    pub body: String,
    pub species: String,
}

/// A member of the cast.
#[derive(Debug, Clone, Serialize)]
pub struct Character {
    pub id: usize,
    pub role: String,
    pub label: String,
    pub name: String,
    pub catchphrase: String,
    /// Heard but never drawn, such as a narrator.
    pub offscreen: bool,
    pub guest: bool,
    pub voice: VoiceDef,
    pub design: Design,
}

fn shade(c: Color, f: f64) -> Color {
    [
        (f64::from(c[0]) * f).clamp(0.0, 255.0) as u8,
        (f64::from(c[1]) * f).clamp(0.0, 255.0) as u8,
        (f64::from(c[2]) * f).clamp(0.0, 255.0) as u8,
    ]
}

/// Makes a character from a role archetype. `name` overrides the name draw.
pub fn make_character(
    id: usize,
    def: &RoleDef,
    name: Option<String>,
    used: &mut HashSet<String>,
    rng: &mut Rand,
) -> Character {
    let name = name.unwrap_or_else(|| {
        let mut pool: Vec<&String> = def.names.iter().filter(|n| !used.contains(*n)).collect();
        if pool.is_empty() {
            pool = def.names.iter().collect();
        }
        (*rng.pick(&pool)).clone()
    });
    used.insert(name.clone());

    let look = &def.look;
    let mut accessories: Vec<String> = Vec::new();
    for item in &look.accessory {
        if item != "none" && (accessories.is_empty() || rng.chance(0.65)) {
            accessories.push(item.clone());
        }
    }
    if look.accessory.iter().any(|a| a == "none") && rng.chance(0.4) {
        accessories.clear();
    }
    let pick_color = |list: &[String], rng: &mut Rand| -> Color {
        if list.is_empty() {
            [128; 3]
        } else {
            hex(rng.pick(list))
        }
    };
    let skin = shade(pick_color(&look.skin, rng), rng.uniform(0.96, 1.04));
    let voice = VoiceDef {
        base_hz: def.voice.base_hz * rng.uniform(0.94, 1.06),
        formant_scale: def.voice.formant_scale * rng.uniform(0.97, 1.03),
        rate: def.voice.rate * rng.uniform(0.95, 1.05),
        ..def.voice.clone()
    };
    Character {
        id,
        role: def.role.clone(),
        label: def.label.clone(),
        name,
        catchphrase: if def.catchphrases.is_empty() {
            String::new()
        } else {
            rng.pick(&def.catchphrases).clone()
        },
        offscreen: def.body == "none",
        guest: def.guest,
        voice,
        design: Design {
            skin,
            hair: pick_color(&look.hair, rng),
            hair_style: look.hair_style.clone(),
            outfit: pick_color(&look.outfit, rng),
            outfit_style: look.outfit_style.clone(),
            accessories,
            ears: look.ears.clone(),
            eyes: look.eyes,
            head: look.head.clone(),
            body: def.body.clone(),
            species: rng.pick(&def.species).clone(),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_parses_and_falls_back() {
        assert_eq!(hex("#ff8000"), [255, 128, 0]);
        assert_eq!(hex("nope"), [128; 3]);
    }
}
