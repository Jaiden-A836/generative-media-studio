# Architecture

Generative Media Studio is one crate with a library and a binary. The library
holds three engines and the code that joins them; the binary is a thin `main`
over `commands::run`.

```text
            cli ──► commands ──┐
                               ├──► studio ──► audio
            tui ───────────────┘          └──► cinema
                                  registry (data)   rng (seeded)
```

| Module | Role |
| --- | --- |
| `registry` | Parses the embedded JSON tables once and validates cross-references |
| `rng` | `Rand`, a seeded ChaCha8 generator used by every engine |
| `audio` | Composition, synthesis, mixing, mastering, export, playback |
| `cinema` | Story planning, camera, dialogue, rasterizer, 3D render, export |
| `studio` | Maps a story to score direction and exports picture and sound together |
| `cli`, `commands`, `names` | Argument definitions, command handlers, name matching |
| `tui` | The terminal UI |

## Determinism

Each run builds a `Rand` from the seed and passes it down. Parallel work
(per-part reverb, frame rendering) splits only deterministic computation, and
results are collected in order, so thread count never changes output. Frame
grain and weather derive from the frame index.

## Audio

1. **Direction.** Feeling, theme and region select a scale, a Markov chord
   matrix, a groove, phrase rhythms and melodic contours from the registry.
2. **Arrangement.** The piece is split into bars along an arc. Normally this is
   intro, verse, build, climax, outro; very short pieces use fewer sections.
   Each bar has an energy, a chord voiced to move smoothly from the last, and a
   set of active parts. A short hook motif returns throughout.
3. **Performance.** Each part writes into its own stem: Karplus-Strong plucks,
   FM chimes, a formant vocal choir, drum and percussion voices, oversampled
   pads, strings and brass, and cinematic booms and risers.
4. **Space.** Every stem passes through a reverb with pre-delay, allpass
   diffusers and a cross-coupled feedback delay network with air damping. Stems
   run on parallel threads and are panned with a constant-power law.
5. **Mastering.** DC block, sub-bass mono, exciter, tilt, optional drive or bit
   reduction for the lo-fi tiers, and an anti-alias filter.
6. **Mix.** Level scaling by active parts, RMS make-up gain and a lookahead
   limiter (sliding-window peak with a smoothed gain envelope).

`ScoreCues` lets an outside caller steer a composition: an intensity curve
scales energy, and accent times force a boom and a sparkle on that bar. The
studio uses this to follow a story.

Writers for WAV (16 and 24 bit), AIFF, AU and RAW are built in. Other formats
call `ffmpeg`.

## Cinema

1. **Continuity.** A cast is created (or restored from a saved state) with
   archetype traits, factions, secrets, beliefs and grudges, plus a
   relationship graph and open plot threads.
2. **Planning.** A utility planner with lookahead picks each beat's action and
   intent to follow the tone's tension curve. Forks appear at planned points;
   each offers a ruthless, a diplomatic and a deceptive option, resolved by the
   branch policy or a `NODE=CHOICE` override. Setups are tracked so they pay
   off before the end.
3. **Writing.** A dialogue synthesizer builds lines from intent, subtext,
   location and the story's objects.
4. **Camera.** Shot size, angle, lens and movement follow the beat's action and
   tension. Each beat stores where every character stands for that shot.
5. **Rendering.** A software perspective renderer draws procedural
   environments, characters, fog, weather, vignette, grain and letterbox into
   an RGB frame, using only a small rasterizer (lines, polygons, ellipses,
   bitmap text).
6. **Export.** Frames render in parallel batches and stream into a GIF encoder,
   an `ffmpeg` pipe for MP4 (optionally with the score), a PNG contact sheet,
   or text outputs.

## Studio

`studio::mapping` turns a genre into a theme and region, a tone into a
feeling, and a story into `ScoreCues`: the intensity curve follows shot
tension, and accents fall on episode starts, forks and betrayals, reveals and
standoffs. `studio::production` runs both engines, mixes the score, and
exports files plus a manifest. The manifest holds the complete
`ProductionParams`, so `--replay` rebuilds the same production.

## Terminal UI

`tui::app::App` holds state and handles keys; `tui::ui` draws it with
ratatui. Long work runs in `tui::jobs::Job`, a thread plus a channel polled each
tick, with shared progress counters. The picture preview renders single frames
at a small fixed size on the UI thread; everything heavy is in jobs. The
picture reaches the terminal as `▀` half-block cells, two pixels per cell.

Tests drive `App` with key events and draw into a `TestBackend`.

## Dependencies

`ratatui` (UI), `clap` and `clap_complete` (CLI), `serde` and `serde_json`
(data and manifests), `indexmap` (ordered registries), `rand_chacha` and
`rand_core` (seeded randomness), `gif`, `image` (PNG only) and `font8x8`
(output and text), `anyhow` and `thiserror` (errors).
