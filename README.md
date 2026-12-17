# Generative Media Studio

Generative Media Studio composes music, writes branching stories, renders them
with a software 3D camera, and scores the story with music that follows its
tension. It runs as a terminal workstation or as a scriptable command line, in
one Rust binary.

- **Audio**: song forms (verse / chorus / bridge, build / drop, or cinematic
  climax) with a chorus melody that returns exactly, a separate instrumental
  riff, and eight synthesized parts (vocals, drums, beats, bass, synths, lead,
  orchestral, cinematic). Each piece draws from 22 instrument timbres and 8
  drum kits. Vocals are formant-synthesized singing with generated rhyming
  lyrics, or a vowel choir. Per-part reverb, a mastering chain and a lookahead
  limiter finish the mix. Writes WAV, AIFF, AU and RAW
  itself; MP3, OGG and FLAC go through `ffmpeg` when it is installed.
- **Cinema**: a story planner with characters, relationships, plot threads,
  Chekhov's-gun setups, branching forks and continuity you can carry from one
  episode to the next. A camera planner and a 3D renderer turn it into frames.
  Exports GIF, MP4, a PNG storyboard, a Markdown screenplay or JSON.
- **Studio**: both together. The story's genre and tone choose the feeling,
  theme and region of the score. Its tension curve shapes the music's energy,
  and forks, betrayals, reveals and standoffs land on impacts. Picture and sound
  export together, with a manifest that replays the production exactly.

Everything is seeded. The same seed and settings produce the same notes, the
same story and the same frames.

## Install

```sh
cargo install --path .
```

Requires Rust 1.90 or newer. Registries and data are compiled into the binary;
nothing else needs to be installed. Optional tools:

| Tool | Used for |
| --- | --- |
| `ffmpeg` | MP4 video, audio muxing, MP3/OGG/FLAC export |
| `afplay`, `aplay` or `paplay` | Audio preview (`--play`, and playback in the TUI) |

Without `ffmpeg`, MP4 requests fall back to GIF and compressed audio formats
fall back to WAV, with a note on stderr.

## Quick start

```sh
generative-media-studio                   # open the terminal UI
generative-media-studio tui --tab cinema  # open it on a specific tab

generative-media-studio audio -m heroic -t cinematic -r global -d 30 -s 42 -o theme.wav
generative-media-studio cinema -m cutscene -g sci_fi_noir -t paranoid -s 42 -f gif -o scene.gif
generative-media-studio studio -m movie -g thriller -t relentless -s 7 -o film
```

Leave a creative choice out and it is randomized. Every run prints its seed.
Names that do not match get suggestions:

```text
$ generative-media-studio audio -m heroik
error: unknown feeling 'heroik'; did you mean heroic?
```

Browse what is available:

```sh
generative-media-studio list feelings --filter dark
generative-media-studio list genres --json
```

## Terminal UI

Three tabs share one layout: settings on the left, results on the right.

| Tab | Shows |
| --- | --- |
| Studio | Picture preview, tension curve with fork markers, master waveform |
| Audio | One waveform lane per part, master, bar energy, arrangement sections |
| Cinema | Picture preview, subtitles, fork markers, tension curve |

Rendering runs on background threads, so the interface stays responsive.

| Key | Action |
| --- | --- |
| `↑` `↓` | Choose a setting |
| `←` `→` | Change it (`shift` for bigger steps) |
| `enter` | Open the filterable picker, edit text, toggle |
| `g` / `r` | Generate / randomize and generate |
| `space` | Play from the start / stop |
| `,` `.` | Previous / next shot |
| `f` | Take the next option at the nearest fork and regenerate |
| `e` | Export to the current folder |
| `tab`, `1` `2` `3` | Switch tabs |
| `?` / `q` | Help / quit |

Details are in [docs/tui.md](docs/tui.md).

## Reproducibility

`-s <seed>` fixes every random choice. A studio run also writes
`<name>.studio.json`, which records all settings. Replay it later:

```sh
generative-media-studio studio --replay film.studio.json --emit audio,video -o film_again
```

Seeds are specific to this program. They do not reproduce output from earlier
Python prototypes of the audio and cinema generators.

## Continuing a series

```sh
generative-media-studio cinema -m show -s 4 -f md -o ep1.md --save-continuity world.json
generative-media-studio cinema -m show -s 5 -f md -o ep2.md --load-continuity world.json
```

The continuity file carries the cast, their relationships, status and
grudges, and the open plot threads. Force a fork with `--choice EP1_B3=B`.

## Documentation

- [docs/cli.md](docs/cli.md): every command and option
- [docs/tui.md](docs/tui.md): the terminal UI
- [docs/architecture.md](docs/architecture.md): how the engines work
- [docs/data.md](docs/data.md): the registry files and how to extend them
- [CHANGELOG.md](CHANGELOG.md)

## Development

```sh
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

Tests never play audio or open a real terminal: the UI is exercised through an
off-screen backend, and the CLI tests run the binary with stdin closed.

## License

MIT. See [LICENSE](LICENSE).
