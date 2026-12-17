# Show engine handoff

State of the `show` engine (animated, voiced shows in a chosen style) and what is left.

## Working now

- `generative-media-studio show -s <style> -l <scene|short|episode|movie> --seed N -f <mp4|gif|wav|script|json|sheet> -q <draft|standard|cinema|ultra> -o PATH`
- `--print-script` prints the screenplay; `--no-subtitles` hides subtitles.
- Five styles in `data/shows.json`: `portal_sitcom`, `paper_town`, `tiny_friends`, `family_sitcom`, `hero_academy`. Original names only.
- MP4 needs `ffmpeg`; without it the command writes a GIF and a `.wav` next to it.
- Checks run: `cargo test --release` (177 + 10 pass), `cargo clippy --all-targets -- -D warnings` clean. A rendered contact sheet was inspected by eye. Audio was never listened to.

## Layout (`src/show/`)

| File | Role |
| --- | --- |
| `script.rs` | Episode writer: plots, running gags, guests, slots, line DSL |
| `cast.rs`, `rig.rs`, `draw.rs` | Character designs, 5 art styles, 2× supersampled canvas |
| `sets.rs`, `fx.rs` | 27 backgrounds, visual effects |
| `sound.rs`, `sfx.rs` | Speech, songs, theme, underscore, effects, mix |
| `timeline.rs` | Pacing, entrances, shots, stateless `at(t)` |
| `export.rs` | Frames, GIF, MP4, WAV, screenplay, JSON, sheet |

Data lives in `data/shows.json`; types in `src/registry/shows.rs`.

## Not done

1. `list shows` / `list lengths` in `src/commands/catalog.rs`.
2. A Show tab in the TUI (`src/tui/*`), tested with `TestBackend`.
3. CLI integration test for `show` in `tests/cli.rs`.
4. Docs: README, `docs/architecture.md`, `docs/cli.md`, `docs/data.md`, CHANGELOG detail for the show engine.
5. Quality polish seen in renders:
   - Subtitle box width is wrong for long wrapped lines (it uses the widest line but text overflows at size 30).
   - Close shots sometimes crop heads; camera Y for `Close` and `Medium` needs tuning.
   - Songs use one fixed melody scheme; the tune could vary per format.
   - Only 5 styles; more formats and more plots per format would reduce repetition across seeds.
   - Render speed: 125 s of draft video takes about 45 s; frames are already parallel.
6. Listen to the speech and sung lines. Vocals and music were only checked with numeric proxies.
