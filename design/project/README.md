Ongaku (音楽) is a local music and audiobook player for Windows 11. It is built to feel instant: it opens in under a second, search answers as you type, and scrolling stays smooth with a hundred thousand songs. The interface stays quiet and puts your library first. Audiobooks get their own shelf, with bookmarks, chapters, speed and a sleep timer. Eighteen themes, from quiet Studio to neon Netrunner and Synthwave, the cozy Hearth, Lo-fi, Yatai and Last train, and six extra ones, change the whole character of the app, not just its colours: each paints its own scene behind the window and moves in its own way. Almost everything else can be customized too (see Make it yours).

## Voice

- Write plainly and briefly, in sentence case: "Add to queue", "Resume", "Bookmark added".
- Address the listener as *you* only when needed; most labels are verbs or nouns. Never "we".
- Name things the way people say them: *Songs*, *Albums*, *Artists*, *Folders*, *Playlists*, *Audiobooks*, *Bookmarks*.
- Write times as `3:41` for songs and `4:12:07` for books. Write time left as words: "4 h 12 m left", "12 m left in chapter".
- Write speed as `1.25×` (the multiplication sign, not "x").
- No emoji, no exclamation marks, no clever empty states. An empty view says what to do: "Add a music folder to get started."
- Only show errors that need the listener to act, and say what happened in their terms: "Can’t play this file. It may be damaged or in a format Ongaku doesn’t read yet."

## Color

- The window sits on the theme's **scene** (see `Scene` and Themes). Every region that holds text is **glass** (`--og-glass`: `surface` at 84–92% with a blur) so the scene flows behind the whole app but never behind words.
- Every view is built from four surface steps: `bg` (the view), `surface` (sidebar, player bar, side panels), `surface-raised` (cards, menus) and `surface-sunken` (tracks, wells). Panels are set apart by a surface step, not by shadows. `shadow-pop` is only for menus and popovers.
- Text: `ink` for primary text, `ink-muted` for artist and album lines, `ink-faint` for track numbers and resting durations. All three reach 4.5:1 on every surface in every theme.
- **`accent` is music, `book` is audiobooks.** The play button, seek progress, the playing row and the active music nav item use `accent`. The resume button, book progress, chapter and bookmark markers use `book`. Never use both as fills in one control. In every theme the two also differ in lightness, so they can be told apart without seeing hue.
- When accent or book colour is used as text, use `accent-ink` or `book-ink`. Text or icons on a solid fill use `on-accent` or `on-book`, never a literal white.
- Use `accent-soft` behind the playing row and selected items, and `book-soft` behind the current chapter and bookmark chips.
- Use one large accent fill per view at most. Usually that is the play button.
- `danger` and `ok` always come with a word or icon.
- The visualizer and level meters use `viz-low`, `viz-mid` and `viz-peak`, from quiet to clipping.

## Type

- Interface text uses Geist (`sans`). Set track titles in `body-strong`, artist and album lines in `body` with `ink-muted`, and metadata in `caption`.
- View titles use `display-l`, and the full-screen now-playing title uses `display-xl`. Each theme picks the display face (see Themes), so always set it through the theme variable `--og-display`, never by naming a font.
- Set times in Geist Mono (`time`, `time-xl`) with tabular figures, so digits never jitter while playing.
- Audiobook titles and notes use Newsreader (`book-title`, `book-body`). A serif face is the second signal, after the `book` colour, that you are on the audiobook side of the app.
- `overline` is for sidebar group labels and column headers, set in capitals.
- Load the fonts from Google Fonts while designing. The app bundles them as woff2 files so it never waits on the network. Fallbacks are Segoe UI Variable, then system-ui.

## Space, size, shape

- Space follows a 4px scale, from `space-1` to `space-7`. Rows pad by `space-3`, cards by `space-4` and views by `space-5`.
- Sizes are fixed so lists can virtualize and layout never shifts: rows are `row-h` (36px, or `row-h-compact` 28px), the player bar is `playerbar-h`, the sidebar is `sidebar-w`, and art comes in `art-sm`, `art-md` and `art-lg`. No click target is smaller than `hit-min`.
- Corners follow the theme. Components read `--og-corner` (cards, art, menus) and `--og-corner-sm` (buttons, inputs, rows). Studio uses `radius-md` and `radius-sm`, Club is square, Hi-Fi is nearly square and Cassette is soft. The play button, chips, switches and slider thumbs always use `radius-pill`.

