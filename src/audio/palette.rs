//! Sound selection: which patches, kit and voice a piece uses.

use super::kit::{Kit, Piece};
use super::patch::Patch;
use super::score::{Palette, VocalStyle};
use super::voice::Speaker;
use crate::rng::Rand;

/// The sounds that may be chosen for each part of a mood.
struct Pool {
    lead: &'static [Patch],
    counter: &'static [Patch],
    pad: &'static [Patch],
    keys: &'static [Patch],
    arp: &'static [Patch],
    bass: &'static [Patch],
    kits: &'static [Kit],
    duck: f64,
    human: f64,
}

/// Returns the sounds available for a mood.
fn pool(mode: &str) -> Pool {
    use Patch::*;
    match mode {
        "warm_ep" => Pool {
            lead: &[ElectricPiano, Flute, SawLead, Organ],
            counter: &[Flute, Marimba, Kalimba],
            pad: &[WarmPad, Strings],
            keys: &[ElectricPiano, Organ, Marimba, Pluck],
            arp: &[Kalimba, Marimba, Pluck, MusicBox],
            bass: &[SubBass, PluckBass, FmBass],
            kits: &[Kit::Acoustic, Kit::LoFi],
            duck: 0.05,
            human: 0.010,
        },
        "chime_arp" => Pool {
            lead: &[FmBell, MusicBox, Kalimba, Flute],
            counter: &[MusicBox, Marimba, FmBell],
            pad: &[GlassPad, WarmPad],
            keys: &[Pluck, Marimba, Harp],
            arp: &[MusicBox, Marimba, Kalimba, FmBell],
            bass: &[SubBass, PluckBass],
            kits: &[Kit::Electro, Kit::LoFi, Kit::Acoustic],
            duck: 0.12,
            human: 0.006,
        },
        "imax_brass" => Pool {
            lead: &[Brass, Strings, SawLead],
            counter: &[Strings, Flute, Brass],
            pad: &[Strings, WarmPad],
            keys: &[Harp, ElectricPiano, Pluck],
            arp: &[Pluck, Harp, Marimba],
            bass: &[SubBass, SawBass],
            kits: &[Kit::Orchestral, Kit::Tribal, Kit::Electro],
            duck: 0.08,
            human: 0.009,
        },
        "organ_clock" => Pool {
            lead: &[Organ, Flute, SquareLead, MusicBox],
            counter: &[MusicBox, Marimba, Flute],
            pad: &[Organ, WarmPad],
            keys: &[Organ, ElectricPiano, Harp],
            arp: &[MusicBox, Marimba, Harp],
            bass: &[SubBass, PluckBass, FmBass],
            kits: &[Kit::Acoustic, Kit::Orchestral],
            duck: 0.0,
            human: 0.008,
        },
        "djent_chainsaw" => Pool {
            lead: &[SawLead, SquareLead, Brass],
            counter: &[SquareLead, SawLead],
            pad: &[WarmPad, Strings],
            keys: &[Pluck, SquareLead],
            arp: &[Pluck, SquareLead],
            bass: &[AcidBass, SawBass, FmBass],
            kits: &[Kit::Industrial, Kit::Electro],
            duck: 0.15,
            human: 0.004,
        },
        "woodland_drone" => Pool {
            lead: &[Flute, Pluck, Kalimba, Harp],
            counter: &[Flute, Harp],
            pad: &[Strings, WarmPad],
            keys: &[Pluck, Harp, Kalimba],
            arp: &[Harp, Kalimba, Pluck],
            bass: &[SubBass, PluckBass],
            kits: &[Kit::Tribal, Kit::Acoustic],
            duck: 0.0,
            human: 0.012,
        },
        "bot_vocoder" => Pool {
            lead: &[SquareLead, SawLead, FmBell],
            counter: &[SquareLead, FmBell],
            pad: &[GlassPad, WarmPad],
            keys: &[FmBell, ElectricPiano, SquareLead],
            arp: &[SquareLead, FmBell, MusicBox],
            bass: &[AcidBass, FmBass, SawBass],
            kits: &[Kit::Electro, Kit::Eight08, Kit::Chip],
            duck: 0.25,
            human: 0.002,
        },
        _ => Pool {
            lead: &[SawLead, SuperSaw, SquareLead, Brass],
            counter: &[SquareLead, FmBell, Flute],
            pad: &[WarmPad, SuperSaw, GlassPad, Strings],
            keys: &[ElectricPiano, Pluck, MusicBox],
            arp: &[Pluck, SquareLead, FmBell, MusicBox],
            bass: &[SawBass, SubBass, Bass808, FmBass],
            kits: &[Kit::Electro, Kit::Eight08, Kit::Acoustic],
            duck: 0.3,
            human: 0.004,
        },
    }
}

/// Inputs that steer sound choice.
pub struct PaletteRequest<'a> {
    pub synth_mode: &'a str,
    pub region_lead: Option<&'a str>,
    pub region_kit: Option<&'a str>,
    pub chip_quality: bool,
    pub feeling_brightness: f64,
    pub lyric_flavor: &'a str,
    pub has_vocals: bool,
    pub orchestral_theme: bool,
    pub full_random: bool,
}

