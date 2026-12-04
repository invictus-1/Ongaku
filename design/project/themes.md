# Themes

The eight themes share one token set, and each also has its own character: display face, corners, a background motif and a visualizer style. A theme should feel like a different listening room, while every control stays where you expect it. Switching themes never moves a control or changes its size.

| Theme | Kanji | Room | Display face | Corners | Motif | Visualizer |
| --- | --- | --- | --- | --- | --- | --- |
| **Studio** (default, dark) | 音 *sound* | A quiet control room at night: graphite, a coral signal light, mint for books. | Bricolage Grotesque 700 | `radius-md` / `radius-sm` | none: flat graphite | rounded bars |
| **Liner notes** (light) | 紙 *paper* | The booklet inside a record sleeve: warm paper, vermilion print, indigo for books. | Bricolage Grotesque 800, condensed (`font-stretch: 75%`) | `radius-sm` / `radius-xs` | hairline rules at 8px intervals on hero areas | a single thin line |
| **Hi-Fi** (dark) | 光 *light* | A 1980s amplifier: black brushed panel, cyan-green fluorescent display, amber lamp for books. | DotGothic16 (dot matrix) | `radius-xs` / 2px | faint dot grid, like the glass of a display | segmented LED columns |
| **Cassette** (light) | 巻 *reel* | A cream cassette shell with orange and teal label stripes. | Bricolage Grotesque 800 | `radius-lg` / `radius-md` | three label stripes along the top edge of hero areas | chunky rounded bars |
| **Club** (dark) | 夜 *night* | A black room, an acid-lime laser and a hot-pink sign. Loud and square. | Bricolage Grotesque 800, tight tracking | 0 / 0 | diagonal hatching at 45° on hero areas | sharp bars with falling peak caps |
| **Kissa** (dark) | 珈 *coffee* | A Tokyo jazz kissa: walnut, brass, terracotta leather spines. | Newsreader 500 italic | `radius-md` / `radius-sm` | fine vertical wood grain | a single warm line |
| **Netrunner** (dark) | 電 *electric* | Cyberpunk: a circuit board at night, hot coral-pink signal, cyan for books, a yellow highlight. | Rajdhani 700, capitals, wide tracking, soft neon glow | square, with **chamfered** (cut) corners on panels | circuit traces and pads | rain: a dense strip coloured coral → yellow → cyan |
| **Synthwave** (dark) | 夕 *evening* | A sunset drive in 1986: deep indigo, magenta, sunset orange for books, a cyan focus ring. | Audiowide, neon glow | `radius-sm` / `radius-xs` | a horizon grid | mirror: glowing bars around a centre line |

## Rules for a theme

- **Every theme defines everything**: every colour token, plus the character variables in `bundle.css` (`--og-corner`, `--og-corner-sm`, `--og-chamfer`, `--og-display`, `--og-display-weight`, `--og-display-style`, `--og-display-stretch`, `--og-display-track`, `--og-display-case`, `--og-glow`, `--og-glow-box`, `--og-viz`, `--og-motif`). Nested previews rely on that.
- **Accent is music, book is audiobooks** in every theme. The two differ in lightness by at least 1.5:1.
- **Contrast holds in every theme**: text reaches 4.5:1 on every surface its note names, and controls, rings and meters reach 3:1. `design/tools/gen-tokens.mjs` checks this; run it after any palette change.
- **Character stays in the chrome.** The motif appears only on hero areas (now-playing, the book player header, empty states), never behind list text. Solid motifs (Cassette's stripes) stay on the top edge, clear of any text; only faint textures (dots, rules, hatching, grain at `line` strength) may sit behind a title. Album art is never tinted or filtered.
- **Glow is for the display face, the play button and the active playlist tab only.** Never glow body text, and keep the glow off by the listener's choice (Settings › Appearance › Glow).
- **The display face is only for view titles, the now-playing title and the wordmark.** Lists, buttons and times always use Geist and Geist Mono, so they read the same in every theme.
- Each theme gets a kanji and a one-line "room" description in the theme picker. A new theme needs a reason to exist: a room the others don't already cover.

## Picking a theme

The picker in Settings › Appearance shows each theme as a small live preview of the player bar in that theme. Hovering a card previews the theme across the app, clicking it applies the theme, and Esc reverts. *Match Windows* follows the system light/dark setting, with Studio for dark and Liner notes for light by default, and both choices can be changed.

## Layout is separate from theme

Every theme works in both layouts: **Modern** (sidebar, view and player bar) and **Deck** (art panel, playlist with album groups, playlist tabs, full-width visualizer strip, big transport and waveform seek). Netrunner and Synthwave look most at home in Deck, but nothing ties them to it.
