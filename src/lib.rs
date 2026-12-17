//! Generative Media Studio: algorithmic music, cinema and scoring.
//!
//! The crate is organized around three engines:
//!
//! - [`audio`] composes, synthesizes, masters and exports music.
//! - [`cinema`] generates stories with branching and continuity, and renders
//!   them with a software 3D camera.
//! - [`studio`] joins them: a story's genre, tone and tension curve steer a
//!   score, and picture and sound export together.
//!
//! [`tui`] is the terminal workstation; [`cli`] and [`commands`] are the
//! scriptable interface. Every generator is seeded, so a seed reproduces a
//! result exactly.

pub mod audio;
pub mod cinema;
pub mod cli;
pub mod commands;
pub mod names;
pub mod registry;
pub mod rng;
pub mod show;
pub mod studio;
pub mod tui;
