# Changelog

All notable changes are listed here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/).

## [0.1.0]

First release. Generative Media Studio is a Rust rewrite and merge of two
earlier Python prototypes, an audio generator and a cinema generator.

### Added

- `audio`: seeded composition with harmony, hook motifs and an arrangement arc,
  six synthesized parts, per-part reverb, mastering and a lookahead limiter.
  Native WAV, AIFF, AU and RAW export; MP3, OGG and FLAC through `ffmpeg`.
- `cinema`: branching story planner with continuity between episodes, a camera
  planner, a software 3D renderer, and GIF, MP4, PNG, Markdown and JSON export.
- `studio`: stories that drive their own score, exported together with a
  manifest that replays the production exactly.
- Terminal UI with Studio, Audio and Cinema tabs, background rendering,
  filterable pickers, picture preview, waveforms, tension curve and playback.
- Command line with `list`, name suggestions, fork overrides, continuity files
  and shell completions.
- Registry data (feelings, themes, regions, scales, grooves, genres, tones and
  more) held in JSON and checked by tests.

### Changed from the prototypes

- Shots draw characters where they stand in that shot. The prototype drew every
  shot with the characters' final positions.
- Frames render in parallel and stream to the encoder instead of being held in
  memory.
- Seeds are specific to this version and do not reproduce prototype output.
