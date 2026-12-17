//! Animated series engine: casts, scripts, voices, 2D cartoon rendering and
//! export, in the style of a chosen show format.

pub mod cast;
pub mod draw;
pub mod export;
pub mod fx;
pub mod rig;
pub mod script;
pub mod sets;
pub mod sfx;
pub mod sound;
pub mod timeline;

use thiserror::Error;

/// Everything that can go wrong while making a show.
#[derive(Debug, Error)]
pub enum ShowError {
    #[error("unknown show style `{name}`{hint}")]
    UnknownFormat { name: String, hint: String },
    #[error("unknown length `{0}`; use scene, short, episode or movie")]
    UnknownLength(String),
    #[error("script error in {context}: {message}")]
    Script { context: String, message: String },
    #[error("unknown render quality `{0}`")]
    UnknownQuality(String),
    #[error("could not write {path}: {source}")]
    Io {
        path: std::path::PathBuf,
        source: std::io::Error,
    },
    #[error("encoding failed: {0}")]
    Encode(String),
    #[error("audio failed: {0}")]
    Audio(String),
}