## Layout

- The window has three regions: a sidebar on the left, the view in the middle, and the player bar along the bottom, full width. An optional right panel holds the queue, the EQ, or Chapters and Bookmarks in a book.
- The sidebar has two groups. **Library** holds Songs, Albums, Artists, Folders and Playlists, all in accent. **Audiobooks** holds Shelf and Bookmarks, in book.
- When the window is narrower than 900px, the sidebar collapses to icons (64px) and the right panel becomes an overlay.
- The player bar is the same everywhere. While a book plays it switches to book mode: `book` colour, 30-second skip buttons in place of previous and next, and speed and sleep in place of shuffle and repeat.

## States and focus

- Hover: one surface step up (`surface-raised`, or `line` behind a hovered row), with no motion beyond a 120ms colour fade.
- Selected rows use `accent-soft`. The playing row adds a `accent-ink` title and a small live meter in place of the track number.
- Keyboard focus is a 2px solid `focus` ring with a 2px offset. It reaches 3:1 on every surface and is never removed.
- Disabled controls use `ink-faint` and are not dimmed with opacity, so the text stays legible.

## Motion

- Ongaku is lively but never slow: 90ms for press, 160ms for hover, 280ms for panels, 420–620ms for views and theme changes. Things arriving use `--og-ease-out`, things you touch use `--og-ease-spring` (a small overshoot).
- Each theme has its own entrance: Netrunner glitches in, Synthwave scans down, Hi-Fi flickers on, Cassette pops, Club slides. Hovers, presses, selection, track changes, titles, likes and theme switches each move in the theme's own way: Netrunner titles decrypt from katakana, Hi-Fi types them out, Kissa drops the record into place, Club strobes. See Motion › Each theme's details.
- Input is never blocked by animation. If you click mid-transition, the click lands on the new state.
- `prefers-reduced-motion` stills the scene and the visualizer and shows everything in its final state.

## Iconography

- Use the Ongaku icon set (`assets/Icons/`): 24×24, 1.75 stroke, round caps. Transport glyphs (play, pause, previous, next) and `more` are filled. All others are outlines.
- Icons sit at 20px in rows and the sidebar, 22px in the player bar and 28px inside the play button.
- The `Icon` component colours with `currentColor`. The SVG files draw in black when used as `<img>`; recolour them in code.
- No emoji.

## Logo

- The mark is a pair of headphones with three bars of sound between the cups (`assets/Logos/`). In the app it is drawn in `accent`, so it follows the theme. The app icon keeps its fixed sunset colours on deep indigo. Until December 2026 the mark was a striped sunset sun with a play notch.
- The wordmark is *Ongaku* in the theme's display face, with 音楽 beside it in `ink-muted` where there is room.

## Building the app

Ongaku is a native Rust app with no webview: it draws its own UI on the GPU. These React components are the **reference**. Each one defines layout, states, sizes and behaviour, and the native widget must match its preview pixel for pixel in every theme. `tokens.json` is read at build time into a Rust theme table, so the tokens remain the single source of every colour, size and font.

## Setup

The installer is part of the product, built from the same components (see `Installer`): it installs in about two seconds with no admin prompt, the logo fills as the progress meter, and you can pick your theme before the app first opens.

## Using this system

Tokens become CSS custom properties (`--bg`, `--accent`, `--space-4`…) on `[data-theme="<id>"]`. Set `data-theme` on `<html>` to switch the whole app, or on any element to preview one theme inside another, as `ThemePicker` does. `components/bundle.css` adds each theme's character, scene and motion variables (`--og-corner`, `--og-display`, `--og-viz`, `--og-atmos`, `--og-glass`, `--og-enter`…) and loads the fonts. Wrap the window in `Scene`, and switch themes with `Ongaku.switchTheme(apply, point)` for the sweep. Components are in `components/bundle.js` as `window.Ongaku`, expect React 18, and are controlled: you hold the state and pass `value`/`onChange`.
