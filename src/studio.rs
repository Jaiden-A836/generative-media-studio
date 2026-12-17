//! The merged workstation: a story and the score composed for it.
//!
//! A production generates a story, derives musical direction from its
//! genre, tone and tension curve, composes and masters a score that follows
//! the story's intensity and lands impacts on forks and reversals, and can
//! export picture and sound together.

pub mod mapping;
pub mod production;

pub use production::{Outputs, Production, ProductionParams, compose_production};
