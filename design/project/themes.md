# Themes

The twelve themes share one token set, and each also has its own character: display face, corners, a **scene** (the background of the whole window), a visualizer style and a way of moving (see Motion). A theme should feel like a different listening room, while every control stays where you expect it. Switching themes never moves a control or changes its size.

| Theme | Kanji | Room | Display face | Corners | Scene | Visualizer |
| --- | --- | --- | --- | --- | --- | --- |
| **Studio** (default, dark) | 音 *sound* | A quiet control room at night: graphite, a coral signal light, mint for books. | Bricolage Grotesque 700 | `radius-md` / `radius-sm` | a soft glow in the playing album's colour, and a faint 音 | rounded bars |
| **Liner notes** (light) | 紙 *paper* | The booklet inside a record sleeve: warm paper, vermilion print, indigo for books. | Bricolage Grotesque 800, condensed (`font-stretch: 75%`) | `radius-sm` / `radius-xs` | ruled paper fading down the window, and a faint 紙 | a single thin line |
| **Hi-Fi** (dark) | 光 *light* | A 1980s amplifier: black brushed panel, cyan-green fluorescent display, amber lamp for books. | DotGothic16 (dot matrix) | `radius-xs` / 2px | display bloom over dot glass and scanlines, with a faint refresh band rolling down while playing | segmented LED columns |
| **Cassette** (light) | 巻 *reel* | A cream cassette shell with orange and teal label stripes. | Bricolage Grotesque 800 | `radius-lg` / `radius-md` | label stripes along the top, and two tape reels that turn while playing | chunky rounded bars |
| **Club** (dark) | 夜 *night* | A black room, an acid-lime laser and a hot-pink sign. Loud and square. | Bricolage Grotesque 800, tight tracking | 0 / 0 | two lasers sweeping through haze, and hatching in one corner | sharp bars with falling peak caps |
| **Kissa** (dark) | 珈 *coffee* | A Tokyo jazz kissa: walnut, brass, terracotta leather spines. | Newsreader 500 italic | `radius-md` / `radius-sm` | lamplight, wood grain along the bottom, a faint 珈, and steam rising while playing | a single warm line |
| **Netrunner** (dark) | 電 *electric* | Cyberpunk: a circuit board at night, hot coral-pink signal, cyan for books, a yellow highlight. | Rajdhani 700, capitals, wide tracking, soft neon glow | square, with **chamfered** (cut) corners on panels | a city at night in three depths standing on the horizon: far towers dissolving into violet smog, offices lit floor by floor, dark blocks in front with vertical neon signs (音楽, 電脳, 夜) and blinking beacons. A wet street with reflections below the horizon, fine slanted rain, scanlines | rain: a dense strip coloured coral → yellow → cyan |
| **Synthwave** (dark) | 夕 *evening* | A sunset drive in 1986: deep indigo, magenta, sunset orange for books, a cyan focus ring. | Audiowide, neon glow | `radius-sm` / `radius-xs` | a striped sun setting on the horizon, stars, and a grid floor that rolls while playing | mirror: glowing bars around a centre line |
| **Hearth** (dark, cozy) | 暖 *warmth* | A cabin on a snowy night: dark wood, ember orange, sage for books. | Newsreader 600 upright, an ember glow | 14px / 8px | firelight breathing in the corner, string lights across the top, and a window onto pines and a moon with snow falling while playing | rounded bars |
| **Lo-fi** (dark, cozy) | 窓 *window* | A late-night room over the city: dusk indigo, a peach desk lamp, mint for books. | Bricolage Grotesque 560 | `radius-lg` / `radius-md`, the roundest | a big window onto a lit city and the moon, a mug and a plant on the sill, rain running down the glass while playing | a single soft line |
| **Yatai** (dark, cozy cyberpunk) | 麺 *noodles* | A ramen stall in a neon street: lantern orange, violet neon for books. | Rajdhani 700, lantern glow | `radius-sm`, a small 6px chamfer | paper lanterns hanging from the stall's roof, towers with violet neon and signs (屋台, 麺), a warm counter with a bowl; rain, lantern light and steam while playing | peaks: bars with falling caps |
| **Last train** (dark, cozy city) | 駅 *station* | The last train home: navy, sodium-lamp yellow, sky blue for books. | Geist Mono 700, like a station sign | `radius-md` / `radius-sm` | the inside of a car: window panes with the skyline outside, the hand rail and straps, blue seats; nearer buildings and street lights go by while playing | rounded bars |

