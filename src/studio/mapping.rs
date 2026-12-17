//! How story choices steer the music.

use crate::audio::render::ScoreCues;
use crate::cinema::narrative::Action;
use crate::cinema::story::Story;

/// Musical direction derived from a story's genre and tone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Direction {
    pub feeling: &'static str,
    pub theme: &'static str,
    pub region: &'static str,
}

/// Picks feeling, theme and region for a genre and tone.
///
/// Unknown names fall back to a neutral cinematic direction.
pub fn direction_for(genre: &str, tone: &str) -> Direction {
    let (theme, region) = match genre {
        "sci_fi_noir" => ("blade_runner_vangelis", "global"),
        "dark_fantasy" => ("bloodborne_gothic", "nordic"),
        "thriller" => ("psychological_thriller", "global"),
        "space_opera" => ("space_opera_golden_age", "global"),
        "western_frontier" => ("spaghetti_western", "america"),
        "psychological_horror" => ("silent_hill_fog", "global"),
        _ => ("cinematic", "global"),
    };
    let feeling = match tone {
        "tragic" => "grief",
        "heroic" => "heroic",
        "paranoid" => "paranoia",
        "melancholic" => "melancholy",
        "relentless" => "urgency",
        "enigmatic" => "mystery",
        _ => "wonder",
    };
    Direction {
        feeling,
        theme,
        region,
    }
}

/// Builds intensity and accent cues from a story's shots.
///
/// Intensity follows each shot's tension at the shot's midpoint. Accents fall
/// on episode openings, forks and the big dramatic turns.
pub fn cues_for(story: &Story) -> ScoreCues {
    let mut cues = ScoreCues::default();
    let mut clock = 0.0;
    for episode in &story.episodes {
        cues.accents.push(clock);
        for beat in &episode.beats {
            cues.intensity
                .push((clock + beat.duration_sec * 0.5, beat.tension));
            let turning_point = matches!(
                beat.action_type,
                Action::Betrayal | Action::Revelation | Action::Standoff
            );
            if beat.choice_node.is_some() || turning_point {
                cues.accents.push(clock);
            }
            clock += beat.duration_sec;
        }
    }
    cues
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cinema::story::{StoryEngine, StoryParams};
    use crate::registry::{audio, cinema};

    #[test]
    fn every_mapping_target_exists_in_the_registry() {
        let a = audio();
        for genre in cinema().genres.keys() {
            for tone in cinema().tones.keys() {
                let d = direction_for(genre, tone);
                assert!(
                    a.feelings.contains_key(d.feeling),
                    "{genre}/{tone}: feeling {}",
                    d.feeling
                );
                assert!(
                    a.themes.contains_key(d.theme),
                    "{genre}/{tone}: theme {}",
                    d.theme
                );
                assert!(
                    a.regions.contains_key(d.region),
                    "{genre}/{tone}: region {}",
                    d.region
                );
            }
        }
        let fallback = direction_for("?", "?");
        assert!(a.feelings.contains_key(fallback.feeling));
        assert!(a.themes.contains_key(fallback.theme));
    }

    #[test]
    fn cues_cover_the_whole_story_in_order() {
        let story = StoryEngine::new()
            .generate(
                &StoryParams {
                    format: "season".into(),
                    seed: 4,
                    ..StoryParams::default()
                },
                None,
            )
            .expect("story");
        let cues = cues_for(&story);
        assert_eq!(cues.intensity.len(), story.beat_count());
        assert!(cues.intensity.windows(2).all(|w| w[0].0 < w[1].0));
        let last = cues.intensity.last().expect("points").0;
        assert!(last < story.duration_sec());
        assert!(cues.accents.len() >= story.episodes.len());
        assert_eq!(cues.accents[0], 0.0);
    }
}
