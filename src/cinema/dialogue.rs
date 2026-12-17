//! Compositional dialogue: trait-driven openers, cores, subtext and closers.

use super::narrative::{Character, Edge, Intent};
use crate::rng::Rand;

fn openers(intent: Intent) -> &'static [&'static str] {
    match intent {
        Intent::Confront => &[
            "You never told me",
            "Look at what you left behind:",
            "Stop pretending about",
        ],
        Intent::Deflect => &[
            "That's not the real threat\u{2014}",
            "You're asking the wrong question about",
            "We don't have margin for",
        ],
        Intent::Reveal => &[
            "I verified the truth about",
            "You need to hear this now:",
            "It was never an accident\u{2014}",
        ],
        Intent::Bargain => &[
            "Give me leverage on",
            "Here is the only deal left:",
            "Trade me",
        ],
        Intent::Threaten => &[
            "One more step and",
            "Don't test me over",
            "You won't walk out with",
        ],
        Intent::Plead => &["Listen to me before", "If we lose", "Don't burn down"],
        Intent::Observe => &[
            "Something shifted in",
            "Watch the perimeter around",
            "The telemetry broke near",
        ],
    }
}

fn closers(dominant: &str) -> &'static [&'static str] {
    match dominant {
        "paranoia" => &[
            "\u{2014}and somebody is already watching.",
            "\u{2014}we're out of margin.",
            "\u{2014}trust no one in this room.",
        ],
        "deception" => &[
            "\u{2014}at least, that's what they'll report.",
            "\u{2014}if you can still afford it.",
            "\u{2014}check your own ledger first.",
        ],
        "empathy" => &[
            "\u{2014}before anyone else pays for it.",
            "\u{2014}we can still pull back.",
            "\u{2014}I won't leave you in the crossfire.",
        ],
        _ => &[
            "\u{2014}and I'm ending this tonight.",
            "\u{2014}no matter what it costs.",
            "\u{2014}step aside or stand up.",
        ],
    }
}

/// Everything a line of dialogue depends on.
pub struct LineContext<'a> {
    pub speaker: &'a Character,
    pub listener: &'a Character,
    pub intent: Intent,
    pub location: &'a str,
    pub macguffin: &'a str,
    pub relation: Edge,
    pub has_grudge: bool,
    pub thread_label: Option<&'a str>,
}

/// Returns `(dialogue, subtext)` for the situation.
pub fn synthesize(ctx: &LineContext<'_>, rng: &mut Rand) -> (String, String) {
    let LineContext {
        speaker,
        listener,
        location,
        macguffin,
        ..
    } = *ctx;
    let opener = *rng.pick(openers(ctx.intent));
    let (mut core, subtext) = match ctx.intent {
        Intent::Reveal => (
            format!("{}, someone {}", listener.name, speaker.secret),
            "detonating dramatic irony to seize control",
        ),
        Intent::Bargain => (
            format!("the {macguffin} and {} clears {location}", speaker.faction),
            "testing whether loyalty has a price",
        ),
        Intent::Threaten => (
            format!("the {macguffin} stays with me, {}", listener.name),
            if speaker.traits.paranoia > 0.65 {
                "masking fear with intimidation"
            } else {
                "enforcing dominance"
            },
        ),
        Intent::Confront => (
            format!("the {macguffin} at {location}"),
            if ctx.has_grudge {
                "calling out a past betrayal"
            } else if ctx.relation.trust < 0.45 {
                "probing for a lie"
            } else {
                "demanding accountability"
            },
        ),
        Intent::Plead => (
            format!("the {macguffin} now, {location} collapses with it"),
            "appealing to shared history",
        ),
        Intent::Deflect => (
            format!("what happened at {location}"),
            "shielding a hidden faction agenda",
        ),
        Intent::Observe => (
            format!("{location}; the {macguffin} isn't where the logs claim"),
            "reading the room before committing",
        ),
    };

    if let Some(label) = ctx.thread_label
        && rng.chance(0.55)
    {
        core = format!("{core} ({label})");
    }

    let t = &speaker.traits;
    let mut dominant = ("paranoia", t.paranoia);
    for candidate in [
        ("deception", t.deception),
        ("empathy", t.empathy),
        ("resolve", t.resolve),
    ] {
        if candidate.1 > dominant.1 {
            dominant = candidate;
        }
    }
    let closer = *rng.pick(closers(dominant.0));
    (format!("{opener} {core}{closer}"), subtext.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cinema::narrative::Status;
    use crate::registry::cinema::Archetype;
    use indexmap::IndexMap;

    fn who(id: u32, name: &str, traits: Archetype) -> Character {
        Character {
            char_id: id,
            name: name.into(),
            archetype: "broker".into(),
            faction: "Syndicate".into(),
            traits,
            secret: "sold the codes".into(),
            status: Status::Active,
            beliefs: IndexMap::new(),
            grudges: vec![],
            world_pos: [0.0, 0.0, 8.0],
        }
    }

    #[test]
    fn every_intent_produces_a_line() {
        let calm = Archetype {
            ambition: 0.5,
            empathy: 0.9,
            paranoia: 0.1,
            resolve: 0.2,
            deception: 0.1,
        };
        let a = who(0, "Kari", calm);
        let b = who(1, "Vesk", calm);
        let mut rng = Rand::new(4);
        for intent in [
            Intent::Observe,
            Intent::Confront,
            Intent::Bargain,
            Intent::Deflect,
            Intent::Reveal,
            Intent::Threaten,
            Intent::Plead,
        ] {
            let (line, subtext) = synthesize(
                &LineContext {
                    speaker: &a,
                    listener: &b,
                    intent,
                    location: "the Archive",
                    macguffin: "ledger",
                    relation: Edge {
                        trust: 0.3,
                        tension: 0.5,
                        leverage: 0.5,
                        debt: 0.1,
                    },
                    has_grudge: false,
                    thread_label: Some("missing signal"),
                },
                &mut rng,
            );
            assert!(line.len() > 20 && !subtext.is_empty(), "{intent:?}");
        }
    }

    #[test]
    fn dominant_trait_picks_the_closer() {
        let sly = Archetype {
            ambition: 0.1,
            empathy: 0.1,
            paranoia: 0.2,
            resolve: 0.2,
            deception: 0.99,
        };
        let a = who(0, "Kari", sly);
        let b = who(1, "Vesk", sly);
        let mut rng = Rand::new(1);
        let (line, _) = synthesize(
            &LineContext {
                speaker: &a,
                listener: &b,
                intent: Intent::Plead,
                location: "Dock",
                macguffin: "key",
                relation: Edge {
                    trust: 0.5,
                    tension: 0.5,
                    leverage: 0.5,
                    debt: 0.0,
                },
                has_grudge: false,
                thread_label: None,
            },
            &mut rng,
        );
        assert!(
            line.contains("report") || line.contains("afford") || line.contains("ledger"),
            "{line}"
        );
    }
}
