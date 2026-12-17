//! Parametric ontologies for music and cinema.
//!
//! Both registries are plain JSON tables under `data/`, embedded at build
//! time and parsed once on first use. Nothing in them is a hardcoded story or
//! score: they only describe the vocabulary the generators draw from.

pub mod audio;
pub mod cinema;
pub mod lyrics;
pub mod shows;

pub use audio::{AudioRegistry, audio};
pub use cinema::{CinemaRegistry, cinema};
pub use lyrics::{LyricBook, lyrics};
pub use shows::{ShowRegistry, shows};
