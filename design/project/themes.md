# Themes

The eighteen themes share one token set, and each also has its own character: display face, corners, a **scene** (the background of the whole window), a visualizer style and a way of moving (see Motion). A theme should feel like a different listening room, while every control stays where you expect it. Switching themes never moves a control or changes its size.

| Theme | Kanji | Room | Display face | Corners | Scene | Visualizer |
| --- | --- | --- | --- | --- | --- | --- |
| **Studio** (default, dark) | 音 *sound* | A quiet control room at night: graphite, a coral signal light, mint for books. | Bricolage Grotesque 700 | 10px / 4px | a mixing desk after midnight, its level meters and buttons alive | rounded bars |
| **Liner notes** (light) | 紙 *paper* | The booklet inside a record sleeve: warm paper, vermilion print, indigo for books. | Bricolage Grotesque 800, condensed (`font-stretch: 75%`) | 4px / 2px | printed paper, a sleeve and an indigo record that catches the light; notes ripple along a staff | a single thin line |
| **Hi-Fi** (dark) | 光 *light* | A 1980s amplifier: black brushed panel, cyan-green fluorescent display, amber lamp for books. | DotGothic16 (dot matrix) | 3px / 1px | a brushed panel with a phosphor spectrum, turning spools and a big metal dial | segmented LED columns |
| **Cassette** (light) | 巻 *reel* | A cream cassette shell with orange and teal label stripes. | Bricolage Grotesque 800 | 15px / 8px | a cassette on sunlit stripes, its hubs and tape turning | chunky rounded bars |
| **Club** (dark) | 夜 *night* | A black room, an acid-lime laser and a hot-pink sign. Loud and square. | Bricolage Grotesque 800, tight tracking | 0 / 0 | a concrete hall with speaker stacks and swinging lasers | sharp bars with falling peak caps |
| **Kissa** (dark) | 珈 *coffee* | A Tokyo jazz kissa: walnut, brass, terracotta leather spines. | Newsreader 500 italic | 10px / 5px | shelves of records, an amplifier with two needles, a turning record and a steaming coffee | a single warm line |
| **Netrunner** (dark) | 電 *electric* | Cyberpunk: a circuit board at night, hot coral-pink signal, cyan for books, a yellow highlight. | Rajdhani 700, capitals, wide tracking, soft neon glow | square, with **chamfered** (cut) corners on panels | a wet street under a turning red sign, with rain and ripples | rain: a dense strip coloured coral → yellow → cyan |
| **Synthwave** (dark) | 夕 *evening* | A sunset drive in 1986: deep indigo, magenta, sunset orange for books, a cyan focus ring. | Audiowide, neon glow | 5px / 2px | a neon coast with palms, mountains and a roadster driving to the sunset | mirror: glowing bars around a centre line |
| **Hearth** (dark, cozy) | 暖 *warmth* | A cabin on a snowy night: dark wood, ember orange, sage for books. | Newsreader 600 upright, an ember glow | 14px / 8px | a cabin with a fire in an iron stove, string lights and snow in the pines outside | rounded bars |
| **Lo-fi** (dark, cozy) | 窓 *window* | A late-night room over the city: dusk indigo, a peach desk lamp, mint for books. | Bricolage Grotesque 560 | 18px / 10px, the roundest | a window over the city at dusk, a desk lamp and a cat asleep on the books | a single soft line |
| **Yatai** (dark, cozy cyberpunk) | 麺 *noodles* | A ramen stall in a neon street: lantern orange, violet neon for books. | Rajdhani 700, lantern glow | 6px / 3px, a small 6px chamfer | a ramen counter under paper lanterns, steam from the bowls and rain in the street beside it | peaks: bars with falling caps |
| **Last train** (dark, cozy city) | 駅 *station* | The last train home: navy, sodium-lamp yellow, sky blue for books. | Geist Mono 700, like a station sign | 9px / 4px | the window seats of a night train, with another train rushing past | rounded bars |
| **Jiangnan** (extra, dark, pixel art) | 灯 *lantern* | An old canal town at night: deep water blue, lantern coral, gold for books. | DotGothic16, lantern glow | 3px / 1px | lantern-lit houses, a stone bridge, koi and floating sparks on the canal | segmented columns |
| **Satoyama** (extra, light, pixel art) | 里 *village* | Summer in the countryside: rice-field green on warm white. | DotGothic16 | 4px / 2px | rice fields, a village and a small train under big clouds, carp streamers in the wind | segmented columns |
| **Night Shift** (extra, dark, pixel art) | 街 *town* | Rooftops at one in the morning: violet and electric cyan, pink for books. | Geist Mono 700, capitals, cyan glow | square, 8px chamfer | water tanks and towers, commuter trains on the viaduct, a plane crossing | peaks |
| **Orbital** (extra, dark, pixel art) | 星 *star* | A station window: deep indigo, warm starlight gold. | DotGothic16, gold glow | 2px / 0 | a ringed planet, twinkling stars and a small survey ship | mirror |
| **Sea of Ink** (extra, light) | 波 *wave* | A woodblock print: warm paper, vermilion sun, deep teal for books. | Newsreader 600 upright | 7px / 4px | a great wave with flying spray, sails, mountains and gulls | a single thin line |
| **Glasshouse** (extra, light) | 葉 *leaf* | A greenhouse in the morning: leaf green, camellia coral. | Newsreader 500 italic | 17px / 9px | a rattan chair among plants, petals and butterflies | rounded bars |

