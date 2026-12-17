# Terminal UI

Open it with `generative-media-studio` or `generative-media-studio tui`. It
needs a terminal at least about 100 columns by 30 rows for comfortable use;
smaller sizes still draw, with less detail. Truecolor terminals show the picture best; others fall back to the
256-color palette.

## Layout

```text
 GENERATIVE MEDIA STUDIO │ 1 STUDIO  2 AUDIO  3 CINEMA
┌ SETTINGS ───────────┐┌ PRODUCTION ─────────────────────────┐
│ ▸ GENRE  ‹ sci_fi ›  ││           picture preview           │
│   TONE   ‹ tense ›   ││ EP1 3/12  BARGAIN  OVER_SHOULDER …  │
│   SEED   42          ││ NAME: dialogue line                 │
│   …                  ││ ■ 00:03 / 00:19                     │
│                      ││   ◆            ◆    fork markers    │
│ cast, score info     ││   ▂▂▃▃▇▇████   tension curve        │
└──────────────────────┘│   ▄▃▃▂▃▄▄▄▇█   master waveform      │
 status line            └─────────────────────────────────────┘
 key hints
```

## Settings

- Choice fields (`‹ value ›`) change with `←` `→`. Long lists (feeling, theme,
  region, format, genre, tone) open a picker on `enter`: type to filter by name
  or description, `↑` `↓` to move, `enter` to choose, `esc` to cancel.
- Number fields step with `←` `→`; `shift` steps by ten. `AUTO` lets the
  generator decide; step below the minimum to return to `AUTO`.
- Text fields (seed, parts) edit after `enter`; `enter` or `esc` finishes. While
  editing, every key is text, including `q`.
- A blank seed is replaced by a fresh one when you generate, and shown in the
  field so the result can be repeated.

## Working with a result

| Key | Action |
| --- | --- |
| `g` | Generate from the settings. Forgets fork choices made with `f` |
| `r` | Randomize the choice fields and seed, then generate |
| `space` | Play from the start, or stop. Studio and Audio play sound |
| `,` `.` | Jump to the previous or next shot (Studio, Cinema) |
| `f` | Take the next option at the fork at or after the playhead, keep the seed, regenerate |
| `e` | Export into the folder Generative Media Studio was started in |
| `tab`, `shift+tab`, `1` `2` `3` | Switch tabs |
| `?` | Key help |
| `q`, `ctrl+c` | Quit |

Only one render runs at a time; the status line shows a spinner, the elapsed
time and, for exports, a percentage.

## Playback

Sound plays through `afplay`, `aplay` or `paplay`, whichever is found first,
by writing a temporary WAV. Playback always starts from the beginning because
those players cannot seek. If none is available, Studio plays the picture
silently and says so in the status line. Stopping, switching tabs or quitting
ends the player process and removes the temporary file.

## Export names

Files are named `studio_<tab>_<seed>` in the current folder:

| Tab | Files |
| --- | --- |
| Audio | `.wav` |
| Cinema | `.gif` |
| Studio | `.mp4` or `.gif`, `.wav`, `.md`, `.studio.json` |

For other formats or quality tiers, use the command line.
