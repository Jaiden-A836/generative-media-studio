//! Algorithmic cinematographer: chooses shot grammar, angle, lens and camera
//! motion from tension, power balance and the dramatic action.

use serde::{Deserialize, Serialize};

use super::narrative::Action;
use crate::registry::cinema::Tone;
use crate::rng::Rand;

macro_rules! label_enum {
    ($(#[$meta:meta])* $name:ident { $($variant:ident => $label:literal),+ $(,)? }) => {
        $(#[$meta])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
        #[serde(rename_all = "SCREAMING_SNAKE_CASE")]
        pub enum $name { $($variant),+ }

        impl $name {
            /// Upper-case label used in the HUD and screenplay.
            pub fn label(self) -> &'static str {
                match self { $(Self::$variant => $label),+ }
            }
        }
    };
}

label_enum!(
    /// Framing of a shot.
    ShotType {
        ExtremeWide => "EXTREME_WIDE",
        Wide => "WIDE",
        TwoShot => "TWO_SHOT",
        Medium => "MEDIUM",
        OverShoulder => "OVER_SHOULDER",
        CloseUp => "CLOSE_UP",
        ExtremeCloseUp => "EXTREME_CLOSE_UP",
    }
);

label_enum!(
    /// Camera height and roll.
    CameraAngle {
        Low => "LOW",
        Eye => "EYE",
        High => "HIGH",
        Dutch => "DUTCH",
    }
);

label_enum!(
    /// Motion of the camera across a shot.
    CameraMove {
        OrbitRight => "ORBIT_RIGHT",
        OrbitLeft => "ORBIT_LEFT",
        DollyIn => "DOLLY_IN",
        DollyOut => "DOLLY_OUT",
        CraneDown => "CRANE_DOWN",
        Handheld => "HANDHELD",
        PushTight => "PUSH_TIGHT",
        Static => "STATIC",
    }
);

/// Camera start and end positions, target, lens and roll for one shot.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CameraRig {
    pub pos_start: [f64; 3],
    pub pos_end: [f64; 3],
    pub look_at: [f64; 3],
    pub fov_deg: f64,
    pub dutch_deg: f64,
    pub shot_type: ShotType,
    pub camera_angle: CameraAngle,
    pub camera_move: CameraMove,
}

fn round3(v: f64) -> f64 {
    (v * 1000.0).round() / 1000.0
}

/// Inputs describing the moment to be shot.
pub struct ShotRequest {
    pub beat_idx: usize,
    pub is_act_start: bool,
    pub tension: f64,
    pub power_diff: f64,
    pub action: Action,
    pub speaker_pos: [f64; 3],
    pub listener_pos: [f64; 3],
}

/// Plans shots; remembers the last one to avoid repeating coverage.
pub struct Cinematographer<'a> {
    tone: &'a Tone,
    last_shot: Option<ShotType>,
}

impl<'a> Cinematographer<'a> {
    /// Creates a cinematographer with the tone's cutting and roll habits.
    pub fn new(tone: &'a Tone) -> Self {
        Self {
            tone,
            last_shot: None,
        }
    }

