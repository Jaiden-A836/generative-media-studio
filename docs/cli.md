# Command line reference

```text
vespera [COMMAND]
```

With no command, Vespera opens the terminal UI if both stdin and stdout are
terminals, and prints help otherwise. Errors go to stderr with a non-zero exit
code. Notes (such as an `ffmpeg` fallback) also go to stderr, so stdout stays
clean for scripting.

## Common behavior

- A creative option left out is chosen at random from a generator seeded with
  `--seed`. Without `--seed`, a fresh seed is used and printed.
- Names are matched after lowercasing and treating `-` and spaces as `_`. An
  unknown name fails with the closest matches.
- `vespera list <table>` shows valid names for every option.

## `vespera audio` (alias `a`)

Composes music and exports it.

| Option | Meaning | Default |
| --- | --- | --- |
| `-m, --feeling` | Feeling (`--mood` also works) | random |
| `-t, --theme` | Theme | random |
| `-r, --region` | Regional style | random |
| `-i, --instruments` | Comma list of `vocals,drums,beats,synths,orchestral,cinematic` | from the theme |
| `-d, --duration` | Length in seconds | 24 |
| `-b, --bpm` | Tempo | from the feeling |
| `-v, --volume` | Master gain, 0.0 to 2.0 | 1 |
| `-q, --quality` | Quality tier, see `vespera list qualities` | `ultra` |
| `-f, --format` | `wav`, `aiff`, `au`, `raw`, or `mp3`/`ogg`/`flac` via `ffmpeg` | `wav` |
| `-o, --out` | Output path | `vespera_score.wav` |
| `-s, --seed` | Seed | random |
| `--rand` | Randomize every musical choice, including parts | off |
| `--stems` | Also write one file per active part | off |
| `--no-export` | Render and report only | off |
| `--play` | Play through the system player when done | off |

With none of feeling, theme and region given, the piece is fully randomized,
as with `--rand`.

## `vespera cinema` (alias `c`)

Generates a story and renders it.

| Option | Meaning | Default |
| --- | --- | --- |
| `-m, --mode` | `scene`, `cutscene`, `show`, `season`, `movie` | random |
| `-g, --genre` | Genre | random |
| `-t, --tone` | Tone | random |
| `-b, --beats` | Shots per episode | from the format |
| `-e, --episodes` | Episode count | from the format |
| `--branch-policy` | `balanced`, `ruthless`, `diplomatic`, `deceptive`, `random` | `balanced` |
| `--choice NODE=CHOICE` | Force a fork. CHOICE is `1`-`3`, `A`-`C` or a stance. Repeatable | none |
| `--load-continuity FILE` | Continue a saved series | none |
| `--save-continuity FILE` | Save the resulting state | none |
| `-q, --quality` | `draft`, `standard`, `cinema`, `ultra` | `standard` |
| `-f, --format` | `gif`, `mp4`, `png`, `md`, `json` | `gif` |
| `-o, --out` | Output path | `vespera_scene.gif` |
| `-s, --seed` | Seed | random |
| `--no-overlays` | No HUD, fork badges or subtitles | off |
| `--print-script` | Print the screenplay | off |

Fork ids appear in the run summary (`fork EP1_B3: deceptive`). `png` writes a
contact sheet of every shot; `md` a screenplay; `json` the full story data.

## `vespera studio` (aliases `s`, `produce`)

Produces a story with a score that follows it. Accepts the story options of
`cinema`, plus:

| Option | Meaning | Default |
| --- | --- | --- |
| `--feeling`, `--theme`, `--region` | Override what the story implies | from genre and tone |
| `-i, --instruments`, `--bpm`, `-v, --volume` | As in `audio` | |
| `--audio-quality` | Score quality tier | `studio` |
| `-q, --quality` | Video quality | `standard` |
| `--emit LIST` | Any of `video,audio,script,manifest,stems` | `video,audio,script,manifest` |
| `-o, --out BASE` | Base path; extensions are added | `vespera_production` |
| `--replay FILE` | Rebuild a production from its manifest | none |

Outputs for `-o film`: `film.mp4` (or `film.gif` without `ffmpeg`),
`film.wav`, `film.md`, `film.vespera.json`, and with `stems`, one WAV per part.

## `vespera list` (alias `ls`)

```text
vespera list <feelings|themes|regions|scales|grooves|qualities|instruments|
              formats|genres|tones|palettes|video-qualities>
              [--filter TEXT] [--json]
```

`--filter` matches names and descriptions. `--json` prints an array of objects
with a `name` and the table's own fields.

## `vespera tui`

`vespera tui --tab studio|audio|cinema` opens the terminal UI on a tab.

## `vespera completions <shell>`

Prints a completion script for `bash`, `zsh`, `fish`, `elvish` or `powershell`:

```sh
vespera completions zsh > ~/.zfunc/_vespera
```