The four cozy themes (Hearth, Lo-fi, Yatai, Last train) were added in the app first: their scenes are drawn in `crates/ongaku-app/src/scene/cozy.rs`, and their colours live in `tools/gen-tokens.mjs` with the others, under the same contrast checks.

## Rules for a theme

- **Every theme defines everything**: every colour token, plus the character variables in `bundle.css` (`--og-corner`, `--og-corner-sm`, `--og-chamfer`, `--og-display`, `--og-display-weight`, `--og-display-style`, `--og-display-stretch`, `--og-display-track`, `--og-display-case`, `--og-glow`, `--og-glow-box`, `--og-viz`, `--og-motif`), plus every scene and motion variable written by `design/tools/scene.mjs` (`--og-atmos`, `--og-glass`, `--og-s-*`, `--og-enter`, and each theme's details: `--og-hover`, `--og-press`, `--og-swap-art`, `--og-like`, `--og-switch`…). Nested previews, such as the installer re-theming itself, rely on that.
- **Accent is music, book is audiobooks** in every theme. The two differ in lightness by at least 1.5:1.
- **Contrast holds in every theme**: text reaches 4.5:1 on every surface its note names, and controls, rings and meters reach 3:1. `design/tools/gen-tokens.mjs` checks this; run it after any palette change.
- **One scene, then glass.** The scene fills the whole window behind everything, so the window reads as one picture. Every region that holds text (sidebar, player bar, lists, panels, the hero) is glass: `surface` at 84–92% with a blur, so the scene glows through without ever sitting directly behind words. The contrast check tests every text colour on glass over the brightest colours each scene draws. Album art is never tinted or filtered.
- **Scenes are layered and cheap**: a soft atmosphere, a faint texture masked away from content, then the theme's features. Layouts place the horizon (`--og-horizon`) and the sun (`--og-sun-x`) where the open space is: behind the playlist tabs in Deck, behind the lower right in Modern.
- **Calm behind the controls**: the busiest part of a scene sits on the horizon, away from text, and anything right behind a list is dim and still. Lights are few and in rows (lit floors, signs), never scattered dots.
- **The scene keeps moving when the music is paused.** It holds still when the window is hidden or minimized, or under reduced motion.
- **Greek** is set whole in Segoe UI, because the display faces hold only some of its letters.
- **A custom accent** must reach 2:1 against the theme's panels.
- **Glow is for the display face, the play button and the active playlist tab only.** Never glow body text, and keep the glow off by the listener's choice (Settings › Appearance › Glow).
- **The display face is only for view titles, the now-playing title and the wordmark.** Lists, buttons and times always use Geist and Geist Mono, so they read the same in every theme.
- Each theme gets a kanji and a one-line "room" description in the theme picker. A new theme needs a reason to exist: a room the others don't already cover.

## Picking a theme

The picker in Settings › Appearance shows each theme as a small live preview of the player bar in that theme. Hovering a card previews the theme across the app, clicking it applies the theme, and Esc reverts. *Match Windows* follows the system light/dark setting, with Studio for dark and Liner notes for light by default, and both choices can be changed.

## Layout is separate from theme

Every theme works in both layouts: **Modern** (sidebar, view and player bar) and **Deck** (art panel, playlist with album groups, playlist tabs, full-width visualizer strip, big transport and waveform seek). Netrunner and Synthwave look most at home in Deck, but nothing ties them to it.
