# Ongaku 音楽

A fast, good-looking music and audiobook player for Windows 11.

Most desktop music players feel decades old. Ongaku aims to be quick and smooth above all, and still nice to look at. Downloads, screenshots and the full feature list are on the public page: [invictus-1/Ongaku-releases](https://github.com/invictus-1/Ongaku-releases). This repository holds the code.

- **Snappy**: the first frame is up in about 0.6 s, and a frame of UI work averages under half a millisecond. Search answers as you type, and a 100,000-song library scrolls at full frame rate. It's native Rust (egui on OpenGL) with no web view.
- **Themes with character**: twelve built-in themes (Studio, Liner notes, Hi-Fi, Cassette, Club, Kissa, Netrunner, Synthwave, Hearth, Lo-fi, Yatai, Last train). Each has its own fonts, corners, animated scene, visualizer and motion. You can also write your own theme files.
- **Two layouts**: *Modern* (a sidebar, the view and a player bar) or *Deck* (an art panel, a playlist with tabs, a full-width visualizer and a waveform seek bar).
- **Library**: a SQLite store with incremental rescans, and folder watching that picks up changes in about 2 s. It has albums, artists, folders, playlists, liked songs, **smart playlists** built from rules, and search as you type.
- **Synced lyrics** in the Deck, from `.lrc` files or tags. LRCLIB lookup is available but off by default.
- **Audiobooks**: a shelf that keeps your place, chapters, bookmarks with notes, speed with the pitch kept, and a sleep timer.
- **Stats and Wrapped**: listening time, play counts, top songs, artists and albums, streaks, and a yearly recap.
- **Sound**: gapless playback, crossfade (albums stay gapless), a volume boost to 125% with a limiter, a 10-band equalizer, ReplayGain, and bit-perfect WASAPI exclusive output.
- **Windows**:
  - Media keys and the media overlay
  - Taskbar thumbnail buttons
  - Rebindable and global hotkeys
  - A mini player (stay on top, see-through, docks to screen edges)
  - Full screen with F11, and the window's size and state remembered
  - An update check against the public releases repo

> **Status:** v0.1.0 is released. Done since then: crossfade and the volume boost, folder watching, the mini player extras, taskbar buttons and the remembered window. Still to come: AIMP import (play counts and playlists), more themes, more motion, and an installer.

## Repository

| Path | What |
| --- | --- |
| `design/project/` | The design system: tokens (`tokens.json`), the brand book and sections (`*.md`), reference components with live previews (`components/`), icons and logos (`assets/`) |
| `design/tools/` | Generators: `gen-tokens.mjs` (palettes + contrast check), `build.mjs` (component bundle + icon SVGs), `cards.mjs` (previews), `harness.mjs` (local preview pages) |
| `design/src/` | Source of the reference component bundle |
| `crates/ongaku-app/` | The app (`ongaku.exe`): window, themes, scenes, both layouts, the library store and folder watching, search, views, lyrics, smart playlists, stats and Wrapped, settings, updates, taskbar buttons |
| `crates/ongaku-engine/` | The audio engine: gapless decoding, crossfade, speed with the pitch kept, WASAPI shared and exclusive output, the equalizer, ReplayGain and limiter, the visualizer tap |
| `crates/ongaku-media/` | The Windows media overlay and media keys |
| `docs/ARCHITECTURE.md` | How the app is put together |

To run the player (Rust 1.88+):

```powershell
cargo run --release -p ongaku-app -- <music folder>
```

Or start it with no folder and use *Add folder*, or drop a folder on the window. Everything you can change is under *Settings* at the bottom of the sidebar, and is saved in `%APPDATA%\Ongaku\settings.json`. Ctrl+M switches to the mini player, and F11 to full screen. For audiobooks, open *Audiobooks → Shelf* and choose *Add audiobook folder*; any `.m4b` is a book wherever it is, and an album's menu has *This is an audiobook*.

To work on the design system you need Node 20+:

```powershell
node design/tools/gen-tokens.mjs   # palettes -> tokens.json, fails on any contrast miss
node design/tools/build.mjs        # bundle.js + icon SVGs
node design/tools/cards.mjs        # component previews and guidelines
node design/tools/harness.mjs      # local preview pages in design/.harness/
```

## License

MIT