    /// Returns the rig and the shot duration in seconds.
    pub fn plan_rig(&mut self, req: &ShotRequest, rng: &mut Rand) -> (CameraRig, f64) {
        let tension = req.tension;
        let shot = if req.is_act_start {
            if req.beat_idx == 0 {
                ShotType::ExtremeWide
            } else {
                ShotType::Wide
            }
        } else if tension > 0.80 || matches!(req.action, Action::Betrayal | Action::Revelation) {
            *rng.pick(&[ShotType::CloseUp, ShotType::ExtremeCloseUp])
        } else if matches!(req.action, Action::Confrontation | Action::Standoff) {
            if self.last_shot != Some(ShotType::OverShoulder) {
                ShotType::OverShoulder
            } else {
                ShotType::CloseUp
            }
        } else if tension < 0.38 {
            *rng.pick(&[ShotType::Wide, ShotType::TwoShot])
        } else {
            *rng.pick(&[ShotType::Medium, ShotType::OverShoulder, ShotType::TwoShot])
        };

        let (angle, dutch_deg) = if rng.chance(self.tone.dutch_prob * (0.45 + tension)) {
            (CameraAngle::Dutch, *rng.pick(&[-7.5, -5.5, 5.5, 7.5]))
        } else if req.power_diff > 0.20 {
            (CameraAngle::Low, 0.0)
        } else if req.power_diff < -0.20 {
            (CameraAngle::High, 0.0)
        } else {
            (CameraAngle::Eye, 0.0)
        };

        let [sx, _, sz] = req.speaker_pos;
        let [lx, _, lz] = req.listener_pos;
        let (mid_x, mid_z) = ((sx + lx) * 0.5, (sz + lz) * 0.5);

        let (dist, fov_deg, look_at) = match shot {
            ShotType::ExtremeWide => (14.5, 62.0, [mid_x, 1.5, mid_z]),
            ShotType::Wide => (10.5, 54.0, [mid_x, 1.4, mid_z]),
            ShotType::TwoShot => (7.2, 46.0, [mid_x, 1.45, mid_z]),
            ShotType::Medium => (5.2, 42.0, [sx * 0.8 + mid_x * 0.2, 1.5, sz]),
            ShotType::OverShoulder => (4.4, 40.0, [sx, 1.55, sz]),
            ShotType::CloseUp => (3.1, 34.0, [sx, 1.62, sz]),
            ShotType::ExtremeCloseUp => (2.2, 28.0, [sx, 1.68, sz]),
        };
        let cam_y = match angle {
            CameraAngle::Low => 0.75,
            CameraAngle::Eye => 1.60,
            CameraAngle::High => 2.85,
            CameraAngle::Dutch => 1.55,
        };

        let (base_x, base_z) = if shot == ShotType::OverShoulder {
            (lx + if lx >= 0.0 { 0.9 } else { -0.9 }, lz - 2.6)
        } else {
            (look_at[0] + rng.uniform(-1.4, 1.4), look_at[2] - dist)
        };

        let camera_move = if matches!(shot, ShotType::ExtremeWide | ShotType::Wide) {
            *rng.pick(&[
                CameraMove::OrbitRight,
                CameraMove::OrbitLeft,
                CameraMove::DollyIn,
                CameraMove::CraneDown,
            ])
        } else if tension > 0.76 {
            *rng.pick(&[
                CameraMove::Handheld,
                CameraMove::DollyIn,
                CameraMove::PushTight,
            ])
        } else {
            *rng.pick(&[
                CameraMove::DollyIn,
                CameraMove::DollyOut,
                CameraMove::OrbitRight,
                CameraMove::Static,
            ])
        };

        let p = |x: f64, y: f64, z: f64| [round3(x), round3(y), round3(z)];
        let mut pos_start = p(base_x, cam_y, base_z);
        let pos_end = match camera_move {
            CameraMove::DollyIn => p(base_x * 0.92, cam_y, base_z + dist * 0.22),
            CameraMove::PushTight => p(base_x * 0.85, cam_y + 0.05, base_z + dist * 0.30),
            CameraMove::DollyOut => p(base_x * 1.08, cam_y + 0.12, base_z - dist * 0.20),
            CameraMove::OrbitRight => p(base_x + 2.2, cam_y, base_z + 0.3),
            CameraMove::OrbitLeft => p(base_x - 2.2, cam_y, base_z + 0.3),
            CameraMove::CraneDown => {
                pos_start = p(base_x, cam_y + 1.8, base_z - 1.2);
                p(base_x, cam_y, base_z + 0.6)
            }
            CameraMove::Handheld | CameraMove::Static => pos_start,
        };

        let base_dur = 2.6 - self.tone.cut_rate * 0.95 - tension * 0.40;
        let duration =
            ((base_dur + rng.uniform(-0.20, 0.20)).clamp(1.2, 3.2) * 100.0).round() / 100.0;
        self.last_shot = Some(shot);
        (
            CameraRig {
                pos_start,
                pos_end,
                look_at,
                fov_deg,
                dutch_deg,
                shot_type: shot,
                camera_angle: angle,
                camera_move,
            },
            duration,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::registry::cinema::cinema;

    fn request(tension: f64, action: Action, start: bool, idx: usize) -> ShotRequest {
        ShotRequest {
            beat_idx: idx,
            is_act_start: start,
            tension,
            power_diff: 0.0,
            action,
            speaker_pos: [-1.65, 0.0, 8.0],
            listener_pos: [1.65, 0.0, 8.4],
        }
    }

    #[test]
    fn opening_is_an_extreme_wide() {
        let tone = &cinema().tones["tragic"];
        let mut cam = Cinematographer::new(tone);
        let mut rng = Rand::new(2);
        let (rig, _) = cam.plan_rig(&request(0.3, Action::Establish, true, 0), &mut rng);
        assert_eq!(rig.shot_type, ShotType::ExtremeWide);
    }

    #[test]
    fn confrontations_alternate_coverage() {
        let tone = &cinema().tones["heroic"];
        let mut cam = Cinematographer::new(tone);
        let mut rng = Rand::new(3);
        let (a, _) = cam.plan_rig(&request(0.5, Action::Confrontation, false, 3), &mut rng);
        let (b, _) = cam.plan_rig(&request(0.5, Action::Confrontation, false, 4), &mut rng);
        assert_eq!(a.shot_type, ShotType::OverShoulder);
        assert_eq!(b.shot_type, ShotType::CloseUp);
    }

    #[test]
    fn durations_and_lenses_stay_in_range() {
        let tone = &cinema().tones["paranoid"];
        let mut cam = Cinematographer::new(tone);
        let mut rng = Rand::new(9);
        for i in 0..200 {
            let tension = (i % 10) as f64 / 10.0;
            let (rig, dur) = cam.plan_rig(
                &request(tension, Action::Investigate, i % 7 == 0, i),
                &mut rng,
            );
            assert!((1.2..=3.2).contains(&dur));
            assert!((28.0..=62.0).contains(&rig.fov_deg));
            assert!(rig.pos_start.iter().all(|v| v.is_finite()));
        }
    }

    #[test]
    fn labels_match_serialized_names() {
        let json = serde_json::to_string(&ShotType::ExtremeCloseUp).expect("serialize");
        assert_eq!(json, format!("\"{}\"", ShotType::ExtremeCloseUp.label()));
    }
}