/// Returns the two percussion pieces a kit uses for accents.
fn percussion(kit: Kit) -> [Piece; 2] {
    match kit {
        Kit::Tribal => [Piece::Conga(190.0), Piece::Conga(270.0)],
        Kit::Chip => [Piece::Wood, Piece::Rim],
        Kit::Orchestral => [Piece::Tambourine, Piece::Shaker],
        Kit::Industrial => [Piece::Cowbell, Piece::Rim],
        Kit::Eight08 => [Piece::Shaker, Piece::Cowbell],
        Kit::LoFi => [Piece::Shaker, Piece::Rim],
        Kit::Acoustic | Kit::Electro => [Piece::Shaker, Piece::Tambourine],
    }
}

/// Chooses sounds for a piece.
pub fn choose(req: &PaletteRequest<'_>, rng: &mut Rand) -> Palette {
    let pool = pool(req.synth_mode);
    let mut lead = *rng.pick(pool.lead);
    let mut counter = *rng.pick(pool.counter);
    let mut pad = *rng.pick(pool.pad);
    let keys = *rng.pick(pool.keys);
    let mut arp = *rng.pick(pool.arp);
    let mut bass = *rng.pick(pool.bass);
    let mut kit = *rng.pick(pool.kits);

    if req.chip_quality {
        lead = Patch::SquareLead;
        counter = Patch::SquareLead;
        arp = Patch::SquareLead;
        pad = Patch::Organ;
        bass = Patch::FmBass;
        kit = Kit::Chip;
    }
    if let Some(patch) = req.region_lead.and_then(Patch::from_key)
        && !req.chip_quality
        && rng.chance(0.8)
    {
        lead = patch;
        if counter == lead {
            counter = *rng.pick(pool.counter);
        }
    }
    if let Some(chosen) = req.region_kit.and_then(Kit::from_key)
        && !req.chip_quality
        && rng.chance(0.75)
    {
        kit = chosen;
    }
    if counter == lead {
        counter = if lead == Patch::Flute {
            Patch::Marimba
        } else {
            Patch::Flute
        };
    }

    let vocal = if req.synth_mode == "bot_vocoder" {
        VocalStyle::Vocoder
    } else if (req.orchestral_theme && rng.chance(0.35)) || (req.full_random && rng.chance(0.2)) {
        VocalStyle::Choir
    } else {
        VocalStyle::Sung
    };

    let (mut singer, shift) = match req.lyric_flavor {
        "dark" | "epic" if rng.chance(0.7) => (Speaker::tenor(), -12.0),
        "playful" => (Speaker::soprano(), 0.0),
        "sorrow" | "love" | "dream" => (Speaker::alto(), 0.0),
        _ => match rng.below(4) {
            0 => (Speaker::tenor(), -12.0),
            1 => (Speaker::bass(), -17.0),
            2 => (Speaker::soprano(), 0.0),
            _ => (Speaker::alto(), 0.0),
        },
    };
    singer.brightness = (0.35 + 0.3 * req.feeling_brightness).clamp(0.3, 0.9);
    singer.jitter = rng.uniform(0.002, 0.008);
    singer.vibrato = rng.uniform(0.25, 0.5);
    if vocal == VocalStyle::Vocoder {
        singer.robot = true;
        singer.vibrato = 0.0;
    }

    let duck = if req.has_vocals {
        pool.duck * 0.85
    } else {
        pool.duck
    };
    Palette {
        lead,
        counter,
        pad,
        keys,
        arp,
        bass,
        strings: Patch::Strings,
        brass: Patch::Brass,
        kit,
        perc: percussion(kit),
        vocal,
        singer,
        singer_shift: shift,
        human: pool.human,
        duck,
        echo: if matches!(req.synth_mode, "chime_arp" | "supersaw") {
            0.32
        } else {
            0.16
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Builds a palette request for a mood.
    fn request(mode: &str) -> PaletteRequest<'_> {
        PaletteRequest {
            synth_mode: mode,
            region_lead: None,
            region_kit: None,
            chip_quality: false,
            feeling_brightness: 1.0,
            lyric_flavor: "epic",
            has_vocals: true,
            orchestral_theme: false,
            full_random: false,
        }
    }

    /// Checks that different seeds choose different sounds.
    #[test]
    fn different_seeds_choose_different_sounds() {
        let mut leads = std::collections::HashSet::new();
        for seed in 0..40 {
            let p = choose(&request("supersaw"), &mut Rand::new(seed));
            leads.insert(p.lead);
        }
        assert!(leads.len() >= 3, "only {} lead patches", leads.len());
    }

    /// Checks that chip quality forces chip sounds.
    #[test]
    fn chip_quality_forces_chip_sounds() {
        let mut req = request("warm_ep");
        req.chip_quality = true;
        let p = choose(&req, &mut Rand::new(1));
        assert_eq!(p.kit, Kit::Chip);
        assert_eq!(p.lead, Patch::SquareLead);
    }

    /// Checks that region hints are honoured most of the time.
    #[test]
    fn region_hints_are_honoured_most_of_the_time() {
        let mut req = request("supersaw");
        req.region_lead = Some("kalimba");
        let hits = (0..50)
            .filter(|s| choose(&req, &mut Rand::new(*s)).lead == Patch::Kalimba)
            .count();
        assert!(hits > 30, "{hits}");
    }

    /// Checks that the lead and counter-melody use different sounds.
    #[test]
    fn lead_and_counter_differ() {
        for seed in 0..60 {
            let p = choose(&request("chime_arp"), &mut Rand::new(seed));
            assert_ne!(p.lead, p.counter);
        }
    }
}
