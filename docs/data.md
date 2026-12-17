# Registry data

The creative vocabulary lives in two JSON files compiled into the binary with
`include_str!`:

- `data/audio.json`
- `data/cinema.json`

`registry::audio()` and `registry::cinema()` parse them once. Entry order is
kept, so random picks stay stable between builds. After editing, rebuild; no
runtime files are read.

## `audio.json`

| Table | Entries | Contents |
| --- | --- | --- |
| `scales` | 90 | Name to semitone intervals |
| `markov` | 24 | Chord-progression transition matrices |
| `grooves` | 54 | Drum and bass patterns |
| `phrase_rhythms` | 28 | Rhythms for hook phrases |
| `contours` | 26 | Melodic shapes |
| `regions` | 50 | Regional styles, some overriding the scale |
| `themes` | 82 | `parts`, `synth_mode`, `groove_hint`, `description` |
| `feelings` | 120 | Scale, chord matrix, root and tempo ranges, grooves, contours, reverb, brightness, dissonance, pluck damping, vowels |
| `qualities` | 12 | `sr`, `bits`, `sampwidth`, `oversample`, `reverb_mult`, `drive`, `stereo_width`, `exciter`, `haas_ms` |

## `cinema.json`

| Table | Entries | Contents |
| --- | --- | --- |
| `formats` | 5 | Acts, default shots, cast size, fork count, episodes |
| `genres` | 6 | Tension and mystery bias, pacing, weather, environment, palette, factions, macguffins, locations |
| `tones` | 6 | Three-point tension curve and cut rate |
| `palettes` | 7 | Sky, accent and rim colors |
| `archetypes` | 6 | Trait ranges for character types |
| `name_syllables` | 3 | Starts, middles and ends for generated names |
| `qualities` | 4 | Frame size, rate, grain and letterbox |

## Checks

Both registries have a `validate` method, called from the test suite. It fails
when a reference is broken: a feeling naming a missing scale or matrix, a
theme naming a missing groove, a genre naming a missing palette, and similar.
Add an entry, run `cargo test`, and a typo shows up as a failing test that
names the entry.

## Adding an entry

1. Copy a nearby entry in the right table and change its name and values.
2. Keep names lowercase with underscores.
3. Run `cargo test` and `generative-media-studio list <table> --filter <name>`.
4. Use the new name on the command line or in the UI picker.