The first twelve keep their places, their IDs and their shortcuts (Ctrl+1 to Ctrl+0). The last six are the **extra themes**: the pickers list them in a section of that name. The scenes are drawn by hand: the pictures are in `crates/ongaku-app/assets/rooms`, what moves in them is in `crates/ongaku-app/src/scene/illustrated.rs`, and the colours live in `tools/gen-tokens.mjs`, all under the same contrast checks.

## Rules for a theme

- **Every theme defines everything**: every colour token, plus the character variables in `bundle.css` (`--og-corner`, `--og-corner-sm`, `--og-chamfer`, `--og-display`, `--og-display-weight`, `--og-display-style`, `--og-display-stretch`, `--og-display-track`, `--og-display-case`, `--og-glow`, `--og-glow-box`, `--og-viz`, `--og-motif`), plus every scene and motion variable written by `design/tools/scene.mjs` (`--og-atmos`, `--og-glass`, `--og-s-*`, `--og-enter`, and each theme's details: `--og-hover`, `--og-press`, `--og-swap-art`, `--og-like`, `--og-switch`…). Nested previews, such as the installer re-theming itself, rely on that.
- **Accent is music, book is audiobooks** in every theme. The two differ in lightness by at least 1.5:1.
- **Contrast holds in every theme**: text reaches 4.5:1 on every surface its note names, and controls, rings and meters reach 3:1. `design/tools/gen-tokens.mjs` checks this; run it after any palette change.
- **One scene, then glass.** The scene fills the whole window behind everything, so the window reads as one picture. Every region that holds text (sidebar, player bar, lists, panels, the hero) is glass: `surface` at 89% with a blur, so the scene glows through without ever sitting directly behind words. The contrast check tests every text colour on glass over the brightest colours each scene draws. Album art is never tinted or filtered.
- **Scenes are pictures first**: a still drawing, then a few small things that move in it. Both layouts crop the same drawing so its subject sits where the open space is: behind the playlist tabs in Deck, behind the lower right in Modern. Words that stand on the picture (captions, headings) get a strip of `surface` behind them.
- **Calm behind the controls**: what moves is small and stays in its place. A moving part covers exactly what is drawn under it, so nothing shows double.
- **The scene keeps moving when the music is paused.** It then draws fewer frames. It holds still when the window is hidden or minimized, under reduced motion, or with Motion on Calm.
- **Greek** is set whole in Segoe UI, because the display faces hold only some of its letters.
- **A custom accent** must reach 2:1 against the theme's panels.
- **Glow is for the display face, the play button and the active playlist tab only.** Never glow body text, and keep the glow off by the listener's choice (Settings › Appearance › Glow).
- **The display face is only for view titles, the now-playing title and the wordmark.** Lists, buttons and times always use Geist and Geist Mono, so they read the same in every theme.
- Each theme gets a kanji and a one-line "room" description in the theme picker. A new theme needs a reason to exist: a room the others don't already cover.

## Picking a theme

The Themes page shows each theme as a card with its picture, which moves under the pointer. Clicking a card applies the theme. Settings › Appearance lists the same themes as small swatches, and the Deck has them in its palette menu. All three keep the extra themes in their own section, and your own themes after them. *Match Windows* follows the system light/dark setting, with Studio for dark and Liner notes for light by default, and both choices can be changed.

## Layout is separate from theme

Every theme works in both layouts: **Modern** (sidebar, view and player bar) and **Deck** (art panel, playlist with album groups, playlist tabs, full-width visualizer strip, big transport and waveform seek). Netrunner and Synthwave look most at home in Deck, but nothing ties them to it.
