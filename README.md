# Ongaku 音楽

A fast, good-looking music and audiobook player for Windows 11.

Most desktop music players feel decades old. Ongaku aims to be quick and smooth above all, and still nice to look at:

- **Snappy**: opens in under a second, searches as you type, and scrolls a 100,000-song library at full frame rate. It is native Rust with no webview.
- **Themes with character**: twelve built-in themes (Studio, Liner notes, Hi-Fi, Cassette, Club, Kissa, Netrunner, Synthwave, and four cozy ones: Hearth, Lo-fi, Yatai, Last train), each with its own fonts, corners, background texture and visualizer. You can also write your own theme files.
- **Two layouts**: *Modern* (sidebar, view and player bar) or *Deck* (art panel, playlist, playlist tabs, a full-width visualizer strip, big transport and a waveform seek bar).
- **Audiobooks**: a separate shelf that remembers your place in every book, plus chapters, bookmarks with notes, speed control with pitch kept, and a sleep timer.
- **Stats**: how long you have listened this hour, today, this month, this year and in all, plus play counts (a song counts after 30 seconds), your most played songs, artists and albums, when you listen, streaks, and liked songs you have not heard in a while.
- **Sound left alone**: gapless playback, optional crossfade, ReplayGain, and bit-perfect WASAPI exclusive output.

> **Status:** early. Done so far: the design system, the audio engine, all twelve themes, both layouts (Modern and Deck), the library (a SQLite store with quick rescans, albums, artists, folders, playlists, liked songs, search as you type, keyboard navigation, and the session restored at launch), audiobooks (a shelf that keeps your place, chapters, bookmarks with notes, speed with pitch kept, and a sleep timer), and Settings (appearance, your own theme files, a 10-band equalizer, ReplayGain, output device, rebindable and global hotkeys, a mini player, audiobook skip amounts, start-up). Crossfade and the installer come later.

## Repository

| Path | What |
| --- | --- |
| `design/project/` | The design system: tokens (`tokens.json`), the brand book and sections (`*.md`), reference components with live previews (`components/`), icons and logos (`assets/`) |
| `design/tools/` | Generators: `gen-tokens.mjs` (palettes + contrast check), `build.mjs` (component bundle + icon SVGs), `cards.mjs` (previews), `harness.mjs` (local preview pages) |
| `design/src/` | Source of the reference component bundle |
| `crates/ongaku-app/` | The app (`ongaku.exe`): window, themes, scenes, both layouts, the library store, search and views |
| `crates/ongaku-engine/` | The audio engine: gapless decoding, WASAPI shared and exclusive output, the equalizer and ReplayGain, the visualizer tap |
| `crates/ongaku-media/` | The Windows media overlay and media keys |
| `docs/ARCHITECTURE.md` | How the app is put together |

To run the player (Rust 1.88+):

```powershell
cargo run --release -p ongaku-app -- <music folder>
```

Or start it with no folder and use *Add folder*, or drop a folder on the window. Everything you can change is under *Settings* at the bottom of the sidebar, and is saved in `%APPDATA%\Ongaku\settings.json`. Ctrl+M switches to the mini player. For audiobooks, open *Audiobooks → Shelf* and choose *Add audiobook folder*; any `.m4b` is a book wherever it is, and an album's menu has *This is an audiobook*.

To work on the design system you need Node 20+:

```powershell
node design/tools/gen-tokens.mjs   # palettes -> tokens.json, fails on any contrast miss
node design/tools/build.mjs        # bundle.js + icon SVGs
node design/tools/cards.mjs        # component previews and guidelines
node design/tools/harness.mjs      # local preview pages in design/.harness/
```

## License

MIT
